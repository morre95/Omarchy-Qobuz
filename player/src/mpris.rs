use std::{
    env,
    fs::{File, TryLockError},
    path::PathBuf,
    sync::mpsc,
};

use mpris_server::{Metadata, PlaybackStatus, Player, Time, TrackId};
use tokio::sync::watch;

use crate::{
    Input, Options, Result,
    engine::{self, Command, State},
};

const TRACK_PREFIX: &str = "/OmarchyQobuz/track/";

// The MPRIS library permits a new owner to replace the old bus name. Do not
// leave a playing process behind with no controls. The kernel releases this
// lock on exit, including a crash. Never unlink the shared lock file.
fn claim_player() -> Result<File> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    let path = PathBuf::from(runtime).join("omarchy-qobuz-player.lock");
    let file = File::options().create(true).append(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("another native player is already running".into()),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

fn controls(player: &Player, commands: mpsc::SyncSender<Command>) {
    let post = move |cmd| {
        if let Err(mpsc::TrySendError::Full(_)) = commands.try_send(cmd) {
            eprintln!("Player busy, dropping command");
        }
    };
    let action = |cmd: fn() -> Command| {
        let post = post.clone();
        move |_: &Player| post(cmd())
    };
    player.connect_quit(action(|| Command::Quit));
    player.connect_play(action(|| Command::Play));
    player.connect_pause(action(|| Command::Pause));
    player.connect_play_pause(action(|| Command::Toggle));
    player.connect_stop(action(|| Command::Stop));
    player.connect_next(action(|| Command::Next));
    player.connect_previous(action(|| Command::Previous));
    let volume = post.clone();
    player.connect_set_volume(move |_, v| volume(Command::Volume(v)));
    let seek = post.clone();
    player.connect_seek(move |_, offset| seek(Command::Seek(offset.as_micros())));
    player.connect_set_position(move |player, id, pos| {
        if player.metadata().trackid().as_ref() == Some(id)
            && let Some(generation) = id
                .as_str()
                .strip_prefix(TRACK_PREFIX)
                .and_then(|s| s.parse().ok())
        {
            post(Command::SetPosition {
                generation,
                us: pos.as_micros(),
            });
        }
    });
}

fn metadata(state: &State) -> Result<Metadata> {
    let Some(info) = &state.info else {
        return Ok(Metadata::new());
    };
    let id = TrackId::try_from(format!("{TRACK_PREFIX}{}", state.generation).as_str())?;
    let mut data = Metadata::builder()
        .trackid(id)
        .title(info.title.clone())
        .artist(info.artists.clone())
        .album(info.album.clone());
    if !info.tags.cover.is_empty() {
        data = data.art_url(info.tags.cover.clone());
    }
    if let Some(us) = info.length_us {
        data = data.length(Time::from_micros(us));
    }
    Ok(data.build())
}

async fn publish(player: &Player, previous: &State, state: &State) -> Result<()> {
    let changed =
        state.generation != previous.generation || state.info.is_some() != previous.info.is_some();
    let position = Time::from_micros(state.position);
    player.set_position(position);
    if changed {
        player.set_metadata(metadata(state)?).await?;
    }
    player.set_can_play(state.can_play).await?;
    player.set_can_pause(state.info.is_some()).await?;
    player
        .set_can_seek(state.info.as_ref().is_some_and(|i| i.seekable))
        .await?;
    player.set_can_go_previous(state.previous).await?;
    player.set_can_go_next(state.next).await?;
    player.set_volume(state.volume).await?;
    let status = if state.info.is_none() {
        PlaybackStatus::Stopped
    } else if state.paused {
        PlaybackStatus::Paused
    } else {
        PlaybackStatus::Playing
    };
    player.set_playback_status(status).await?;
    if state.jumps != previous.jumps && state.info.is_some() {
        player.seeked(position).await?;
    }
    Ok(())
}

pub(crate) async fn serve(
    queue: Vec<Box<dyn Input>>,
    options: Options,
    roots: crate::library::Roots,
) -> Result<()> {
    let _instance = claim_player()?;
    let (commands, rx) = mpsc::sync_channel(64);
    let (changes, queue_state) = watch::channel(engine::Queue::default());
    let _socket = crate::socket::serve(roots, commands.clone(), queue_state)?;
    let player = Player::builder("OmarchyQobuz")
        .identity("Omarchy Qobuz Player")
        .can_quit(true)
        .build()
        .await?;
    controls(&player, commands);
    let mut previous = State::default();
    let (snapshot, mut updates) = watch::channel(previous.clone());
    let mut worker =
        tokio::task::spawn_blocking(move || engine::play(queue, options, rx, snapshot, changes));
    let server = player.run();
    tokio::pin!(server);
    loop {
        tokio::select! {
            _ = &mut server => return Err("MPRIS server stopped".into()),
            result = &mut worker => return result?,
            updated = updates.changed() => {
                if updated.is_err() { return worker.await?; }
                let state = updates.borrow_and_update().clone();
                publish(&player, &previous, &state).await?;
                previous = state;
            }
        }
    }
}
