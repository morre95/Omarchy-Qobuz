//! Only decoded, interleaved samples cross into the device callback.
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    time::{Duration, Instant},
};

use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};

use crate::{
    Result,
    decode::{Info, Reader, micros},
};

const PACKETS: usize = 16;
const WAITING: u8 = 0;
const STARTED: u8 = 1;
const CANCELLED: u8 = 2;

// A temporary underrun produces complete silent frames. It neither ends the
// track nor advances its position. Only dropping the sender marks EOF.
struct Feed {
    packets: Receiver<Vec<f32>>,
    samples: std::vec::IntoIter<f32>,
    info: Arc<Info>,
    consumed: Arc<AtomicU64>,
    count: u64,
    silent: u16,
    target: Arc<AtomicU32>,
    gain: f32,
    step: f32,
    left: u32,
    desired: f32,
}

impl Iterator for Feed {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.silent > 0 {
            self.silent -= 1;
            return Some(0.0);
        }
        if self.samples.len() == 0 {
            match self.packets.try_recv() {
                Ok(packet) => self.samples = packet.into_iter(),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => {
                    self.silent = self.channels().get() * 32 - 1;
                    return Some(0.0);
                }
            }
        }
        let sample = self.samples.next()?;
        // Smooth a user change over 20 ms. Give every channel in a frame
        // exactly the same gain. New tracks start at their full target.
        if self.count.is_multiple_of(128) {
            let gain = f32::from_bits(self.target.load(Ordering::Relaxed));
            if self.count == 0 {
                self.gain = gain;
                self.desired = gain;
            }
            if gain != self.desired {
                self.desired = gain;
                self.left = self.info.rate.get() / 50;
                self.step = (gain - self.gain) / (self.left as f32);
            }
        }
        if self.left > 0
            && self
                .count
                .is_multiple_of(u64::from(self.info.channels.get()))
        {
            self.left -= 1;
            self.gain = if self.left == 0 {
                self.desired
            } else {
                self.gain + self.step
            };
        }
        self.count += 1;
        if self.count.is_multiple_of(128) || self.samples.len() == 0 {
            self.consumed.store(self.count, Ordering::Relaxed);
        }
        Some(if self.gain == 1.0 {
            sample
        } else {
            (sample * self.gain).clamp(-1.0, 1.0)
        })
    }
}

impl Source for Feed {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        self.info.channels
    }
    fn sample_rate(&self) -> SampleRate {
        self.info.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

// Rodio cannot infer the boundary between two unbounded feeds with
// different formats. Convert each source to the device format separately.
// Conversion may read ahead, so signal the transition *after* conversion.
struct Queued {
    input: rodio::source::UniformSourceIterator<Feed>,
    gate: Option<Arc<AtomicU8>>,
}
impl Iterator for Queued {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(gate) = &self.gate {
            if gate
                .compare_exchange(WAITING, STARTED, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return None;
            }
            self.gate = None;
        }
        self.input.next()
    }
}
impl Source for Queued {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        self.input.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.input.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

struct Stream {
    reader: Reader,
    packets: Option<SyncSender<Vec<f32>>>,
    pending: Option<Vec<f32>>,
    consumed: Arc<AtomicU64>,
    state: Arc<AtomicU8>,
    target: Arc<AtomicU32>,
    offset: i64,
}

impl Stream {
    fn new(reader: Reader, first: Vec<f32>, gain: f32) -> Result<(Self, Feed)> {
        let mut stream = Self {
            reader,
            packets: None,
            pending: None,
            consumed: Arc::default(),
            state: Arc::default(),
            target: Arc::new(AtomicU32::new(gain.to_bits())),
            offset: 0,
        };
        let feed = stream.attach(first)?;
        Ok((stream, feed))
    }
    fn attach(&mut self, first: Vec<f32>) -> Result<Feed> {
        let (tx, packets) = mpsc::sync_channel(PACKETS);
        self.packets = Some(tx);
        self.state = Arc::default();
        self.fill()?;
        let gain = self.gain();
        Ok(Feed {
            info: self.reader.info.clone(),
            packets,
            samples: first.into_iter(),
            consumed: self.consumed.clone(),
            count: 0,
            silent: 0,
            target: self.target.clone(),
            gain,
            desired: gain,
            left: 0,
            step: 0.0,
        })
    }

