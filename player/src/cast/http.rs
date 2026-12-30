//! A short-lived, single-object HTTP server. The URL has no relationship
//! to the file name. Closing the lease cancels even in-progress responses.
use crate::Result;
use std::{
    fs::File,
    net::IpAddr,
    os::unix::fs::{FileExt, MetadataExt},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet, spawn_blocking},
    time::timeout,
};

pub(super) struct Media {
    file: File,
    len: u64,
    pub mime: &'static str,
}

impl Media {
    pub fn open(path: &Path) -> Result<Self> {
        let mime = match path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "flac" => "audio/flac",
            "mp3" => "audio/mpeg",
            "wav" => "audio/wav",
            _ => return Err("unsupported Cast format".into()),
        };
        let before = path.symlink_metadata()?;
        if !before.is_file()
            || before.len() == 0
            || path.canonicalize()? != std::path::absolute(path)?
        {
            return Err("unavailable Cast track".into());
        }
        let file = File::open(path)?;
        let after = file.metadata()?;
        if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
            return Err("Cast track changed".into());
        }
        Ok(Self {
            file,
            len: after.len(),
            mime,
        })
    }
}

pub(super) struct Lease {
    pub url: String,
    task: JoinHandle<()>,
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Lease {
    pub fn serve(listener: Arc<TcpListener>, peer: IpAddr, media: Media) -> Result<Self> {
        let path = Arc::new(format!("/{}", super::token()?));
        let url = format!("http://{}{path}", listener.local_addr()?);
        let media = Arc::new(media);
        let task = tokio::spawn(async move {
            let mut requests = JoinSet::new();
            while let Ok((socket, addr)) = listener.accept().await {
                while requests.try_join_next().is_some() {}
                if addr.ip() != peer || requests.len() >= 6 {
                    continue;
                }
                requests.spawn(serve_one(socket, path.clone(), media.clone()));
            }
        });
        Ok(Self { url, task })
    }
}

// Return a half-open interval. Cast sends both open-ended and bounded ranges.
fn range(header: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let number = |s: &str| {
        if s.bytes().all(|b| b.is_ascii_digit()) {
            s.parse::<u64>().ok()
        } else {
            None
        }
    };
    if a.is_empty() {
        let n = number(b)?;
        return (n > 0).then_some((len.saturating_sub(n), len));
    }
    let from = number(a)?;
    let end = if b.is_empty() {
        len
    } else {
        number(b)?.saturating_add(1).min(len)
    };
    (from < end).then_some((from, end))
}

async fn serve_one(mut socket: TcpStream, path: Arc<String>, media: Arc<Media>) -> Result<()> {
    let mut buffer = [0; 8192];
    let mut used = 0;
    timeout(Duration::from_secs(5), async {
        while !buffer[..used].windows(4).any(|s| s == b"\r\n\r\n") {
            let n = socket.read(&mut buffer[used..]).await?;
            if n == 0 {
                return Err("short or oversized request".into());
            }
            used += n;
        }
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await??;
    let mut headers = [httparse::EMPTY_HEADER; 48];
    let mut req = httparse::Request::new(&mut headers);
    if !req.parse(&buffer[..used])?.is_complete()
        || req.path != Some(path.as_str())
        || !matches!(req.method, Some("GET" | "HEAD" | "OPTIONS"))
    {
        socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await?;
        return Ok(());
    }
    const COMMON: &str = "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range, Content-Type\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\nCache-Control: no-store\r\nConnection: close\r\n";
    if req.method == Some("OPTIONS") {
        socket
            .write_all(format!("HTTP/1.1 204 No Content\r\n{COMMON}\r\n").as_bytes())
            .await?;
        return Ok(());
    }
    let len = media.len;
    let mut ranges = req
        .headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("range"));
    let (status, mut pos, end) = if let Some(h) = ranges.next() {
        let Some((from, end)) =
            range(std::str::from_utf8(h.value)?, len).filter(|_| ranges.next().is_none())
        else {
            socket.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\n{COMMON}Content-Range: bytes */{len}\r\nContent-Length: 0\r\n\r\n").as_bytes()).await?;
            return Ok(());
        };
        (
            format!(
                "206 Partial Content\r\nContent-Range: bytes {from}-{}/{len}",
                end - 1
            ),
            from,
            end,
        )
    } else {
        ("200 OK".into(), 0, len)
    };
    let headers = format!(
        "HTTP/1.1 {status}\r\n{COMMON}Accept-Ranges: bytes\r\nContent-Type: {}\r\nContent-Length: {}\r\n\r\n",
        media.mime,
        end - pos
    );
    socket.write_all(headers.as_bytes()).await?;
    if req.method == Some("HEAD") {
        return Ok(());
    }
    let mut buf = vec![0; 64 * 1024];
    while pos < end {
        let n = (end - pos).min(buf.len() as u64) as usize;
        let item = media.clone();
        buf = spawn_blocking(move || {
            item.file.read_exact_at(&mut buf[..n], pos)?;
            Ok::<_, std::io::Error>(buf)
        })
        .await??;
        timeout(Duration::from_secs(30), socket.write_all(&buf[..n])).await??;
        pos += n as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn download(lease: &Lease) -> std::io::Result<Vec<u8>> {
        let (host, path) = lease
            .url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let mut connection = TcpStream::connect(host).await?;
        connection
            .write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
            .await?;
        let mut bytes = Vec::new();
        connection.read_to_end(&mut bytes).await?;
        Ok(bytes)
    }

    #[tokio::test]
    #[ignore = "explicit short local FLAC fixture for loopback only"]
    async fn transfer_flac() {
        let path =
            std::env::var_os("CAST_TEST_FLAC").expect("set CAST_TEST_FLAC to a short FLAC fixture");
        let path = Path::new(&path);
        let media = Media::open(path).unwrap();
        assert_eq!(media.mime, "audio/flac");
        assert!(media.len < 16 * 1024 * 1024);
        let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
        let addr = listener.local_addr().unwrap();
        let lease = Lease::serve(listener, addr.ip(), media).unwrap();
        let bytes = download(&lease).await.unwrap();
        let header = bytes.windows(4).position(|s| s == b"\r\n\r\n").unwrap();
        assert!(
            std::str::from_utf8(&bytes[..header])
                .unwrap()
                .contains("Content-Type: audio/flac")
        );
        assert_eq!(&bytes[header + 4..], std::fs::read(path).unwrap());

        let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
        let denied = Lease::serve(
            listener,
            "127.0.0.2".parse().unwrap(),
            Media::open(path).unwrap(),
        )
        .unwrap();
        assert!(download(&denied).await.unwrap_or_default().is_empty());
    }

    #[test]
    fn bounded_ranges() {
        assert_eq!(range("bytes=2-4", 8), Some((2, 5)));
        assert_eq!(range("bytes=3-99", 8), Some((3, 8)));
        assert_eq!(range("bytes=-2", 8), Some((6, 8)));
        assert_eq!(range("bytes=7-", 8), Some((7, 8)));
        for bad in [
            "bytes=8-",
            "bytes=5-2",
            "bytes=-0",
            "bytes=1-2,3-4",
            "bytes=+1-",
            "bytes=-",
        ] {
            assert_eq!(range(bad, 8), None)
        }
    }
}
