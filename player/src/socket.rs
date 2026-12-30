//! A private newline-delimited JSON channel for the parts MPRIS does not
//! cover. Only the playback worker commits edits. Clients get full snapshots.
use std::{
    env, fs, io,
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
};

use serde::Deserialize;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::{mpsc, oneshot, watch},
};

use crate::{
    engine::{Command, Edit, Queue},
    library::{Catalog, Roots},
};

const MAX_REQUEST: u64 = 512 * 1024;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Request {
    Discover,
    Cast {
        id: String,
    },
    Sound {
        gapless: bool,
        normalization: crate::sound::Normalization,
    },
    Replace {
        ids: Vec<String>,
        start: usize,
    },
    Append {
        ids: Vec<String>,
    },
    Move {
        from: usize,
        to: usize,
        rev: u64,
    },
    Remove {
        index: usize,
        rev: u64,
    },
    Jump {
        index: usize,
        rev: u64,
    },
    Clear {
        rev: u64,
    },
    Refresh,
}

#[derive(Clone)]
struct Client {
    catalog: watch::Receiver<Arc<Catalog>>,
    queue: watch::Receiver<Queue>,
    commands: SyncSender<Command>,
    refresh: mpsc::Sender<()>,
}

impl Client {
    fn resolve(&self, ids: Vec<String>) -> Option<Vec<PathBuf>> {
        if ids.is_empty() || ids.len() > crate::library::MAX_SONGS {
            return None;
        }
        let catalog = self.catalog.borrow();
        ids.iter()
            .map(|id| catalog.paths.get(id).cloned())
            .collect()
    }

    async fn request(&self, line: &[u8]) -> Option<()> {
        let edit = match serde_json::from_slice(line).ok()? {
            Request::Discover => Edit::Discover,
            Request::Cast { id } => Edit::Cast(id),
            Request::Sound {
                gapless,
                normalization,
            } => Edit::Sound(crate::sound::Settings {
                gapless,
                normalization,
            }),
            Request::Refresh => return self.refresh.try_send(()).ok(),
            Request::Append { ids } => Edit::Append(self.resolve(ids)?),
            Request::Replace { ids, start } => Edit::Replace(self.resolve(ids)?, start),
            Request::Move { from, to, rev } => Edit::Move(from, to, rev),
            Request::Remove { index, rev } => Edit::Remove(index, rev),
            Request::Jump { index, rev } => Edit::Jump(index, rev),
            Request::Clear { rev } => Edit::Clear(rev),
        };
        let (reply, result) = oneshot::channel();
        self.commands.try_send(Command::Edit(edit, reply)).ok()?;
        result.await.ok()?.then_some(())
    }

    async fn serve(mut self, stream: UnixStream) -> io::Result<()> {
        let (input, mut out) = stream.into_split();
        let mut reader = BufReader::new(input).take(MAX_REQUEST);
        let mut line = Vec::new();
        self.catalog.mark_changed();
        self.queue.mark_changed();
        loop {
            tokio::select! {
                result = self.catalog.changed() => {
                    if result.is_err() {break;}
                    let snapshot = self.catalog.borrow_and_update().clone();
                    out.write_all(snapshot.json.as_bytes()).await?;
                }
                result = self.queue.changed() => {
                    if result.is_err() {break;}
                    let mut data = serde_json::to_vec(&*self.queue.borrow_and_update())?;
                    data.push(b'\n');
                    out.write_all(&data).await?;
                }
                read = reader.read_until(b'\n', &mut line) => {
                    if read? == 0 || !line.ends_with(b"\n") {break;}
                    if self.request(&line).await.is_none() {
                        out.write_all(b"{\"error\":true}\n").await?;
                    }
                    line.clear();
                    reader.set_limit(MAX_REQUEST);
                }
            }
        }
        Ok(())
    }
}

pub(crate) struct Socket {
    path: PathBuf,
    cancelled: Arc<AtomicBool>,
    listener: tokio::task::JoinHandle<()>,
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.listener.abort();
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn serve(
    roots: Roots,
    commands: SyncSender<Command>,
    queue: watch::Receiver<Queue>,
) -> crate::Result<Socket> {
    let path = PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("missing runtime directory")?)
        .join("omarchy-qobuz-player.sock");
    // The caller holds the instance lock. A socket here is left by a crash.
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket())
    {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;

    let browsing = matches!(roots, Roots::Directories(_));
    let scanning = Arc::new(Catalog {
        json: format!("{{\"scanning\":true,\"browse\":{browsing}}}\n"),
        ..Default::default()
    });
    let (updates, catalog) = watch::channel(scanning.clone());
    let (refresh, mut requests) = mpsc::channel(1);
    // Runtime shutdown waits for blocking tasks. Do not finish walking
    // thousands of files after a user has quit the player.
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    let analysis = commands.clone();
    tokio::spawn(async move {
        let roots = Arc::new(roots);
        loop {
            let folders = roots.clone();
            let stop = stop.clone();
            let Ok(snapshot) =
                tokio::task::spawn_blocking(move || folders.scan(|| stop.load(Ordering::Relaxed)))
                    .await
            else {
                break;
            };
            let snapshot = Arc::new(snapshot);
            updates.send_replace(snapshot.clone());
            if analysis.try_send(Command::Catalog(snapshot)).is_err() {
                eprintln!("Library busy, skipping loudness scan");
            }
            if requests.recv().await.is_none() {
                break;
            }
            updates.send_replace(scanning.clone());
        }
    });
    let client = Client {
        catalog,
        queue,
        commands,
        refresh,
    };
    let listener = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(client.clone().serve(stream));
        }
    });
    Ok(Socket {
        path,
        cancelled,
        listener,
    })
}
