//! Reading an audio file (wav, mp3, m4a/aac, ogg, flac) into 16 kHz mono,
//! in pure Rust with Symphonia (MPL-2.0, used unmodified).
//!
//! The file arrives as bytes and is decoded in memory: nothing is written
//! to disk on the way, so the recording leaves no copy behind.

use crate::audio::{Pcm, downmix, resample};
use crate::{Result, VoiceError};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use zeroize::Zeroize;

/// The longest recording accepted. An hour of 48 kHz audio already takes
/// about 700 MB while it is being converted.
pub const MAX_SECONDS: u64 = 60 * 60;

/// Decodes a whole file. `extension` ("mp3", "m4a"...) helps pick the
/// format but is not required.
pub fn decode(bytes: Vec<u8>, extension: Option<&str>) -> Result<Pcm> {
    let bad = |e: Error| VoiceError::Audio(e.to_string());
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| VoiceError::Audio("formato de áudio não reconhecido".into()))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| VoiceError::Audio("o arquivo não tem uma faixa de áudio".into()))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(bad)?;

    let mut mono: Vec<f32> = Vec::new();
    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => {
                mono.zeroize();
                return Err(bad(e));
            }
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A damaged frame is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => {
                mono.zeroize();
                return Err(bad(e));
            }
        };
        let spec = *decoded.spec();
        rate = spec.rate;
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        let channels = u16::try_from(spec.channels.count()).unwrap_or(1);
        mono.extend(downmix(buf.samples(), channels));
        buf.samples_mut().zeroize();
        if rate > 0 && mono.len() as u64 > MAX_SECONDS * u64::from(rate) {
            mono.zeroize();
            return Err(VoiceError::Audio(format!(
                "o áudio passa de {} minutos",
                MAX_SECONDS / 60
            )));
        }
    }
    if rate == 0 || mono.is_empty() {
        return Err(VoiceError::Audio("o arquivo não tem som".into()));
    }
    let out = resample(&mono, rate);
    mono.zeroize();
    Ok(Pcm::new(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit PCM WAV file in memory.
    pub(crate) fn wav(samples: &[f32], channels: u16, rate: u32) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut v = Vec::new();
        v.extend(b"RIFF");
        v.extend((36 + data_len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(channels.to_le_bytes());
        v.extend(rate.to_le_bytes());
        v.extend((rate * u32::from(channels) * 2).to_le_bytes());
        v.extend((channels * 2).to_le_bytes());
        v.extend(16u16.to_le_bytes());
        v.extend(b"data");
        v.extend(data_len.to_le_bytes());
        for s in samples {
            v.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        v
    }

    #[test]
    fn a_stereo_48_khz_wav_becomes_16_khz_mono() {
        let frames = 48_000;
        let stereo: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.4 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        let pcm = decode(wav(&stereo, 2, 48_000), Some("wav")).unwrap();
        assert_eq!(pcm.len(), 16_000);
        let level = crate::audio::rms(&pcm[100..pcm.len() - 100]);
        assert!((level - 0.4 / 2f32.sqrt()).abs() < 0.02, "level {level}");
    }

    #[test]
    fn garbage_is_refused_with_a_readable_reason() {
        let err = decode(b"isto nao e audio".to_vec(), None).unwrap_err();
        assert!(err.to_string().contains("não reconhecido"), "{err}");
    }
}
