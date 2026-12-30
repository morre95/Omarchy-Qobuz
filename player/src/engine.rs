//! One worker owns the queue, decoder and output. Commands are evaluated in
//! order against the current track, even when the desktop still shows the last.
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use tokio::sync::watch;

use crate::{
    Input, Options, Result,
    decode::{Info, Reader},
    output::Active,
    sound::{Settings, Sound},
};

#[derive(Debug)]
pub(crate) enum Command {
    Catalog(Arc<crate::library::Catalog>),
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    Quit,
    Edit(Edit, tokio::sync::oneshot::Sender<bool>),
    Volume(f64),
    Seek(i64),
    SetPosition { generation: u64, us: i64 },
}

#[derive(Debug)]
pub(crate) enum Edit {
    Discover,
    Cast(String),
    Sound(Settings),
    Replace(Vec<PathBuf>, usize),
    Append(Vec<PathBuf>),
    Move(usize, usize, u64),
    Remove(usize, u64),
    Jump(usize, u64),
    Clear(u64),
}

#[derive(Default, Clone, serde::Serialize)]
pub(crate) struct Queue {
    pub cast: crate::cast::Status,
    pub sound: Settings,
    pub analyzing: bool,
    pub gain_db: Option<f32>,
    pub rev: u64,
    pub items: Vec<String>,
    pub current: Option<usize>,
}

#[derive(Default, Clone)]
pub(crate) struct State {
    pub generation: u64,
    pub info: Option<Arc<Info>>,
    pub position: i64,
    pub jumps: u64,
    pub paused: bool,
    pub next: bool,
    pub previous: bool,
    pub can_play: bool,
    pub volume: f64,
}

struct Engine {
    cast: crate::cast::Output,
    sound: Sound,
    queue: Vec<Option<Box<dyn Input>>>,
    changes: watch::Sender<Queue>,
    index: usize,
    active: Option<Active>,
    generation: u64,
    jumps: u64,
    volume: f64,
}

fn seek_target(cmd: Command, generation: u64, current: i64, length: i64) -> Option<i64> {
    match cmd {
        Command::Seek(delta) => Some(current.saturating_add(delta).max(0)),
        Command::SetPosition { generation: id, us }
            if id == generation && (0..=length).contains(&us) =>
        {
            Some(us)
        }
        _ => None,
    }
}

impl Engine {
    fn adjacent(&self, forward: bool) -> Option<usize> {
        if forward {
            (self.index + 1..self.queue.len()).find(|&i| self.queue[i].is_some())
        } else {
            (0..self.index).rev().find(|&i| self.queue[i].is_some())
        }
    }

    fn paused(&self) -> bool {
        self.cast.track.as_ref().map_or_else(
            || self.active.as_ref().is_some_and(|a| a.player.is_paused()),
            |t| t.paused,
        )
    }

    fn state(&self) -> State {
        State {
            generation: self.generation,
            info: self
                .active
                .as_ref()
                .map(|a| a.info().clone())
                .or_else(|| self.cast.track.as_ref().map(|t| t.info.clone())),
            position: self
                .active
                .as_ref()
                .map(Active::position)
                .or_else(|| self.cast.track.as_ref().map(|t| t.position()))
                .unwrap_or(0),
            jumps: self.jumps,
            paused: self.paused() || self.cast.loading(),
            next: self.adjacent(true).is_some(),
            previous: self.adjacent(false).is_some(),
            can_play: self.queue.iter().any(Option::is_some),
            volume: self.volume,
        }
    }

