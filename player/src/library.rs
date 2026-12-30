//! Scan only explicit library roots. The shell can request IDs from the
//! resulting catalog, never arbitrary file paths.
use std::{
    collections::{BTreeSet, HashMap},
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
};

use serde::Serialize;
use symphonia::core::meta::{StandardVisualKey, Visual};
use url::Url;

use crate::decode::{Reader, Tags};

pub(crate) const MAX_SONGS: usize = 20_000;

pub(crate) enum Roots {
    Directories(Vec<PathBuf>),
    Files(Vec<PathBuf>),
}

pub(crate) fn key(value: impl Hash) -> String {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

fn file_url(path: &Path) -> String {
    std::path::absolute(path)
        .ok()
        .and_then(|p| Url::from_file_path(p).ok())
        .map(String::from)
        .unwrap_or_default()
}

pub(crate) fn folder_cover(path: &Path) -> String {
    let Some(dir) = path.parent() else {
        return String::new();
    };
    for name in [
        "cover.jpg",
        "cover.png",
        "folder.jpg",
        "folder.png",
        "Cover.jpg",
        "Folder.jpg",
        "front.jpg",
        "cover.jpeg",
    ] {
        let path = dir.join(name);
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 8 * 1024 * 1024)
        {
            return file_url(&path);
        }
    }
    String::new()
}

pub(crate) fn embedded_cover(visuals: &[Visual]) -> String {
    let Some(art) = visuals
        .iter()
        .filter(|v| {
            v.data.len() <= 4 * 1024 * 1024
                && (v.data.starts_with(b"\x89PNG\r\n\x1a\n")
                    || v.data.starts_with(&[255, 216, 255]))
        })
        .min_by_key(|v| v.usage != Some(StandardVisualKey::FrontCover))
    else {
        return String::new();
    };
    let Some(base) = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    else {
        return String::new();
    };
    let dir = base.join("omarchy-qobuz/covers");
    let ext = if art.data[0] == 255 { "jpg" } else { "png" };
    let path = dir.join(format!("{}.{ext}", key(&art.data)));
    if !path.is_file() {
        if fs::create_dir_all(&dir).is_err() {
            return String::new();
        }
        let Ok(mut file) = fs::File::create_new(&path) else {
            return String::new();
        };
        if file.write_all(&art.data).is_err() {
            let _ = fs::remove_file(&path);
            return String::new();
        }
    }
    file_url(&path)
}

#[derive(Serialize)]
struct Song<'a> {
    id: &'a str,
    title: &'a str,
    artist: String,
    album: &'a str,
    folder: String,
    directory: String,
    seconds: u64,
    #[serde(flatten)]
    tags: &'a Tags,
}

#[derive(Debug, Default)]
pub(crate) struct Catalog {
    pub albums: HashMap<String, Vec<(PathBuf, crate::sound::ReplayGain)>>,
    pub paths: HashMap<String, PathBuf>,
    pub json: String,
}

impl Roots {
    pub fn scan(&self, cancelled: impl Fn() -> bool) -> Catalog {
        let mut files = BTreeSet::new();
        let mut skipped = 0;
        match self {
            Roots::Files(paths) => files.extend(paths.iter().cloned()),
            Roots::Directories(dirs) => {
                let mut pending = dirs.clone();
                let mut seen = BTreeSet::new();
                while let Some(dir) = pending.pop() {
                    if cancelled() {
                        return Catalog::default();
                    }
                    if files.len() >= MAX_SONGS {
                        skipped += 1;
                        break;
                    }
                    if !seen.insert(dir.clone()) {
                        continue;
                    }
                    let Ok(entries) = fs::read_dir(dir) else {
                        skipped += 1;
                        continue;
                    };
                    for entry in entries.flatten() {
                        let Ok(kind) = entry.file_type() else {
                            continue;
                        };
                        let path = entry.path();
                        if kind.is_dir() {
                            pending.push(path);
                        } else if kind.is_file()
                            && path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                                matches!(s.to_ascii_lowercase().as_str(), "flac" | "wav" | "mp3")
                            })
                        {
                            files.insert(path);
                            if files.len() >= MAX_SONGS {
                                skipped += 1;
                                break;
                            }
                        }
                    }
                }
            }
        }
        let mut paths = HashMap::new();
        let mut albums = HashMap::<String, Vec<_>>::new();
        let mut json = format!(
            "{{\"browse\":{},\"songs\":[",
            matches!(self, Roots::Directories(_))
        );
        for path in files.into_iter().take(MAX_SONGS) {
            if cancelled() {
                return Catalog::default();
            }
            let Ok(reader) = Reader::open(&path) else {
                skipped += 1;
                continue;
            };
            let info = reader.info;
            let id = key(&path);
            let song = Song {
                id: &id,
                title: &info.title,
                album: &info.album,
                artist: info.artists.join(", "),
                folder: key(path.parent()),
                directory: path
                    .parent()
                    .and_then(Path::file_name)
                    .map(|s| crate::decode::clean(&s.to_string_lossy()))
                    .unwrap_or_default(),
                seconds: info.length_us.unwrap_or(0) as u64 / 1_000_000,
                tags: &info.tags,
            };
            let Ok(row) = serde_json::to_string(&song) else {
                continue;
            };
            if json.len() + row.len() > 16 * 1024 * 1024 {
                skipped += 1;
                break;
            }
            if !paths.is_empty() {
                json.push(',');
            }
            json.push_str(&row);
            let artist = if info.tags.album_artist.is_empty() {
                &song.artist
            } else {
                &info.tags.album_artist
            };
            let album = if info.album.is_empty() {
                song.folder
            } else {
                key((artist.to_lowercase(), info.album.to_lowercase()))
            };
            albums
                .entry(album)
                .or_default()
                .push((path.clone(), info.tags.gain));
            paths.insert(id, path);
        }
        json.push_str(&format!("],\"skipped\":{skipped}}}\n"));
        Catalog {
            paths,
            json,
            albums,
        }
    }
}
