//! Local playback preferences and loudness. No file I/O in the audio callback.
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
};

use crate::{
    Result,
    decode::Reader,
    library::{Catalog, key},
};
use ebur128::{EbuR128, Mode, energy_to_loudness};
use serde::{Deserialize, Serialize};
use symphonia::core::meta::{StandardTagKey, Tag};

const TARGET: f64 = -14.0;
const REPLAYGAIN_REFERENCE: f64 = -18.0;
const CEILING: f64 = -1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Normalization {
    #[default]
    Off,
    Track,
    Album,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub gapless: bool,
    pub normalization: Normalization,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gapless: true,
            normalization: Normalization::Off,
        }
    }
}

fn directory(env_key: &str, fallback: &str) -> Option<PathBuf> {
    env::var_os(env_key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(fallback)))
        .map(|p| p.join("omarchy-qobuz"))
}

fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    fs::create_dir_all(path.parent().ok_or("missing directory")?)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec(value)?)?;
    fs::rename(temp, path)?;
    Ok(())
}

impl Settings {
    fn file() -> Option<PathBuf> {
        Some(directory("XDG_STATE_HOME", ".local/state")?.join("playback.json"))
    }
    fn load() -> Option<Self> {
        serde_json::from_slice(&fs::read(Self::file()?).ok()?).ok()
    }
    pub fn store(self) -> Result<()> {
        save(&Self::file().ok_or("no state directory")?, &self)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ReplayGain {
    track_db: Option<f64>,
    track_peak: Option<f64>,
    album_db: Option<f64>,
    album_peak: Option<f64>,
}

impl ReplayGain {
    pub fn read(&mut self, tag: &Tag) {
        use StandardTagKey::*;
        let (target, peak) = match tag.std_key {
            Some(ReplayGainTrackGain) => (&mut self.track_db, false),
            Some(ReplayGainTrackPeak) => (&mut self.track_peak, true),
            Some(ReplayGainAlbumGain) => (&mut self.album_db, false),
            Some(ReplayGainAlbumPeak) => (&mut self.album_peak, true),
            _ => return,
        };
        let value = tag.value.to_string().to_ascii_lowercase();
        *target = value
            .trim()
            .trim_end_matches("db")
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| {
                if peak {
                    *v > 0.0 && *v <= 16.0
                } else {
                    (-60.0..=40.0).contains(v)
                }
            });
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default)]
struct Measurement {
    blocks: u64,
    energy: f64,
    peak: f64,
}

impl Measurement {
    fn loudness(self) -> Option<f64> {
        (self.blocks > 0 && self.energy > 0.0)
            .then(|| energy_to_loudness(self.energy / self.blocks as f64))
    }
}

fn factor(db: f64, peak: f64) -> f32 {
    if !db.is_finite() {
        return 1.0;
    }
    let limit = if peak > 0.0 {
        CEILING - 20.0 * peak.log10()
    } else {
        0.0
    };
    10.0_f64.powf(db.min(12.0).min(limit) / 20.0) as f32
}

fn measure(path: &PathBuf, cancel: &AtomicBool) -> Result<Measurement> {
    let meta = path.metadata()?;
    let id = key((path, meta.len(), meta.modified()?));
    let cache = directory("XDG_CACHE_HOME", ".cache")
        .map(|dir| dir.join("loudness-v1").join(format!("{id}.json")));
    if let Some(ref file) = cache
        && let Ok(data) = fs::read(file)
        && let Ok(m) = serde_json::from_slice::<Measurement>(&data)
        && (0.0..=64.0).contains(&m.peak)
        && m.energy >= 0.0
        && m.blocks < 1_000_000_000
    {
        return Ok(m);
    }
    let mut reader = Reader::open(path)?;
    let channels = u32::from(reader.info.channels.get());
    let mut analyzer = EbuR128::new(
        channels,
        reader.info.rate.get(),
        Mode::I | Mode::TRUE_PEAK | Mode::HISTOGRAM,
    )?;
    while let Some(pcm) = reader.packet()? {
        if cancel.load(Ordering::Relaxed) {
            return Err("analysis cancelled".into());
        }
        analyzer.add_frames_f32(&pcm)?;
    }
    let mut peak = 0.0_f64;
    for ch in 0..channels {
        peak = peak.max(analyzer.true_peak(ch)?);
    }
    let (blocks, energy) = analyzer.gating_block_count_and_energy().unwrap_or_default();
    let m = Measurement {
        blocks,
        energy,
        peak,
    };
    if let Some(file) = cache {
        let _ = save(&file, &m);
    }
    Ok(m)
}

#[derive(Default, Clone, Copy)]
struct Levels {
    track: Measurement,
    album: Option<Measurement>,
    album_db: Option<f64>,
}

struct Scan {
    cancel: Arc<AtomicBool>,
    updates: Receiver<Vec<(PathBuf, Levels)>>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Scan {
    fn start(catalog: Arc<Catalog>) -> Option<Self> {
        let (tx, updates) = mpsc::sync_channel(8);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::Builder::new()
            .name("loudness".into())
            .spawn(move || {
                for group in catalog.albums.values() {
                    let mut album = Measurement::default();
                    let mut members = Vec::new();
                    let mut common_db = group.first().and_then(|(_, tags)| tags.album_db);
                    for (path, tags) in group {
                        if tags.album_db != common_db {
                            common_db = None;
                        }
                        album.peak = album.peak.max(tags.album_peak.unwrap_or_default());
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let Ok(track) = measure(path, &stop) else {
                            continue;
                        };
                        album.peak = album.peak.max(track.peak);
                        album.energy += track.energy;
                        album.blocks += track.blocks;
                        let level = Levels {
                            track,
                            ..Default::default()
                        };
                        members.push((path.clone(), level));
                        if group.len() > 1 && tx.send(vec![(path.clone(), level)]).is_err() {
                            return;
                        }
                    }
                    // Follow ebur128's ReplayGain example. Use the same gated
                    // energy and maximum true peak for every file on an album.
                    if members.len() == group.len() {
                        for (_, level) in &mut members {
                            level.album = Some(album);
                            level.album_db = common_db;
                        }
                        if tx.send(members).is_err() {
                            return;
                        }
                    }
                }
            })
            .ok()?;
        Some(Self { cancel, updates })
    }
}

#[derive(Default)]
pub(crate) struct Sound {
    pub settings: Settings,
    catalog: Option<Arc<Catalog>>,
    levels: HashMap<PathBuf, Levels>,
    scan: Option<Scan>,
}

impl Sound {
    pub fn load() -> Self {
        Self {
            settings: Settings::load().unwrap_or_default(),
            ..Self::default()
        }
    }
    pub fn catalog(&mut self, catalog: Arc<Catalog>) {
        self.levels.clear();
        self.catalog = Some(catalog);
        self.restart();
    }
    pub fn change(&mut self, settings: Settings) -> Result<()> {
        settings.store()?;
        let was_off = self.settings.normalization == Normalization::Off;
        self.settings = settings;
        if was_off || settings.normalization == Normalization::Off {
            self.restart();
        }
        Ok(())
    }
    fn restart(&mut self) {
        self.scan = None;
        if self.settings.normalization != Normalization::Off
            && let Some(catalog) = &self.catalog
        {
            self.scan = Scan::start(catalog.clone());
        }
    }
    pub fn analyzing(&self) -> bool {
        self.scan.is_some()
    }
    pub fn poll(&mut self) -> bool {
        let Some(scan) = &self.scan else { return false };
        for _ in 0..64 {
            match scan.updates.try_recv() {
                Ok(group) => self.levels.extend(group),
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    return true;
                }
            }
        }
        false
    }
    pub fn gain(&self, path: Option<&Path>, tags: ReplayGain) -> f32 {
        let Some(path) = path else { return 1.0 };
        let levels = self.levels.get(path);
        let (gain, peak, measured) = match self.settings.normalization {
            Normalization::Off => return 1.0,
            Normalization::Track => (tags.track_db, tags.track_peak, levels.map(|v| v.track)),
            Normalization::Album => match levels.filter(|v| v.album.is_some()) {
                Some(v) => (v.album_db, None, v.album),
                None => (tags.album_db, tags.album_peak, None),
            },
        };
        let db = gain
            .map(|g| g + TARGET - REPLAYGAIN_REFERENCE)
            .or_else(|| measured?.loudness().map(|l| TARGET - l));
        let peak = peak
            .unwrap_or_default()
            .max(measured.map_or(0.0, |m| m.peak));
        db.map_or(1.0, |v| factor(v, peak))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use symphonia::core::meta::Value;

    #[test]
    fn replaygain_uses_its_reference_and_limits_boost() {
        let mut tags = ReplayGain::default();
        for (field, text) in [
            (StandardTagKey::ReplayGainTrackGain, " -10.0 dB "),
            (StandardTagKey::ReplayGainTrackPeak, "0.95"),
            (StandardTagKey::ReplayGainAlbumGain, "+8 DB"),
            (StandardTagKey::ReplayGainAlbumPeak, "0.8"),
        ] {
            tags.read(&Tag::new(Some(field), "", Value::String(text.into())));
        }
        let path = Some(Path::new("record.flac"));
        let mut sound = Sound::default();
        assert_eq!(sound.gain(path, tags), 1.0);
        sound.settings.normalization = Normalization::Track;
        assert!((20.0 * sound.gain(path, tags).log10() + 6.0).abs() < 0.001);
        assert_eq!(sound.gain(None, tags), 1.0);
        sound.settings.normalization = Normalization::Album;
        let ceiling = 10.0_f32.powf(-1.0 / 20.0);
        assert!((sound.gain(path, tags) * 0.8 - ceiling).abs() < 0.0001);
        assert_eq!(factor(f64::NAN, 0.5), 1.0);
        assert_eq!(factor(12.0, 0.0), 1.0);
        assert!(factor(60.0, 0.01) < 4.0);
    }

    #[test]
    fn silence_missing_data_and_invalid_tags_are_neutral() {
        let mut sound = Sound::default();
        sound.settings.normalization = Normalization::Track;
        let path = Path::new("empty.wav");
        let mut tags = ReplayGain::default();
        tags.read(&Tag::new(
            Some(StandardTagKey::ReplayGainTrackGain),
            "",
            Value::String("NaN".into()),
        ));
        assert_eq!(sound.gain(Some(path), tags), 1.0);
        sound.levels.insert(path.to_owned(), Levels::default());
        assert_eq!(sound.gain(Some(path), tags), 1.0);
        assert!(
            serde_json::from_str::<Settings>(r#"{"gapless":true,"normalization":"unexpected"}"#)
                .is_err()
        );
    }

    #[test]
    fn completed_album_analysis_ignores_conflicting_track_metadata() {
        let mut sound = Sound::default();
        sound.settings.normalization = Normalization::Album;
        let mut tags = ReplayGain {
            album_db: Some(-12.0),
            ..Default::default()
        };
        let path = Path::new("test.flac");
        let album = Measurement {
            blocks: 2,
            energy: 0.01,
            peak: 0.5,
        };
        sound.levels.insert(
            path.to_owned(),
            Levels {
                album: Some(album),
                ..Default::default()
            },
        );
        let gain = sound.gain(Some(path), tags);
        tags.album_db = None;
        assert_eq!(gain, sound.gain(Some(path), tags));
        assert!(gain > 1.0);
    }
}