    // Validate the first packet before replacing a playing track. An unreadable
    // file is skipped once, without leaving a dead Next or Previous button.
    fn load(&mut self, start: usize, forward: bool, paused: bool) -> Result<bool> {
        let mut candidate = Some(start);
        while let Some(i) = candidate {
            candidate = if forward {
                (i + 1 < self.queue.len()).then_some(i + 1)
            } else {
                i.checked_sub(1)
            };
            let Some(input) = &self.queue[i] else {
                continue;
            };
            let loaded = Reader::open(input.as_ref()).and_then(|mut reader| {
                let first = reader.packet()?.ok_or("no audio samples")?;
                Ok((reader, first))
            });
            match loaded {
                Ok((reader, first)) => {
                    if self.cast.selected() {
                        self.cast.load(
                            input.local_path().ok_or("Cast requires local media")?,
                            reader.info.clone(),
                            self.generation + 1,
                            paused,
                            0,
                        )?;
                        self.active = None;
                        self.index = i;
                        self.generation += 1;
                        return Ok(true);
                    }
                    self.active = None;
                    self.index = i;
                    let gain = self.sound.gain(input.local_path(), reader.info.tags.gain);
                    self.active = Some(Active::start(
                        reader,
                        first,
                        paused,
                        self.volume as f32,
                        gain,
                    )?);
                    self.generation += 1;
                    return Ok(true);
                }
                Err(error) => {
                    eprintln!(
                        "Skipping track {} ({:?}): {error}",
                        i + 1,
                        input.fallback_title()
                    );
                    self.queue[i] = None;
                }
            }
        }
        Ok(false)
    }

    fn advance(&mut self, forward: bool) -> Result<bool> {
        let Some(i) = self.adjacent(forward) else {
            return Ok(false);
        };
        self.load(i, forward, self.paused())
    }

    // Compact skipped files before publishing indices. The revision is
    // checked here on the worker, so stale clicks cannot edit another row.
    fn publish_queue(&mut self, edited: bool) {
        let old_index = self.index;
        self.index = self.queue.iter().take(old_index).flatten().count();
        let before = self.queue.len();
        self.queue.retain(Option::is_some);
        self.index = self.index.min(self.queue.len().saturating_sub(1));
        let current = (self.active.is_some() || self.cast.track.is_some()).then_some(self.index);
        let gain_db = self.active.as_ref().map(|a| 20.0 * a.gain().log10());
        let sound = self.sound.settings;
        let analyzing = self.sound.analyzing();
        self.changes.send_if_modified(|q| {
            if edited || before != self.queue.len() || q.items.len() != self.queue.len() {
                q.items = self
                    .queue
                    .iter()
                    .flatten()
                    .map(|s| s.local_path().map(crate::library::key).unwrap_or_default())
                    .collect();
                q.rev += 1;
            } else if q.current == current
                && q.sound == sound
                && q.analyzing == analyzing
                && q.gain_db == gain_db
                && q.cast == self.cast.status
            {
                return false;
            }
            q.cast = self.cast.status.clone();
            q.current = current;
            q.sound = sound;
            q.analyzing = analyzing;
            q.gain_db = gain_db;
            true
        });
    }

