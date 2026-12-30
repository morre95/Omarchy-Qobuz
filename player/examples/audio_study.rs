//! Isolated playback experiment for tests/native/measure_transitions.py.
//! Fixtures are one second long. Never buffer whole albums in the real player.
use std::{env, fs::File, io::ErrorKind, path::Path, thread, time::Duration};

use omarchy_qobuz_player::Result;
use rodio::{DeviceSinkBuilder, Player, buffer::SamplesBuffer};
use symphonia::{
    core::{
        audio::SampleBuffer,
        errors::Error,
        formats::FormatOptions,
        io::MediaSourceStream,
        meta::{Metadata, StandardTagKey},
        probe::Hint,
    },
    default::{get_codecs, get_probe},
};

#[derive(Default)]
struct Level {
    gain_db: Option<f32>,
    peak: Option<f32>,
}

impl Level {
    fn read(&mut self, metadata: Metadata<'_>) {
        let Some(revision) = metadata.current() else {
            return;
        };
        for tag in revision.tags() {
            let value = tag.value.to_string().to_ascii_lowercase();
            let number = value
                .trim()
                .trim_end_matches("db")
                .trim()
                .parse::<f32>()
                .ok();
            match tag.std_key {
                Some(StandardTagKey::ReplayGainTrackGain) => {
                    self.gain_db = number.filter(|v| (-60.0..=24.0).contains(v));
                }
                Some(StandardTagKey::ReplayGainTrackPeak) => {
                    self.peak = number.filter(|v| v.is_finite() && *v > 0.0);
                }
                _ => {}
            }
        }
    }

    fn factor(&self, measured_peak: f32) -> f32 {
        let Some(db) = self.gain_db else { return 1.0 };
        let peak = measured_peak.max(self.peak.unwrap_or(0.0));
        if peak == 0.0 {
            return 1.0;
        }
        10.0_f32.powf(db / 20.0).min(1.0 / peak)
    }
}

fn decode(path: &Path) -> Result<SamplesBuffer> {
    let src = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut probe = get_probe().format(&Hint::new(), src, &options, &Default::default())?;
    let mut level = Level::default();
    if let Some(tags) = probe.metadata.get() {
        level.read(tags);
    }
    level.read(probe.format.metadata());
    let track = probe
        .format
        .default_track()
        .ok_or("missing fixture track")?;
    let id = track.id;
    let rate = track.codec_params.sample_rate.ok_or("missing rate")?;
    let mut decoder = get_codecs().make(&track.codec_params, &Default::default())?;
    let mut pcm = Vec::new();
    loop {
        let packet = match probe.format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(err)) if err.kind() == ErrorKind::UnexpectedEof => break,
            Err(err) => return Err(err.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        if decoded.spec().channels.count() != 2
            || decoded.spec().rate != rate
            || pcm.len() + decoded.frames() * 2 > 192_000
        {
            return Err("expected short stereo test fixture".into());
        }
        if decoded.frames() > 0 {
            let mut buffer = SampleBuffer::<f32>::new(decoded.frames() as u64, *decoded.spec());
            buffer.copy_interleaved_ref(decoded);
            pcm.extend_from_slice(buffer.samples());
        }
    }
    if pcm.len() != 2 * rate as usize {
        return Err(format!("expected {rate} frames, decoded {}", pcm.len() / 2).into());
    }
    let peak = pcm.iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
    let gain = level.factor(peak);
    for sample in &mut pcm {
        *sample *= gain;
    }
    eprintln!("{} frames at {rate} Hz, gain {gain:.4}", pcm.len() / 2);
    Ok(SamplesBuffer::new(2.try_into()?, rate.try_into()?, pcm))
}

fn main() -> Result<()> {
    let dir = env::var_os("QOBUZ_TEST_SESSION").ok_or("run through with-session.sh")?;
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some("--exit-after-queue".as_ref())
        || !(2..=3).contains(&args.len())
    {
        return Err("expected two or three fixtures".into());
    }
    let mut device = DeviceSinkBuilder::from_default_device()?
        .with_sample_rate(48_000.try_into()?)
        .open_sink_or_fallback()?;
    device.log_on_drop(false);
    eprintln!("Application stream {} Hz.", device.config().sample_rate());
    let player = Player::connect_new(device.mixer());
    for file in args {
        let path = Path::new(&file);
        if path.parent() != Some(Path::new(&dir)) || path.is_symlink() {
            return Err("expected a session fixture".into());
        }
        player.append(decode(path)?);
    }
    player.sleep_until_end();
    thread::sleep(Duration::from_millis(100));
    Ok(())
}
