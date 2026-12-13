//! Audio decoding and mixing.
//!
//! SMPEG/libvorbisfile/libmad are replaced by `symphonia` (MP3/OGG/WAV) and
//! playback uses `cpal`.  The mixer mirrors the original 50+ channel layout:
//! channels 0..49 are sound effects, 50 is the wave channel, 51 click voice,
//! 52 BGM, 53/54 loop BGM.

use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const MIX_CHANNELS: usize = 64;
pub const MIX_WAVE_CHANNEL: usize = 50;
pub const MIX_CLICKVOICE_CHANNEL: usize = 51;
pub const MIX_BGM_CHANNEL: usize = 52;
pub const MIX_LOOPBGM_CHANNEL0: usize = 53;
pub const MIX_LOOPBGM_CHANNEL1: usize = 54;

const OUT_RATE: u32 = 44_100;

#[derive(Clone, Debug, Default)]
pub struct SoundData {
    /// Interleaved stereo samples at 44.1 kHz, in -1.0..1.0.
    pub samples: Arc<Vec<f32>>,
}

struct Playing {
    data: Arc<Vec<f32>>,
    /// Position in source frames (44.1 kHz), fractional for resampling.
    pos: f64,
    looping: bool,
    volume: f32,
    fade: Option<Fade>,
    base_volume: f32,
}

struct Fade {
    target: f32,
    remaining: u64,
    total: u64,
}

struct Mixer {
    channels: Vec<Option<Playing>>,
    master: f32,
    mute: bool,
    out_rate: u32,
}

impl Mixer {
    fn new() -> Mixer {
        let mut channels = Vec::with_capacity(MIX_CHANNELS);
        for _ in 0..MIX_CHANNELS {
            channels.push(None);
        }
        Mixer {
            channels,
            master: 1.0,
            mute: false,
            out_rate: OUT_RATE,
        }
    }

    fn mix(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        if self.mute {
            return;
        }
        let frames = out.len() / 2;
        let step = OUT_RATE as f64 / self.out_rate.max(1) as f64;
        for ch in &mut self.channels {
            let p = match ch {
                Some(p) => p,
                None => continue,
            };
            let sample_frames = p.data.len() / 2;
            if sample_frames == 0 {
                continue;
            }
            let mut pos = p.pos;
            let mut volume = p.volume;
            let mut fading = p.fade.as_ref().map(|f| (f.target, f.remaining, f.total));
            for f in 0..frames {
                if pos >= sample_frames as f64 {
                    if p.looping {
                        pos = 0.0;
                    } else {
                        break;
                    }
                }
                if let Some((target, remaining, total)) = fading.as_mut() {
                    let target = *target;
                    if *remaining > 0 {
                        let done = total.saturating_sub(*remaining) as f32 / *total as f32;
                        volume = p.base_volume + (target - p.base_volume) * done;
                        *remaining -= 1;
                    } else {
                        volume = target;
                    }
                }
                let i0 = pos.floor() as usize;
                let i1 = (i0 + 1).min(sample_frames - 1);
                let t = (pos - i0 as f64) as f32;
                let l = p.data[i0 * 2] + (p.data[i1 * 2] - p.data[i0 * 2]) * t;
                let r = p.data[i0 * 2 + 1] + (p.data[i1 * 2 + 1] - p.data[i0 * 2 + 1]) * t;
                out[f * 2] += l * volume;
                out[f * 2 + 1] += r * volume;
                pos += step;
            }
            p.pos = pos;
            if let Some(f) = p.fade.as_mut() {
                if f.remaining == 0 {
                    p.base_volume = f.target;
                    p.volume = f.target;
                }
            }
            if !p.looping && p.pos >= sample_frames as f64 {
                *ch = None;
            }
        }
        for s in out.iter_mut() {
            *s = (*s * self.master).clamp(-1.0, 1.0);
        }
    }
}