    fn edit(&mut self, edit: Edit) -> Result<()> {
        let len = self.queue.len();
        let version = self.changes.borrow().rev;
        let inputs = |paths: Vec<PathBuf>| {
            paths
                .into_iter()
                .map(|p| Some(Box::new(p) as Box<dyn Input>))
        };
        match edit {
            Edit::Discover => self.cast.discover(),
            Edit::Cast(id) => {
                let state = self.state();
                let paused = self.paused();
                self.cast.select(&id)?;
                // Explicit disconnect stops at the current queue item. Never
                // start the desktop speakers as a side effect of a disconnect.
                if self.cast.selected()
                    && let Some(info) = state.info
                {
                    let path = self.queue[self.index]
                        .as_ref()
                        .and_then(|i| i.local_path())
                        .ok_or("Cast requires local media")?;
                    if let Err(e) =
                        self.cast
                            .load(path, info, self.generation, paused, state.position)
                    {
                        self.cast.select("")?;
                        return Err(e);
                    }
                    self.active = None;
                }
            }
            Edit::Sound(settings) if !self.cast.selected() => {
                self.sound.change(settings)?;
                if let Some(active) = &self.active {
                    let path = self.queue[self.index].as_ref().and_then(|i| i.local_path());
                    active.set_gain(self.sound.gain(path, active.info().tags.gain));
                }
            }
            Edit::Append(paths) if len + paths.len() <= crate::library::MAX_SONGS => {
                self.queue.extend(inputs(paths))
            }
            Edit::Replace(paths, start) if start < paths.len() => {
                let previous = std::mem::replace(&mut self.queue, inputs(paths).collect());
                let index = self.index;
                let loaded = self.load(start, true, false);
                if !matches!(loaded, Ok(true)) {
                    self.queue = previous;
                    self.index = index;
                    return Err(loaded.err().unwrap_or_else(|| "unavailable track".into()));
                }
            }
            Edit::Jump(i, rev) if rev == version && i < len => {
                if !self.load(i, true, false)? {
                    // A file removed on disk can still be playing through an
                    // open descriptor. Keep the queue and transport in sync.
                    if self.queue[self.index].is_none() {
                        self.cast.stop(false);
                        self.active = None;
                    }
                    return Err("unavailable track".into());
                }
            }
            Edit::Move(from, to, rev) if rev == version && from < len && to < len => {
                let entry = self.queue.remove(from);
                self.queue.insert(to, entry);
                self.index = if self.index == from {
                    to
                } else if from < self.index && self.index <= to {
                    self.index - 1
                } else if to <= self.index && self.index < from {
                    self.index + 1
                } else {
                    self.index
                };
            }
            Edit::Remove(i, rev) if rev == version && i < len => {
                self.queue.remove(i);
                if i < self.index {
                    self.index -= 1;
                } else if self.index == i {
                    let paused = self.paused();
                    let playing = self.active.take().is_some() || self.cast.track.is_some();
                    let next = if playing && i < self.queue.len() {
                        self.load(i, true, paused)
                    } else {
                        Ok(false)
                    };
                    if !matches!(next, Ok(true)) {
                        self.cast.stop(false);
                        self.index = i.min(self.queue.len().saturating_sub(1));
                    }
                    next?;
                }
            }
            Edit::Clear(rev) if rev == version => {
                self.cast.stop(false);
                self.active = None;
                self.index = 0;
                self.queue.clear();
            }
            _ => return Err("queue changed".into()),
        }
        Ok(())
    }

