//! Optional transport for a provider that explicitly grants access to a
//! seekable audio file. Resolving a track and authorizing it belong to that
//! provider. Neither the command line nor the panel accepts stream URLs.
use std::{
    future::Future,
    io::{self, Error, ErrorKind, Read, Seek, SeekFrom},
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use reqwest::{
    Client, StatusCode,
    header::{
        ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_RANGE, ETAG, HeaderValue, IF_RANGE, RANGE,
    },
    redirect::Policy,
};
use tokio::{runtime::Handle, time::timeout};
use url::{Host, Url};

use crate::{Input, MediaSource, Result};

const WINDOW: usize = 256 * 1024;
const DEADLINE: Duration = Duration::from_secs(5);

type Resolution = Pin<Box<dyn Future<Output = Result<Url>> + Send>>;
type Resolver = Arc<dyn Fn() -> Resolution + Send + Sync>;

/// A display title and a lazy, asynchronous provider callback. Each call
/// must authorize the same byte representation. The callback may fail or
/// be cancelled and must never block the async executor.
pub struct NetworkInput {
    title: String,
    resolve: Resolver,
}

impl NetworkInput {
    pub fn new<F, Fut>(title: impl Into<String>, resolve: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Url>> + Send + 'static,
    {
        Self {
            title: title.into(),
            resolve: Arc::new(move || Box::pin(resolve())),
        }
    }
}

impl Input for NetworkInput {
    fn fallback_title(&self) -> String {
        self.title.clone()
    }

    fn open(&self) -> Result<Box<dyn MediaSource>> {
        // Input::open and demuxer reads run on the engine's blocking worker.
        let mut source = Source {
            runtime: Handle::try_current()?,
            client: Client::builder()
                .redirect(Policy::none())
                .no_proxy()
                .connect_timeout(Duration::from_secs(2))
                .build()
                .map_err(|_| Error::other("could not initialize audio transport"))?,
            resolve: self.resolve.clone(),
            url: None,
            length: None,
            etag: None,
            position: 0,
            start: 0,
            bytes: Vec::new(),
        };
        source.refill()?;
        Ok(Box::new(source))
    }
}

struct Source {
    runtime: Handle,
    client: Client,
    resolve: Resolver,
    url: Option<Url>,
    length: Option<u64>,
    etag: Option<HeaderValue>,
    position: u64,
    start: u64,
    bytes: Vec<u8>,
}

fn allowed(url: &Url) -> bool {
    let local = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    (url.scheme() == "https" || url.scheme() == "http" && local)
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "invalid or changed audio range")
}

// Accept precisely the requested range, shortened only at the end of the
// file. A server ignoring Range must not feed the beginning into a seek.
fn check_range(value: &str, position: u64, length: Option<u64>) -> io::Result<(u64, usize)> {
    let (interval, total) = value.split_once('/').ok_or_else(invalid)?;
    let total: u64 = total.parse().map_err(|_| invalid())?;
    if total <= position || length.is_some_and(|known| known != total) {
        return Err(invalid());
    }
    let size = (total - position).min(WINDOW as u64);
    if interval != format!("bytes {position}-{}", position + size - 1) {
        return Err(invalid());
    }
    Ok((total, size as usize))
}

impl Source {
    fn refill(&mut self) -> io::Result<()> {
        self.runtime.clone().block_on(async {
            timeout(DEADLINE, self.fetch())
                .await
                .map_err(|_| Error::new(ErrorKind::TimedOut, "audio range timed out"))?
        })
    }

    async fn fetch(&mut self) -> io::Result<()> {
        let end = self.position.saturating_add(WINDOW as u64 - 1);
        let mut renewed = false;
        let mut retried = false;
        loop {
            let url = match self.url.clone() {
                Some(url) => url,
                None => {
                    let url = (self.resolve)()
                        .await
                        .map_err(|_| Error::other("audio source unavailable"))?;
                    if !allowed(&url) {
                        return Err(Error::new(
                            ErrorKind::InvalidInput,
                            "expected a secure audio source",
                        ));
                    }
                    self.url = Some(url.clone());
                    url
                }
            };
            let mut request = self
                .client
                .get(url)
                .header(ACCEPT_ENCODING, "identity")
                .header(RANGE, format!("bytes={}-{}", self.position, end));
            if let Some(tag) = &self.etag {
                request = request.header(IF_RANGE, tag.clone());
            }
            // Discard provider and HTTP error details, which may contain a
            // private URL. Never follow a redirect with a grant.
            let mut response = match request.send().await {
                Ok(response) => response,
                Err(_) if !retried => {
                    retried = true;
                    continue;
                }
                Err(_) => return Err(Error::other("audio connection failed")),
            };
            match response.status() {
                StatusCode::UNAUTHORIZED if !renewed => {
                    renewed = true;
                    self.url = None;
                    continue;
                }
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    return Err(Error::new(
                        ErrorKind::PermissionDenied,
                        "audio access denied",
                    ));
                }
                StatusCode::PARTIAL_CONTENT => {}
                _ => return Err(invalid()),
            }
            let headers = response.headers();
            let range = headers
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(invalid)?;
            let (total, size) = check_range(range, self.position, self.length)?;
            if response.content_length().is_some_and(|n| n != size as u64)
                || headers
                    .get(CONTENT_ENCODING)
                    .is_some_and(|v| v != "identity")
                || self
                    .etag
                    .as_ref()
                    .is_some_and(|tag| Some(tag) != headers.get(ETAG))
            {
                return Err(invalid());
            }
            let etag = headers
                .get(ETAG)
                .filter(|v| v.as_bytes().starts_with(b"\""))
                .cloned();
            let mut bytes = Vec::with_capacity(size);
            let complete = loop {
                match response.chunk().await {
                    Ok(Some(chunk)) if chunk.len() <= size - bytes.len() => {
                        bytes.extend_from_slice(&chunk)
                    }
                    Ok(Some(_)) => return Err(invalid()),
                    Ok(None) => break bytes.len() == size,
                    Err(_) => break false,
                }
            };
            if !complete {
                if retried {
                    return Err(Error::other("incomplete audio range"));
                }
                retried = true;
                continue;
            }
            self.bytes = bytes;
            self.start = self.position;
            self.length = Some(total);
            self.etag = etag;
            return Ok(());
        }
    }
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.length.is_some_and(|n| self.position >= n) {
            return Ok(0);
        }
        if self.position < self.start || self.position - self.start >= self.bytes.len() as u64 {
            self.refill()?;
        }
        let offset = (self.position - self.start) as usize;
        let n = buf.len().min(self.bytes.len() - offset);
        buf[..n].copy_from_slice(&self.bytes[offset..offset + n]);
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for Source {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.position = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            SeekFrom::End(delta) => self.length.and_then(|n| n.checked_add_signed(delta)),
        }
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "invalid audio position"))?;
        Ok(self.position)
    }
}

impl MediaSource for Source {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_ranges_before_allocating() {
        assert_eq!(
            check_range("bytes 0-262143/500000", 0, None).unwrap(),
            (500000, WINDOW)
        );
        assert_eq!(
            check_range("bytes 99-99/100", 99, Some(100)).unwrap(),
            (100, 1)
        );
        for value in [
            "bytes 0-99/100",
            "bytes 9-52/100",
            "bytes 9-100/101",
            "bytes 9-99/*",
            "bytes 9-100/100",
            "bytes 9-9/0",
        ] {
            assert!(check_range(value, 9, Some(100)).is_err(), "{value}");
        }
    }

    #[test]
    fn only_tls_or_numeric_loopback() {
        for url in [
            "https://audio.example/file?grant=private",
            "http://127.0.0.1:8080/a",
            "http://[::1]/a",
        ] {
            assert!(allowed(&url.parse().unwrap()));
        }
        for url in [
            "file:///etc/hosts",
            "http://127.0.0.1.example/a",
            "http://audio.example/",
            "https://user:pass@audio.example/",
            "https://audio.example/a#fragment",
        ] {
            assert!(!allowed(&url.parse().unwrap()));
        }
    }
}