pub struct AudioSystem {
    mixer: Arc<Mutex<Mixer>>,
    /// Kept alive for the lifetime of the engine; the callback feeds the mixer.
    _stream: Option<cpal::Stream>,
    pub available: bool,
}

impl AudioSystem {
    /// Creates the audio output.  A missing device is not fatal: the engine
    /// keeps running silently (useful on headless CI machines).
    pub fn new() -> AudioSystem {
        let mixer = Arc::new(Mutex::new(Mixer::new()));
        match Self::build_stream(mixer.clone()) {
            Ok(stream) => AudioSystem {
                mixer,
                _stream: Some(stream),
                available: true,
            },
            Err(err) => {
                eprintln!("audio output unavailable: {err}");
                AudioSystem {
                    mixer,
                    _stream: None,
                    available: false,
                }
            }
        }
    }

    fn build_stream(mixer: Arc<Mutex<Mixer>>) -> Result<cpal::Stream, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no default output device".to_string())?;
        let config = device
            .default_output_config()
            .map_err(|e| format!("no default output configuration: {e}"))?;
        let sample_format = config.sample_format();
        let config: cpal::StreamConfig = config.into();
        if let Ok(mut m) = mixer.lock() {
            m.out_rate = config.sample_rate.0;
        }
        let err_fn = |e| eprintln!("audio stream error: {e}");
        let stream = match sample_format {
            cpal::SampleFormat::F32 => device
                .build_output_stream(
                    &config,
                    move |data: &mut [f32], _| {
                        if let Ok(mut m) = mixer.lock() {
                            m.mix(data);
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())?,
            cpal::SampleFormat::I16 => {
                let mixer = mixer.clone();
                device
                    .build_output_stream(
                        &config,
                        move |data: &mut [i16], _| {
                            let mut tmp = vec![0.0f32; data.len()];
                            if let Ok(mut m) = mixer.lock() {
                                m.mix(&mut tmp);
                            }
                            for (d, s) in data.iter_mut().zip(tmp.iter()) {
                                *d = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                            }
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| e.to_string())?
            }
            cpal::SampleFormat::U16 => {
                let mixer = mixer.clone();
                device
                    .build_output_stream(
                        &config,
                        move |data: &mut [u16], _| {
                            let mut tmp = vec![0.0f32; data.len()];
                            if let Ok(mut m) = mixer.lock() {
                                m.mix(&mut tmp);
                            }
                            for (d, s) in data.iter_mut().zip(tmp.iter()) {
                                *d = ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16;
                            }
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| e.to_string())?
            }
            _ => return Err(format!("unsupported sample format {sample_format:?}")),
        };
        stream.play().map_err(|e| e.to_string())?;
        Ok(stream)
    }

    pub fn play_data(&self, channel: usize, data: SoundData, looping: bool, volume: f32) {
        if channel >= MIX_CHANNELS || data.samples.is_empty() {
            return;
        }
        if let Ok(mut m) = self.mixer.lock() {
            let v = volume.clamp(0.0, 1.0);
            m.channels[channel] = Some(Playing {
                data: data.samples,
                pos: 0.0,
                looping,
                volume: v,
                fade: None,
                base_volume: v,
            });
        }
    }

    pub fn stop(&self, channel: usize) {
        if let Ok(mut m) = self.mixer.lock() {
            if channel < MIX_CHANNELS {
                m.channels[channel] = None;
            }
        }
    }

    pub fn stop_all(&self) {
        if let Ok(mut m) = self.mixer.lock() {
            for c in &mut m.channels {
                *c = None;
            }
        }
    }

    pub fn is_playing(&self, channel: usize) -> bool {
        self.mixer
            .lock()
            .map(|m| channel < MIX_CHANNELS && m.channels[channel].is_some())
            .unwrap_or(false)
    }

    pub fn set_volume(&self, channel: usize, volume: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            if channel < MIX_CHANNELS {
                if let Some(p) = &mut m.channels[channel] {
                    p.volume = volume.clamp(0.0, 1.0);
                    p.base_volume = p.volume;
                    p.fade = None;
                }
            }
        }
    }

    pub fn fade(&self, channel: usize, target: f32, ms: u32) {
        if let Ok(mut m) = self.mixer.lock() {
            if channel < MIX_CHANNELS {
                if let Some(p) = &mut m.channels[channel] {
                    let frames = (ms as u64 * OUT_RATE as u64) / 1000;
                    p.fade = Some(Fade {
                        target: target.clamp(0.0, 1.0),
                        remaining: frames,
                        total: frames.max(1),
                    });
                }
            }
        }
    }

    pub fn set_master_volume(&self, volume: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.master = volume.clamp(0.0, 1.0);
        }
    }

    pub fn set_mute(&self, mute: bool) {
        if let Ok(mut m) = self.mixer.lock() {
            m.mute = mute;
        }
    }

    /// Decodes an audio file from disk.
    pub fn decode_file(path: &Path) -> Option<SoundData> {
        let data = std::fs::read(path).ok()?;
        Self::decode_bytes(&data)
    }

    /// Decodes MP3/OGG/WAV bytes into interleaved stereo samples.
    pub fn decode_bytes(data: &[u8]) -> Option<SoundData> {
        let cursor = Cursor::new(data.to_vec());
        let mss = MediaSourceStream::new(Box::new(cursor), Default::default());
        let hint = Hint::new();
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .ok()?;
        let mut format = probed.format;
        let track = format.default_track()?.clone();
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &Default::default())
            .ok()?;
        let mut interleaved: Vec<f32> = Vec::new();
        let mut src_rate = track.codec_params.sample_rate.unwrap_or(OUT_RATE);
        let mut src_channels = 1usize;
        let mut packet_count = 0usize;
        loop {
            let packet = match format.next_packet() {
                Ok(p) => p,
                Err(_) => break,
            };
            if packet.track_id() != track.id {
                continue;
            }
            let decoded = match decoder.decode(&packet) {
                Ok(d) => d,
                Err(_) => continue,
            };
            packet_count += 1;
            let spec = *decoded.spec();
            src_rate = spec.rate;
            src_channels = spec.channels.count();
            let mut sbuf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            sbuf.copy_interleaved_ref(decoded);
            interleaved.extend_from_slice(sbuf.samples());
        }
        if packet_count == 0 || interleaved.is_empty() {
            return None;
        }
        let stereo = to_stereo(&interleaved, src_channels);
        let resampled = resample(&stereo, src_rate, OUT_RATE);
        Some(SoundData {
            samples: Arc::new(resampled),
        })
    }
}

fn to_stereo(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels == 0 {
        return Vec::new();
    }
    if channels == 2 {
        return samples.to_vec();
    }
    let frames = samples.len() / channels;
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        if channels == 1 {
            let s = samples[i];
            out.push(s);
            out.push(s);
        } else {
            out.push(samples[i * channels]);
            out.push(samples[i * channels + 1]);
        }
    }
    out
}

fn resample(stereo: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == 0 || src_rate == dst_rate || stereo.is_empty() {
        return stereo.to_vec();
    }
    let src_frames = stereo.len() / 2;
    let dst_frames = (src_frames as u64 * dst_rate as u64 / src_rate as u64) as usize;
    let mut out = Vec::with_capacity(dst_frames * 2);
    let step = src_rate as f64 / dst_rate as f64;
    for i in 0..dst_frames {
        let pos = i as f64 * step;
        let i0 = pos.floor() as usize;
        let i1 = (i0 + 1).min(src_frames - 1);
        let t = (pos - i0 as f64) as f32;
        for c in 0..2 {
            let a = stereo[i0 * 2 + c];
            let b = stereo[i1 * 2 + c];
            out.push(a + (b - a) * t);
        }
    }
    out
}