    fn command(&mut self, cmd: Command) -> Result<()> {
        match cmd {
            Command::Catalog(catalog) => self.sound.catalog(catalog),
            Command::Edit(edit, reply) => {
                let result = self.edit(edit);
                let _ = reply.send(result.is_ok());
                return result;
            }
            Command::Quit | Command::Stop => {
                self.cast.stop(matches!(cmd, Command::Quit));
                self.active = None;
            }
            Command::Previous => {
                self.advance(false)?;
            }
            Command::Next => {
                self.advance(true)?;
            }
            Command::Pause => {
                self.cast.pause(true)?;
                if let Some(active) = &self.active {
                    active.player.pause();
                }
            }
            Command::Play | Command::Toggle => {
                if self.cast.track.is_some() {
                    self.cast
                        .pause(matches!(cmd, Command::Toggle) && !self.paused())?;
                } else if let Some(active) = &self.active {
                    if matches!(cmd, Command::Toggle) && !self.paused() {
                        active.player.pause();
                    } else {
                        active.player.play();
                    }
                } else if !self.queue.is_empty()
                    && !self.load(self.index, true, false)?
                    && !self.load(0, true, false)?
                {
                    return Err("no playable tracks left".into());
                }
            }
            Command::Volume(v) if v.is_finite() && !self.cast.selected() => {
                self.volume = v.clamp(0.0, 1.0);
                if let Some(active) = &self.active {
                    active.player.set_volume(self.volume as f32);
                }
            }
            Command::Volume(_) => {}
            Command::Seek(_) | Command::SetPosition { .. } => {
                let state = self.state();
                let Some(info) = state.info else {
                    return Ok(());
                };
                let Some(length) = info.length_us.filter(|_| info.seekable) else {
                    return Ok(());
                };
                let Some(us) = seek_target(cmd, self.generation, state.position, length) else {
                    return Ok(());
                };
                if us > length {
                    self.advance(true)?;
                } else {
                    if let Some(active) = &mut self.active {
                        active.seek(us)?;
                    } else {
                        self.cast.seek(us)?;
                    }
                    self.jumps += 1;
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn play(
    queue: Vec<Box<dyn Input>>,
    options: Options,
    commands: Receiver<Command>,
    state: watch::Sender<State>,
    changes: watch::Sender<Queue>,
) -> Result<()> {
    let mut engine = Engine {
        cast: Default::default(),
        sound: Sound::load(),
        queue: queue.into_iter().map(Some).collect(),
        changes,
        index: 0,
        active: None,
        generation: 0,
        jumps: 0,
        volume: 1.0,
    };
    if !engine.queue.is_empty() && !engine.load(0, true, options.paused)? {
        return Err("no playable files".into());
    }
    engine.publish_queue(true);
    state.send_replace(engine.state());
    let mut last_update = Instant::now();
    loop {
        // A stopped or paused player has no work until a command arrives.
        let action = if engine.active.is_none() || engine.paused() {
            if engine.sound.analyzing() || engine.cast.polling() {
                commands.recv_timeout(Duration::from_millis(40))
            } else {
                commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
            }
        } else {
            commands.recv_timeout(Duration::from_millis(8))
        };
        let is_edit = matches!(action, Ok(Command::Edit(..)));
        let edited = is_edit
            && !matches!(
                action,
                Ok(Command::Edit(
                    Edit::Sound(_) | Edit::Discover | Edit::Cast(_),
                    _
                ))
            );
        let invalidate = (is_edit && !matches!(action, Ok(Command::Edit(Edit::Discover, _))))
            || matches!(
                action,
                Ok(Command::Seek(_)
                    | Command::SetPosition { .. }
                    | Command::Next
                    | Command::Previous)
            );
        let changed = engine
            .active
            .as_mut()
            .is_some_and(|active| active.transition(invalidate));
        if changed {
            engine.index += 1;
            engine.generation += 1;
        }
        let analyzed = engine.sound.poll();
        if engine.cast.poll() && !matches!(action, Ok(Command::Quit | Command::Stop)) {
            match engine.load(engine.index + 1, true, false) {
                Ok(true) => {}
                Ok(false) => {
                    engine.cast.stop(false);
                    engine.index = 0;
                }
                Err(e) => {
                    eprintln!("Cast advance failed: {e}");
                    engine.cast.stop(false);
                }
            }
        }
        let tick = action.is_err()
            && !changed
            && !analyzed
            && engine.changes.borrow().cast == engine.cast.status;
        match action {
            Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => {
                engine.cast.stop(true);
                return Ok(());
            }
            Ok(cmd) => {
                if let Err(e) = engine.command(cmd) {
                    if is_edit {
                        eprintln!("Queue edit failed: {e}");
                        engine.publish_queue(false);
                        state.send_replace(engine.state());
                        continue;
                    }
                    // A failed seek can leave the demuxer at an unknown offset.
                    if options.exit_after_queue {
                        return Err(e);
                    }
                    eprintln!("Playback stopped: {e}. Press Play to retry.");
                    engine.cast.stop(false);
                    engine.active = None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        // Refill even during a burst of controls, so commands cannot starve the device.
        if let Some(active) = &mut engine.active
            && !active.player.is_paused()
        {
            if engine.sound.settings.gapless
                && engine.queue[engine.index]
                    .as_ref()
                    .and_then(|input| input.local_path())
                    .is_some()
                && let Some(path) = engine
                    .queue
                    .get(engine.index + 1)
                    .and_then(Option::as_ref)
                    .and_then(|input| input.local_path())
            {
                active.prepare(path, &engine.sound);
            }
            match active.pump() {
                Ok(true) => {
                    if !engine.advance(true)? {
                        if options.exit_after_queue {
                            return Ok(());
                        }
                        engine.active = None;
                        engine.index = engine.queue.iter().position(Option::is_some).unwrap_or(0);
                    }
                }
                Ok(false) if tick => {
                    // A position update never needs to walk the queue.
                    if last_update.elapsed() >= Duration::from_millis(50) {
                        state.send_replace(engine.state());
                        last_update = Instant::now();
                    }
                    continue;
                }
                Ok(false) => {}
                Err(e) if options.exit_after_queue => return Err(e),
                Err(e) => {
                    eprintln!("{e}. Stopped. Press Play to reopen the output.");
                    engine.active = None;
                }
            }
        }
        engine.publish_queue(edited);
        state.send_replace(engine.state());
        last_update = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn queue() -> Engine {
        let (changes, _) = watch::channel(Queue::default());
        let mut engine = Engine {
            cast: Default::default(),
            sound: Sound::default(),
            queue: Vec::new(),
            changes,
            index: 0,
            active: None,
            generation: 0,
            jumps: 0,
            volume: 1.0,
        };
        engine
            .edit(Edit::Append(vec!["a".into(), "b".into(), "a".into()]))
            .unwrap();
        engine.index = 1;
        engine.publish_queue(true);
        engine
    }

    #[test]
    fn moves_preserve_the_selected_occurrence_and_reject_stale_indices() {
        let mut e = queue();
        e.edit(Edit::Move(0, 2, 1)).unwrap();
        e.publish_queue(true);
        assert_eq!(e.index, 0);
        assert!(e.edit(Edit::Remove(1, 1)).is_err());
        assert!(e.edit(Edit::Move(0, 3, 2)).is_err());
        e.edit(Edit::Move(0, 2, 2)).unwrap();
        e.publish_queue(true);
        assert_eq!(e.index, 2);
        e.edit(Edit::Remove(0, 3)).unwrap();
        e.publish_queue(true);
        assert_eq!(e.index, 1);
        assert_eq!(
            e.changes.borrow().items,
            [
                crate::library::key(std::path::Path::new("a")),
                crate::library::key(std::path::Path::new("b"))
            ]
        );
        e.edit(Edit::Clear(4)).unwrap();
        assert!(!e.state().can_play);
    }

    #[test]
    fn failed_replacement_preserves_old_queue_and_cursor() {
        let mut e = queue();
        assert!(e.edit(Edit::Replace(vec![PathBuf::new()], 0)).is_err());
        assert!(e.edit(Edit::Replace(vec![], 0)).is_err());
        assert_eq!((e.index, e.queue.len()), (1, 3));
        e.queue[0] = None;
        e.publish_queue(false);
        assert_eq!((e.index, e.queue.len(), e.changes.borrow().rev), (0, 2, 2));
    }

    #[test]
    fn rejects_stale_and_out_of_bounds_absolute_positions() {
        let target =
            |generation, us| seek_target(Command::SetPosition { generation, us }, 4, 20, 100);
        assert_eq!(target(3, 45), None);
        assert_eq!(target(4, -1), None);
        assert_eq!(target(4, 101), None);
        assert_eq!(target(4, 100), Some(100));
        assert_eq!(target(4, 0), Some(0));
    }

    #[test]
    fn offsets_saturate_and_preserve_next_track_requests() {
        let target = |delta| seek_target(Command::Seek(delta), 1, 25, 100);
        assert_eq!(target(i64::MIN), Some(0));
        assert_eq!(target(-10), Some(15));
        assert_eq!(target(80), Some(105));
        assert_eq!(target(i64::MAX), Some(i64::MAX));
    }
}