    fn enqueue(&self, feed: Feed, player: &Player, device: &MixerDeviceSink) {
        let config = device.config();
        player.append(Queued {
            input: rodio::source::UniformSourceIterator::new(
                feed,
                config.channel_count(),
                config.sample_rate(),
            ),
            gate: Some(self.state.clone()),
        });
    }
    fn gain(&self) -> f32 {
        f32::from_bits(self.target.load(Ordering::Relaxed))
    }
    fn set_gain(&self, gain: f32) {
        self.target.store(gain.to_bits(), Ordering::Relaxed);
    }
    /// Keep a bounded lead over the device, yielding to commands between batches.
    fn fill(&mut self) -> Result<()> {
        if let Some(tx) = &self.packets {
            for _ in 0..PACKETS {
                let packet = match self.pending.take() {
                    Some(packet) => packet,
                    None => match self.reader.packet() {
                        Ok(Some(packet)) => packet,
                        end => {
                            if let Err(e) = end {
                                eprintln!("Decoding stopped: {e}");
                            }
                            self.packets = None;
                            break;
                        }
                    },
                };
                match tx.try_send(packet) {
                    Ok(()) => {}
                    Err(TrySendError::Full(packet)) => {
                        self.pending = Some(packet);
                        break;
                    }
                    Err(TrySendError::Disconnected(_)) => return Err("audio output closed".into()),
                }
            }
        }
        Ok(())
    }
}

type Prepared = Result<(Stream, Feed)>;
type Job = (std::path::PathBuf, SyncSender<Prepared>);

// A single worker and one pending job bound the cost of rapid queue edits.
fn preloader() -> Option<SyncSender<Job>> {
    let (send, jobs) = mpsc::sync_channel::<Job>(1);
    std::thread::Builder::new()
        .name("next-track".into())
        .spawn(move || {
            while let Ok((file, reply)) = jobs.recv() {
                let result = Reader::open(&file).and_then(|mut reader| {
                    let first = reader.packet()?.ok_or("no audio samples")?;
                    Stream::new(reader, first, 1.0)
                });
                let _ = reply.send(result);
            }
        })
        .ok()?;
    Some(send)
}

pub(crate) struct Active {
    current: Stream,
    pub player: Player,
    device: MixerDeviceSink,
    errors: Receiver<String>,
    drained: Option<Instant>,
    worker: Option<SyncSender<Job>>,
    preparing: Option<Receiver<Prepared>>,
    next: Option<Stream>,
    attempted: bool,
}

impl Active {
    pub fn start(
        reader: Reader,
        first: Vec<f32>,
        paused: bool,
        volume: f32,
        gain: f32,
    ) -> Result<Self> {
        let (tx, errors) = mpsc::sync_channel(1);
        let mut device = DeviceSinkBuilder::from_default_device()?
            .with_sample_rate(reader.info.rate)
            .with_error_callback(move |error| {
                let _ = tx.try_send(error.to_string());
            })
            .open_sink_or_fallback()?;
        device.log_on_drop(false);
        eprintln!(
            "Source {} Hz, {} ch. Application stream {} Hz.",
            reader.info.rate,
            reader.info.channels,
            device.config().sample_rate()
        );
        let player = Player::connect_new(device.mixer());
        player.set_volume(volume);
        if paused {
            player.pause();
        }

        let (current, feed) = Stream::new(reader, first, gain)?;
        current.enqueue(feed, &player, &device);
        Ok(Self {
            current,
            player,
            device,
            errors,
            drained: None,
            worker: None,
            preparing: None,
            next: None,
            attempted: false,
        })
    }

    pub fn info(&self) -> &Arc<Info> {
        &self.current.reader.info
    }

    pub fn set_gain(&self, gain: f32) {
        self.current.set_gain(gain);
    }
    pub fn gain(&self) -> f32 {
        self.current.gain()
    }

    pub fn position(&self) -> i64 {
        let info = self.info();
        let frames = self.current.consumed.load(Ordering::Relaxed) / u64::from(info.channels.get());
        self.current
            .offset
            .saturating_add(micros(frames, info.rate))
            .min(info.length_us.unwrap_or(i64::MAX))
    }

