//! Google Cast for explicit, local library selections.
mod discovery;
mod http;
mod session;
mod wire;

use crate::{Result, decode::Info};
use discovery::{Device, Receiver};
use session::{Action, Event, Load, Worker};
use std::{path::Path, sync::Arc, time::Instant};
use tokio::sync::oneshot;

#[derive(Clone, Default, PartialEq, serde::Serialize)]
pub(crate) struct Status {
    scanning: bool,
    devices: Vec<Receiver>,
    selected: Option<Receiver>,
    loading: bool,
    error: Option<&'static str>,
}

pub(crate) struct Track {
    pub info: Arc<Info>,
    pub paused: bool,
    position: i64,
    updated: Instant,
    generation: u64,
    running: bool,
}

impl Track {
    pub fn position(&self) -> i64 {
        let elapsed = if self.running && !self.paused {
            self.updated.elapsed().as_micros() as i64
        } else {
            0
        };
        (self.position.saturating_add(elapsed)).min(self.info.length_us.unwrap_or(i64::MAX))
    }
}

#[derive(Default)]
pub(crate) struct Output {
    pub status: Status,
    devices: Vec<Device>,
    scan: Option<oneshot::Receiver<Result<Vec<Device>>>>,
    selected: Option<Device>,
    worker: Option<Worker>,
    pub track: Option<Track>,
}

impl Output {
    pub fn discover(&mut self) {
        if self.scan.is_some() {
            return;
        }
        let (tx, rx) = oneshot::channel();
        self.scan = Some(rx);
        self.status.scanning = true;
        self.status.error = None;
        tokio::spawn(async move {
            let _ = tx.send(discovery::scan().await);
        });
    }
    pub fn loading(&self) -> bool {
        self.status.loading
    }
    pub fn selected(&self) -> bool {
        self.selected.is_some()
    }
    pub fn polling(&self) -> bool {
        self.scan.is_some() || self.worker.is_some()
    }
    pub fn select(&mut self, id: &str) -> Result<()> {
        let device = if id.is_empty() {
            None
        } else {
            Some(
                self.devices
                    .iter()
                    .find(|d| d.public.id == id && d.public.online)
                    .ok_or("receiver unavailable")?
                    .clone(),
            )
        };
        self.stop(false);
        self.selected = device;
        self.status.selected = self.selected.as_ref().map(|d| d.public.clone());
        self.status.error = None;
        Ok(())
    }
    pub fn stop(&mut self, quitting: bool) {
        if let Some(worker) = self.worker.take() {
            worker.shutdown(quitting)
        }
        self.track = None;
        self.status.loading = false;
    }
    pub fn load(
        &mut self,
        path: &Path,
        info: Arc<Info>,
        generation: u64,
        paused: bool,
        position: i64,
    ) -> Result<()> {
        let media = http::Media::open(path)?;
        let device = self.selected.as_ref().ok_or("no receiver selected")?;
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::spawn(device.clone()));
        worker
            .tx
            .try_send(Action::Load(Load {
                generation,
                media,
                info: info.clone(),
                paused,
                position,
            }))
            .map_err(|_| "Cast unavailable")?;
        self.track = Some(Track {
            info,
            paused,
            position,
            updated: Instant::now(),
            generation,
            running: false,
        });
        self.status.error = None;
        self.status.loading = true;
        Ok(())
    }
    pub fn pause(&mut self, paused: bool) -> Result<()> {
        if let (Some(w), Some(t)) = (&self.worker, &mut self.track) {
            w.tx.try_send(Action::Pause(paused))
                .map_err(|_| "Cast unavailable")?;
            t.position = t.position();
            t.updated = Instant::now();
            t.paused = paused;
        }
        Ok(())
    }
    pub fn seek(&mut self, position: i64) -> Result<()> {
        if let (Some(w), Some(t)) = (&self.worker, &mut self.track) {
            w.tx.try_send(Action::Seek(position))
                .map_err(|_| "Cast unavailable")?;
            t.position = position;
            t.updated = Instant::now();
        }
        Ok(())
    }
    // A natural end advances the existing Rust queue. Disconnection, a
    // different sender and media errors must never start another song.
    pub fn poll(&mut self) -> bool {
        if let Some(scan) = &mut self.scan {
            match scan.try_recv() {
                Err(oneshot::error::TryRecvError::Empty) => {}
                result => {
                    self.scan = None;
                    self.status.scanning = false;
                    self.devices = match result {
                        Ok(Ok(devices)) => devices,
                        _ => {
                            self.status.error = Some("castDiscovery");
                            vec![]
                        }
                    };
                    self.status.devices = self.devices.iter().map(|d| d.public.clone()).collect();
                }
            }
        }
        let (Some(worker), Some(t)) = (&mut self.worker, &mut self.track) else {
            return false;
        };
        let event = match worker.rx.has_changed() {
            Ok(false) => return false,
            Ok(true) => *worker.rx.borrow_and_update(),
            Err(_) => match *worker.rx.borrow() {
                e @ (Event::Failed(_) | Event::Stopped) => e,
                _ => Event::Failed("castNetwork"),
            },
        };
        match event {
            Event::Status {
                generation,
                paused,
                position,
            } if generation == t.generation => {
                t.paused = paused;
                t.position = position;
                t.updated = Instant::now();
                t.running = true;
                self.status.loading = false;
            }
            Event::Loading => {
                t.position = t.position();
                t.running = false;
                self.status.loading = true;
            }
            Event::Finished(generation) if generation == t.generation => return true,
            Event::Stopped => self.stop(false),
            Event::Failed(reason) => {
                self.stop(false);
                self.status.error = Some(reason);
            }
            _ => {}
        }
        false
    }
}

fn token() -> crate::Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|_| "system randomness unavailable")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
#[tokio::test]
#[ignore = "read-only Cast status probe on the user's LAN"]
async fn probe_receivers() {
    let devices = discovery::scan().await.unwrap();
    for d in &devices {
        println!("{} status confirmed: {}", d.public.model, d.public.online);
    }
    assert!(devices.iter().any(|d| d.public.online));
}
