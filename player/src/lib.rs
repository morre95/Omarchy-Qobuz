//! Native playback for an editable queue of reopenable audio sources.
mod cast;
mod decode;
mod engine;
mod library;
mod mpris;
#[cfg(feature = "network-audio")]
mod network;
#[cfg(feature = "network-audio")]
pub use network::NetworkInput;
mod output;
mod socket;
mod sound;

use std::fs::File;
use std::path::PathBuf;

pub use symphonia::core::io::MediaSource;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The engine may prepare one adjacent local file during playback. Implementations
/// must bound any blocking I/O and avoid including credentials in errors.
pub trait Input: Send {
    fn open(&self) -> Result<Box<dyn MediaSource>>;
    fn fallback_title(&self) -> String;
    fn local_path(&self) -> Option<&std::path::Path> {
        None
    }
}

impl Input for PathBuf {
    fn local_path(&self) -> Option<&std::path::Path> {
        Some(self)
    }

    fn open(&self) -> Result<Box<dyn MediaSource>> {
        if !self.metadata()?.is_file() {
            return Err("expected a regular file".into());
        }
        Ok(Box::new(File::open(self)?))
    }

    fn fallback_title(&self) -> String {
        self.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

#[derive(Default)]
pub struct Options {
    pub paused: bool,
    pub exit_after_queue: bool,
}

/// Serve the session's MPRIS player until Quit or the requested end of playback.
pub async fn run(queue: Vec<Box<dyn Input>>, options: Options) -> Result<()> {
    if queue.is_empty() {
        return Err("empty play queue".into());
    }
    let files = queue
        .iter()
        .filter_map(|input| input.local_path().map(PathBuf::from))
        .collect();
    mpris::serve(queue, options, library::Roots::Files(files)).await
}

/// Open a library without starting audio or picking an arbitrary first track.
pub async fn browse(directories: Vec<PathBuf>) -> Result<()> {
    mpris::serve(
        vec![],
        Options::default(),
        library::Roots::Directories(directories),
    )
    .await
}
