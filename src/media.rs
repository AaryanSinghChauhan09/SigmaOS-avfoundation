//! AVFoundation-style media model: assets, tracks (audio/video/
//! subtitle), media-type negotiation, time ranges, and capture
//! device registry.
#![forbid(unsafe_code)]

/// Media type of a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    Video,
    Audio,
    Subtitle,
    Metadata,
    Other(&'static str),
}

impl MediaType {
    /// UTType-ish identifier.
    pub fn identifier(self) -> &'static str {
        match self {
            Self::Video => "vide",
            Self::Audio => "soun",
            Self::Subtitle => "sbtl",
            Self::Metadata => "meta",
            Self::Other(s) => s,
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "video" | "vide" => Self::Video,
            "audio" | "soun" | "sound" => Self::Audio,
            "subtitle" | "sbtl" | "text" => Self::Subtitle,
            "metadata" | "meta" => Self::Metadata,
            "hint" => Self::Other("hint"),
            "mimer" => Self::Other("mimer"),
            "clcp" => Self::Other("clcp"),
            _ => Self::Other("url "),
        }
    }
}

/// A media track within an asset.
#[derive(Debug, Clone)]
pub struct Track {
    pub index: usize,
    pub media_type: MediaType,
    /// Codec fourcc or format identifier.
    pub format: String,
    /// Natural size for video (w,h); sample rate for audio.
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Language tag (e.g. "eng").
    pub language: Option<String>,
    /// Whether the track is enabled.
    pub enabled: bool,
    /// Preferred transform (rotation etc).
    pub transform: Option<Transform>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };
    /// 90° clockwise rotation about origin.
    pub fn rotate90() -> Self {
        Self {
            a: 0.0,
            b: 1.0,
            c: -1.0,
            d: 0.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
}

/// A time range in media timeline (seconds, rational-ish as f64).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeRange {
    pub start: f64,
    pub duration: f64,
}

impl TimeRange {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
    pub fn contains(&self, t: f64) -> bool {
        t >= self.start && t < self.end()
    }
    /// Intersection of two ranges (None if disjoint).
    pub fn intersect(&self, other: &TimeRange) -> Option<TimeRange> {
        let start = self.start.max(other.start);
        let end = self.end().min(other.end());
        if end > start {
            Some(TimeRange {
                start,
                duration: end - start,
            })
        } else {
            None
        }
    }
}

/// An AVAsset: a media resource with tracks.
#[derive(Debug, Clone)]
pub struct Asset {
    pub url: String,
    pub duration: Option<TimeRange>,
    pub tracks: Vec<Track>,
    /// Whether playable (has at least one enabled A/V track).
    pub playable: bool,
    /// Metadata key-values.
    pub metadata: Vec<(String, String)>,
}

impl Asset {
    /// Tracks of a given media type.
    pub fn tracks_of(&self, mt: MediaType) -> Vec<&Track> {
        self.tracks.iter().filter(|t| t.media_type == mt).collect()
    }
    /// Preferred track per media type (first enabled).
    pub fn preferred(&self, mt: MediaType) -> Option<&Track> {
        self.tracks_of(mt)
            .into_iter()
            .find(|t| t.enabled)
            .or_else(|| self.tracks_of(mt).first().copied())
    }
    /// Whether the asset can be played/exported.
    pub fn is_playable(&self) -> bool {
        self.tracks
            .iter()
            .any(|t| t.enabled && matches!(t.media_type, MediaType::Video | MediaType::Audio))
    }
}

/// A capture device (camera/mic).
#[derive(Debug, Clone)]
pub struct CaptureDevice {
    pub name: String,
    pub media_type: MediaType,
    pub model_id: String,
    /// Supported formats: (width, height, fps) for video or
    /// (sample_rate, channels) for audio.
    pub formats: Vec<String>,
    pub connected: bool,
}

/// Registry of capture devices.
#[derive(Debug, Default)]
pub struct DeviceRegistry {
    pub devices: Vec<CaptureDevice>,
}

impl DeviceRegistry {
    pub fn video_devices(&self) -> Vec<&CaptureDevice> {
        self.devices
            .iter()
            .filter(|d| d.media_type == MediaType::Video && d.connected)
            .collect()
    }
    pub fn audio_devices(&self) -> Vec<&CaptureDevice> {
        self.devices
            .iter()
            .filter(|d| d.media_type == MediaType::Audio && d.connected)
            .collect()
    }
    /// Default device for a media type.
    pub fn default_for(&self, mt: MediaType) -> Option<&CaptureDevice> {
        self.devices
            .iter()
            .find(|d| d.media_type == mt && d.connected)
    }
}