    pub fn seek(&mut self, us: i64) -> Result<()> {
        let at_end = Some(us) == self.info().length_us;
        if !at_end {
            self.current.reader.seek(us)?;
        }
        let next = Player::connect_new(self.device.mixer());
        if self.player.is_paused() {
            next.pause();
        }
        next.set_volume(self.player.volume());
        self.player.stop();
        self.player = next;
        self.current.offset = us;
        self.current.pending = None;
        self.current.packets = None;
        self.current.consumed = Arc::default();
        self.drained = None;
        if at_end {
            return Ok(());
        }
        let first = self
            .current
            .reader
            .packet()?
            .ok_or("no audio at the requested position")?;
        let feed = self.current.attach(first)?;
        self.current.enqueue(feed, &self.player, &self.device);
        Ok(())
    }

    // The device consumes ahead of the UI. A queue edit races only with the
    // first sample. Whichever operation wins the atomic transition owns it.
    pub fn transition(&mut self, invalidate: bool) -> bool {
        if invalidate {
            self.preparing = None;
            self.attempted = false;
        }
        let Some(next) = self.next.as_ref() else {
            return false;
        };
        if invalidate {
            if next
                .state
                .compare_exchange(WAITING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                self.next = None;
                return false;
            }
        } else if next.state.load(Ordering::Acquire) != STARTED {
            return false;
        }
        self.current = self.next.take().unwrap();
        self.attempted = false;
        self.drained = None;
        true
    }

    pub fn prepare(&mut self, path: &std::path::Path, sound: &crate::sound::Sound) {
        if !self.attempted {
            if self.worker.is_none() {
                self.worker = preloader();
            }
            let (tx, rx) = mpsc::sync_channel(1);
            if let Some(worker) = &self.worker {
                match worker.try_send((path.to_owned(), tx)) {
                    Ok(()) => self.preparing = Some(rx),
                    Err(TrySendError::Full(_)) => return,
                    Err(TrySendError::Disconnected(_)) => self.worker = None,
                }
            }
            self.attempted = true;
        }
        if self.current.packets.is_some() {
            return;
        }
        let Some(rx) = &self.preparing else { return };
        match rx.try_recv() {
            Ok(Ok((stream, feed))) => {
                stream.set_gain(sound.gain(Some(path), stream.reader.info.tags.gain));
                stream.enqueue(feed, &self.player, &self.device);
                self.next = Some(stream);
                self.preparing = None;
                self.drained = None;
            }
            Err(TryRecvError::Empty) => {}
            _ => self.preparing = None, // Retry through the normal skip/error path.
        }
    }

    pub fn pump(&mut self) -> Result<bool> {
        if let Ok(error) = self.errors.try_recv() {
            return Err(format!("audio output failed: {error}").into());
        }
        self.current.fill()?;
        if let Some(next) = &mut self.next {
            next.fill()?;
            return Ok(false);
        }
        Ok(self.player.empty()
            && self.drained.get_or_insert_with(Instant::now).elapsed()
                >= Duration::from_millis(100))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underrun_is_silent_and_does_not_consume_or_shift_a_stereo_frame() {
        let (tx, packets) = mpsc::sync_channel(1);
        let mut feed = Feed {
            info: Arc::new(Info {
                title: String::new(),
                tags: Default::default(),
                artists: vec![],
                album: String::new(),
                rate: SampleRate::new(48000).unwrap(),
                channels: ChannelCount::new(2).unwrap(),
                length_us: None,
                seekable: false,
            }),
            packets,
            samples: vec![0.25, 0.75].into_iter(),
            consumed: Arc::default(),
            count: 0,
            silent: 0,

            target: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            gain: 1.0,
            desired: 1.0,
            left: 0,
            step: 0.0,
        };
        assert_eq!(feed.next(), Some(0.25));
        assert_eq!(feed.next(), Some(0.75));
        assert_eq!(feed.next(), Some(0.0));
        tx.send(vec![0.5, -0.5]).unwrap();
        drop(tx);
        for _ in 1..64 {
            assert_eq!(feed.next(), Some(0.0));
        }
        assert_eq!(feed.consumed.load(Ordering::Relaxed), 2);
        assert_eq!(feed.next(), Some(0.5));
        assert_eq!(feed.next(), Some(-0.5));
        assert_eq!(feed.next(), None);
        assert_eq!(feed.consumed.load(Ordering::Relaxed), 4);
    }
}
