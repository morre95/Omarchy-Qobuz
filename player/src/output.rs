//! Only decoded, interleaved samples cross into the device callback.
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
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

// A temporary underrun produces complete silent frames. It neither ends the
// track nor advances its position. Only dropping the sender marks EOF.
struct Feed {
    packets: Receiver<Vec<f32>>,
    samples: std::vec::IntoIter<f32>,
    info: Arc<Info>,
    consumed: Arc<AtomicU64>,
    count: u64,
    silent: u16,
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
        self.count += 1;
        if self.count.is_multiple_of(128) || self.samples.len() == 0 {
            self.consumed.store(self.count, Ordering::Relaxed);
        }
        Some(sample)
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

pub(crate) struct Active {
    pub reader: Reader,
    pub player: Player,
    device: MixerDeviceSink,
    errors: Receiver<String>,
    packets: Option<SyncSender<Vec<f32>>>,
    pending: Option<Vec<f32>>,
    consumed: Arc<AtomicU64>,
    offset: i64,
    drained: Option<Instant>,
}

impl Active {
    pub fn start(reader: Reader, first: Vec<f32>, paused: bool, volume: f32) -> Result<Self> {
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
        let mut audio = Self {
            reader,
            player,
            device,
            errors,
            packets: None,
            pending: None,
            consumed: Arc::default(),
            offset: 0,
            drained: None,
        };
        audio.attach(first)?;
        Ok(audio)
    }

    fn attach(&mut self, first: Vec<f32>) -> Result<()> {
        let (tx, packets) = mpsc::sync_channel(PACKETS);
        self.packets = Some(tx);
        self.pending = None;
        self.drained = None;
        self.consumed = Arc::default();
        // Fill before publishing the source to avoid a gap after a short
        // first packet, particularly when seeking into the middle of a packet.
        self.fill()?;
        self.player.append(Feed {
            info: self.reader.info.clone(),
            packets,
            samples: first.into_iter(),
            consumed: self.consumed.clone(),
            count: 0,
            silent: 0,
        });
        Ok(())
    }

    pub fn position(&self) -> i64 {
        let info = &self.reader.info;
        let frames = self.consumed.load(Ordering::Relaxed) / u64::from(info.channels.get());
        self.offset
            .saturating_add(micros(frames, info.rate))
            .min(info.length_us.unwrap_or(i64::MAX))
    }

    pub fn seek(&mut self, us: i64) -> Result<()> {
        let at_end = Some(us) == self.reader.info.length_us;
        if !at_end {
            self.reader.seek(us)?;
        }
        // Never block waiting for the callback to acknowledge a seek. A fresh
        // channel makes packets prefetched before the jump unreachable.
        let next = Player::connect_new(self.device.mixer());
        if self.player.is_paused() {
            next.pause();
        }
        next.set_volume(self.player.volume());
        self.player.stop();
        self.player = next;
        self.offset = us;
        if at_end {
            // Some demuxers reject a seek one frame beyond the last sample.
            // Stay at the end while paused. Play will advance normally.
            self.pending = None;
            self.packets = None;
            self.drained = None;
            return Ok(());
        }
        let first = self
            .reader
            .packet()?
            .ok_or("no audio at the requested position")?;
        self.attach(first)
    }

    /// Keep a bounded lead over the device, yielding to commands between batches.
    fn fill(&mut self) -> Result<()> {
        if let Ok(error) = self.errors.try_recv() {
            return Err(format!("audio output failed: {error}").into());
        }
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

    pub fn pump(&mut self) -> Result<bool> {
        self.fill()?;
        // Rodio consumes the last samples slightly ahead of actual playback.
        // Leave the device open briefly so the final buffer can play out.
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
