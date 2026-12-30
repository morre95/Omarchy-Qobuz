use std::{io::ErrorKind, sync::Arc};

use rodio::{ChannelCount, SampleRate};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::Decoder,
    errors::Error,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
    io::MediaSourceStream,
    meta::{Limit, Metadata, MetadataOptions, StandardTagKey, Value},
    probe::Hint,
    units::TimeBase,
};
use symphonia::default::{get_codecs, get_probe};

use crate::{Input, Result};

#[derive(Debug)]
pub(crate) struct Info {
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub tags: Tags,
    pub rate: SampleRate,
    pub channels: ChannelCount,
    pub length_us: Option<i64>,
    pub seekable: bool,
}

#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Tags {
    #[serde(skip)]
    pub gain: crate::sound::ReplayGain,
    pub album_artist: String,
    pub disc: u32,
    pub number: u32,
    pub year: String,
    pub cover: String,
}

fn number(value: &Value) -> u32 {
    value
        .to_string()
        .split('/')
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_default()
}

pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(1024)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Info {
    fn read_tags(&mut self, metadata: Metadata<'_>) {
        let Some(revision) = metadata.current() else {
            return;
        };
        if self.tags.cover.is_empty() {
            self.tags.cover = crate::library::embedded_cover(revision.visuals());
        }
        for tag in revision.tags() {
            self.tags.gain.read(tag);
            match tag.std_key {
                Some(StandardTagKey::DiscNumber) => self.tags.disc = number(&tag.value),
                Some(StandardTagKey::TrackNumber) => self.tags.number = number(&tag.value),
                Some(StandardTagKey::Date | StandardTagKey::ReleaseDate) => {
                    let year: String = tag.value.to_string().chars().take(4).collect();
                    if year.len() == 4 && year.bytes().all(|c| c.is_ascii_digit()) {
                        self.tags.year = year;
                    }
                }
                _ => {}
            }
            let Value::String(value) = &tag.value else {
                continue;
            };
            let value = clean(value);
            if value.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) => self.title = value,
                Some(StandardTagKey::Album) => self.album = value,
                Some(StandardTagKey::AlbumArtist) => self.tags.album_artist = value,
                Some(StandardTagKey::Artist)
                    if self.artists.len() < 32 && !self.artists.contains(&value) =>
                {
                    self.artists.push(value)
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn micros(frames: u64, rate: SampleRate) -> i64 {
    let us = u128::from(frames) * 1_000_000 / u128::from(rate.get());
    us.min(i64::MAX as u128) as i64
}

pub(crate) struct Reader {
    pub info: Arc<Info>,
    format: Box<dyn FormatReader>,
    codec: Box<dyn Decoder>,
    track: u32,
    skip_frames: u64,
}

impl Reader {
    pub fn open(input: &dyn Input) -> Result<Self> {
        let stream = input.open()?;
        let seekable = stream.is_seekable();
        let metadata_options = MetadataOptions {
            limit_metadata_bytes: Limit::Maximum(1024 * 1024),
            limit_visual_bytes: Limit::Maximum(4 * 1024 * 1024),
        };
        let mut probed = get_probe().format(
            &Hint::new(),
            MediaSourceStream::new(stream, Default::default()),
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &metadata_options,
        )?;
        let track = probed.format.default_track().ok_or("no audio track")?;
        let id = track.id;
        let params = &track.codec_params;
        let rate = params
            .sample_rate
            .and_then(SampleRate::new)
            .ok_or("missing sample rate")?;
        let channels = params
            .channels
            .and_then(|c| ChannelCount::new(c.count() as u16))
            .ok_or("missing channels")?;
        if channels.get() > 2 || !(8000..=384000).contains(&rate.get()) {
            return Err("expected mono or stereo audio at 8–384 kHz".into());
        }
        // FLAC, MPEG audio and PCM WAV use one timestamp tick per sample frame.
        let frame_clock = params.time_base == Some(TimeBase::new(1, rate.get()));
        let length_us = params
            .n_frames
            .filter(|&n| n > 0 && frame_clock)
            .map(|n| micros(n, rate));
        let codec = get_codecs().make(params, &Default::default())?;
        let mut info = Info {
            title: clean(&input.fallback_title()),
            tags: Tags::default(),
            artists: Vec::new(),
            album: String::new(),
            rate,
            channels,
            length_us,
            seekable: seekable && length_us.is_some(),
        };
        if let Some(tags) = probed.metadata.get() {
            info.read_tags(tags);
        }
        info.read_tags(probed.format.metadata());
        if info.tags.cover.is_empty()
            && let Some(path) = input.local_path()
        {
            info.tags.cover = crate::library::folder_cover(path);
        }
        if info.title.is_empty() {
            info.title = "Untitled".into();
        }
        Ok(Self {
            info: Arc::new(info),
            format: probed.format,
            codec,
            track: id,
            skip_frames: 0,
        })
    }

    pub fn seek(&mut self, us: i64) -> Result<()> {
        let ts = u64::try_from(u128::try_from(us)? * u128::from(self.info.rate.get()) / 1_000_000)?;
        let actual = self.format.seek(
            SeekMode::Accurate,
            SeekTo::TimeStamp {
                ts,
                track_id: self.track,
            },
        )?;
        self.codec.reset();
        self.skip_frames = actual.required_ts.saturating_sub(actual.actual_ts);
        Ok(())
    }

    pub fn packet(&mut self) -> Result<Option<Vec<f32>>> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(e.into()),
            };
            if packet.track_id() != self.track {
                continue;
            }
            let decoded = self.codec.decode(&packet)?;
            let channels = self.info.channels.get() as usize;
            if decoded.spec().rate != self.info.rate.get()
                || decoded.spec().channels.count() != channels
            {
                return Err("audio format changed within a track".into());
            }
            let skip = self.skip_frames.min(decoded.frames() as u64);
            self.skip_frames -= skip;
            if skip as usize == decoded.frames() {
                continue;
            }
            let mut pcm = SampleBuffer::<f32>::new(decoded.frames() as u64, *decoded.spec());
            pcm.copy_interleaved_ref(decoded);
            return Ok(Some(pcm.samples()[skip as usize * channels..].to_vec()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MediaSource;
    use std::io::Cursor;
    use symphonia::core::io::ReadOnlySource;

    // One second of 8 kHz mono PCM, with the sample value equal to its index.
    struct Wav(bool);

    impl Input for Wav {
        fn open(&self) -> Result<Box<dyn MediaSource>> {
            let mut wav = b"RIFF".to_vec();
            wav.extend(16036_u32.to_le_bytes());
            wav.extend(b"WAVEfmt ");
            wav.extend(16_u32.to_le_bytes());
            wav.extend([1, 0, 1, 0]);
            wav.extend(8000_u32.to_le_bytes());
            wav.extend(16000_u32.to_le_bytes());
            wav.extend([2, 0, 16, 0]);
            wav.extend(b"data");
            wav.extend(16000_u32.to_le_bytes());
            wav.extend((0..8000_i16).flat_map(i16::to_le_bytes));
            let stream = Cursor::new(wav);
            if self.0 {
                Ok(Box::new(stream))
            } else {
                Ok(Box::new(ReadOnlySource::new(stream)))
            }
        }

        fn fallback_title(&self) -> String {
            "  Test\0\u{202e} track\n".into()
        }
    }

    #[test]
    fn accurate_forward_and_backward_seeks_discard_prior_samples() {
        let mut reader = Reader::open(&Wav(true)).unwrap();
        assert_eq!(reader.info.title, "Test track");
        assert_eq!(reader.info.length_us, Some(1_000_000));
        assert!(reader.info.seekable);
        for frame in [0, 5613, 300, 7999] {
            reader.seek(frame * 125).unwrap();
            let samples = reader.packet().unwrap().unwrap();
            assert_eq!(samples[0], frame as f32 / 32768.0);
        }
        reader.seek(0).unwrap();
        let mut count = 0;
        while let Some(packet) = reader.packet().unwrap() {
            count += packet.len();
        }
        assert_eq!(count, 8000);
    }

    #[test]
    fn sequential_readers_do_not_offer_seeking() {
        let mut reader = Reader::open(&Wav(false)).unwrap();
        assert!(!reader.info.seekable);
        assert!(reader.packet().unwrap().is_some());
    }

    #[test]
    fn untrusted_text_and_large_timestamps_are_bounded() {
        assert_eq!(clean(&"ö".repeat(9000)).chars().count(), 1024);
        assert_eq!(micros(u64::MAX, SampleRate::new(1).unwrap()), i64::MAX);
    }
}
