mod mixes;

use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

use omarchy_qobuz_player::{Input, Options, browse, run};

const USAGE: &str = "Usage: omarchy-qobuz-player [--paused] [--exit-after-queue] [--] FILE...
       omarchy-qobuz-player --library [DIRECTORY...]
       omarchy-qobuz-player --daily-mixes < membership.json
Play local FLAC, WAV and MP3 files in order. Control playback over MPRIS.
  --daily-mixes       Read playlist IDs from stdin and print daily selections as JSON
  --library           Browse music folders in Omarchy (default ~/Music)
  --paused            Load the first playable track and wait for Play
  --exit-after-queue  Exit on natural completion instead of waiting for replay
  --                  Treat all remaining arguments as paths";

fn parse(args: impl Iterator<Item = OsString>) -> Result<(Options, Vec<PathBuf>), String> {
    let mut options = Options::default();
    let mut paths = Vec::new();
    let mut flags = true;
    for arg in args {
        match arg.to_str().filter(|_| flags) {
            Some("--") => flags = false,
            Some("--paused") => options.paused = true,
            Some("--exit-after-queue") => options.exit_after_queue = true,
            Some("--help" | "-h") => return Ok((options, Vec::new())),
            Some(s) if s.starts_with('-') => return Err(format!("unknown option {s:?}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.is_empty() {
        return Err("supply at least one audio file".into());
    }
    Ok((options, paths))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|s| s == "--daily-mixes") {
        if args.len() != 1 {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        return finish(mixes::preview());
    }
    if args.peek().is_some_and(|s| s == "--library") {
        let mut paths: Vec<_> = args.skip(1).map(PathBuf::from).collect();
        if paths.is_empty() {
            let Some(home) = env::var_os("HOME") else {
                eprintln!("Specify a music directory when HOME is unset");
                return ExitCode::from(2);
            };
            paths.push(PathBuf::from(home).join("Music"));
        }
        return finish(browse(paths).await);
    }
    let (options, paths) = match parse(args) {
        Ok((_, paths)) if paths.is_empty() => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let tracks = paths
        .into_iter()
        .map(|p| Box::new(p) as Box<dyn Input>)
        .collect();
    finish(run(tracks, options).await)
}

fn finish(result: omarchy_qobuz_player::Result<()>) -> ExitCode {
    if let Err(error) = result {
        eprintln!("omarchy-qobuz-player: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn options_and_literal_paths() {
        let (options, paths) = parse(
            ["--paused", "--", "-song.flac", "one two.wav"]
                .into_iter()
                .map(Into::into),
        )
        .unwrap();
        assert!(options.paused);
        assert_eq!(
            paths,
            [PathBuf::from("-song.flac"), PathBuf::from("one two.wav")]
        );
        assert!(parse(["--typo"].into_iter().map(Into::into)).is_err());
        assert!(parse(std::iter::empty()).is_err());
    }
}