/// Parse `afinfo`-style output (macOS) into partial asset info.
pub fn parse_afinfo(text: &str) -> Option<(Option<f64>, u32, u32, u32)> {
    // returns (duration_secs, sample_rate, channels, bits)
    let mut dur = None;
    let mut rate = None;
    let mut ch = None;
    let mut bits = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("estimated duration:") {
            // "estimated duration: 12.345 sec"
            dur = v.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(v) = l.strip_prefix("data format:") {
            // e.g. "2 ch,  44100 Hz, lpcm (0x0000000C) 16-bit little-endian signed integer"
            for tok in v.split(',') {
                let t = tok.trim();
                if let Some(r) = t.strip_suffix(" Hz") {
                    rate = r.trim().parse().ok();
                }
                if let Some(c) = t.strip_suffix(" ch") {
                    ch = c.trim().parse().ok();
                }
                if t.contains("16-bit") {
                    bits = Some(16);
                } else if t.contains("24-bit") {
                    bits = Some(24);
                }
            }
        }
    }
    Some((dur, rate?, ch?, bits?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset() -> Asset {
        Asset {
            url: "file:///v.mov".into(),
            duration: Some(TimeRange {
                start: 0.0,
                duration: 60.0,
            }),
            playable: true,
            metadata: vec![("title".into(), "Clip".into())],
            tracks: vec![
                Track {
                    index: 1,
                    media_type: MediaType::Video,
                    format: "avc1".into(),
                    width: Some(1920),
                    height: Some(1080),
                    sample_rate: None,
                    channels: None,
                    language: None,
                    enabled: true,
                    transform: Some(Transform::rotate90()),
                },
                Track {
                    index: 2,
                    media_type: MediaType::Audio,
                    format: "aac ".into(),
                    width: None,
                    height: None,
                    sample_rate: Some(48000),
                    channels: Some(2),
                    language: Some("eng".into()),
                    enabled: true,
                    transform: None,
                },
                Track {
                    index: 3,
                    media_type: MediaType::Subtitle,
                    format: "text".into(),
                    width: None,
                    height: None,
                    sample_rate: None,
                    channels: None,
                    language: Some("eng".into()),
                    enabled: false,
                    transform: None,
                },
            ],
        }
    }

    #[test]
    fn track_queries() {
        let a = asset();
        assert_eq!(a.tracks_of(MediaType::Video).len(), 1);
        assert_eq!(
            a.preferred(MediaType::Audio).unwrap().sample_rate,
            Some(48000)
        );
        // disabled subtitle falls back to first track of that type
        assert_eq!(a.preferred(MediaType::Subtitle).unwrap().index, 3);
        assert!(a.is_playable());
    }

    #[test]
    fn time_ranges() {
        let a = TimeRange {
            start: 10.0,
            duration: 5.0,
        };
        assert!(a.contains(12.0));
        assert!(!a.contains(16.0));
        let b = TimeRange {
            start: 12.0,
            duration: 10.0,
        };
        let i = a.intersect(&b).unwrap();
        assert_eq!((i.start, i.duration), (12.0, 3.0));
        assert!(a
            .intersect(&TimeRange {
                start: 20.0,
                duration: 1.0
            })
            .is_none());
    }

    #[test]
    fn device_registry() {
        let mut reg = DeviceRegistry::default();
        reg.devices.push(CaptureDevice {
            name: "FaceTime HD".into(),
            media_type: MediaType::Video,
            model_id: "cam1".into(),
            formats: vec!["1280x720@30".into()],
            connected: true,
        });
        reg.devices.push(CaptureDevice {
            name: "Mic".into(),
            media_type: MediaType::Audio,
            model_id: "mic1".into(),
            formats: vec!["48000/2".into()],
            connected: false,
        });
        assert_eq!(reg.video_devices().len(), 1);
        assert!(reg.audio_devices().is_empty());
        assert_eq!(
            reg.default_for(MediaType::Video).unwrap().name,
            "FaceTime HD"
        );
    }

    #[test]
    fn afinfo_parse() {
        let text = "File:           /tmp/a.wav\nestimated duration: 12.345 sec\ndata format:   2 ch,  44100 Hz, lpcm (0x0000000C) 16-bit little-endian signed integer\n";
        let (dur, rate, ch, bits) = parse_afinfo(text).unwrap();
        assert_eq!(dur, Some(12.345));
        assert_eq!((rate, ch, bits), (44100, 2, 16));
    }
}
