//! Pure-Rust audio graph parameters, DSP building blocks, waveform peaks,
//! ducking, loudness normalization targets, and mixdown bus (#60–#79).

use crate::error::DomainError;
use crate::time::Frame;
use serde::{Deserialize, Serialize};

/// Per-clip or per-track fade lengths in integer frames (#62).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFades {
    pub fade_in: Frame,
    pub fade_out: Frame,
}

/// Parametric EQ band (#64).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

/// Dynamics processor settings (#65–#68).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Compressor {
    pub enabled: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
}

impl Default for Compressor {
    fn default() -> Self {
        Compressor {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.0,
            attack_ms: 10.0,
            release_ms: 100.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limiter {
    pub enabled: bool,
    /// True-peak ceiling in dBTP (default -1.0 dBTP, #66/#75).
    pub ceiling_dbtp: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Limiter { enabled: false, ceiling_dbtp: -1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoiseGate {
    pub enabled: bool,
    pub threshold_db: f32,
}

impl Default for NoiseGate {
    fn default() -> Self {
        NoiseGate { enabled: false, threshold_db: -45.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeEsser {
    pub enabled: bool,
    pub freq_hz: f32,
    pub reduction_db: f32,
}

impl Default for DeEsser {
    fn default() -> Self {
        DeEsser { enabled: false, freq_hz: 6500.0, reduction_db: 6.0 }
    }
}

/// Mains hum notch removal (#71).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HumRemoval {
    Off,
    Hz50,
    Hz60,
}

/// Sidechain ducking against a voice track (#73).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DuckingConfig {
    pub enabled: bool,
    pub duck_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
}

impl Default for DuckingConfig {
    fn default() -> Self {
        DuckingConfig { enabled: false, duck_db: -12.0, attack_ms: 20.0, release_ms: 250.0 }
    }
}

/// Loudness normalization standard (#74).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum LoudnessTarget {
    /// Streaming standard (-14 LUFS).
    StreamingMinus14Lufs,
    /// Broadcast standard EBU R128 (-23 LUFS).
    EbuR128,
    Custom {
        lufs: f32,
    },
}

/// Full per-track/bus audio channel strip (#60–#79).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioChannelStrip {
    pub gain_db: f32,
    /// Pan in `[-1.0, 1.0]` (-1 = hard left, 1 = hard right, #63).
    pub pan: f32,
    pub fades: AudioFades,
    pub eq: Vec<EqBand>,
    pub compressor: Compressor,
    pub limiter: Limiter,
    pub gate: NoiseGate,
    pub de_esser: DeEsser,
    pub noise_reduction_enabled: bool,
    pub voice_isolation_enabled: bool,
    pub hum_removal: HumRemoval,
    pub room_tone_match: bool,
    pub ducking: DuckingConfig,
    pub loudness: Option<LoudnessTarget>,
    /// Monitoring latency compensation in samples (#77).
    pub latency_compensation_samples: u32,
    /// Optional stem group label for stems export (#79).
    pub stem_group: Option<String>,
}

impl Default for AudioChannelStrip {
    fn default() -> Self {
        AudioChannelStrip {
            gain_db: 0.0,
            pan: 0.0,
            fades: AudioFades::default(),
            eq: Vec::new(),
            compressor: Compressor::default(),
            limiter: Limiter::default(),
            gate: NoiseGate::default(),
            de_esser: DeEsser::default(),
            noise_reduction_enabled: false,
            voice_isolation_enabled: false,
            hum_removal: HumRemoval::Off,
            room_tone_match: false,
            ducking: DuckingConfig::default(),
            loudness: Some(LoudnessTarget::StreamingMinus14Lufs),
            latency_compensation_samples: 0,
            stem_group: None,
        }
    }
}

impl AudioChannelStrip {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.pan.is_finite() || !(-1.0..=1.0).contains(&self.pan) {
            return Err(DomainError::OutOfBounds { msg: "pan must be in -1.0..=1.0".into() });
        }
        if !self.gain_db.is_finite() || !(-96.0..=24.0).contains(&self.gain_db) {
            return Err(DomainError::OutOfBounds { msg: "gain_db must be in -96.0..=24.0".into() });
        }
        if self.fades.fade_in.as_i64() < 0 || self.fades.fade_out.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "fade lengths must be non-negative".into(),
            });
        }
        for band in &self.eq {
            if !band.freq_hz.is_finite()
                || band.freq_hz <= 0.0
                || !band.gain_db.is_finite()
                || !band.q.is_finite()
                || band.q <= 0.0
            {
                return Err(DomainError::OutOfBounds {
                    msg: "EQ band requires positive freq_hz/q and finite gain_db".into(),
                });
            }
        }
        if !self.compressor.threshold_db.is_finite()
            || !self.compressor.ratio.is_finite()
            || self.compressor.ratio < 1.0
            || !self.compressor.attack_ms.is_finite()
            || self.compressor.attack_ms < 0.0
            || !self.compressor.release_ms.is_finite()
            || self.compressor.release_ms < 0.0
        {
            return Err(DomainError::OutOfBounds { msg: "compressor parameters invalid".into() });
        }
        if !self.limiter.ceiling_dbtp.is_finite() || !self.gate.threshold_db.is_finite() {
            return Err(DomainError::OutOfBounds {
                msg: "limiter and gate thresholds must be finite".into(),
            });
        }
        if !self.de_esser.freq_hz.is_finite()
            || self.de_esser.freq_hz <= 0.0
            || !self.de_esser.reduction_db.is_finite()
            || self.de_esser.reduction_db < 0.0
        {
            return Err(DomainError::OutOfBounds { msg: "de_esser parameters invalid".into() });
        }
        if !self.ducking.duck_db.is_finite()
            || !self.ducking.attack_ms.is_finite()
            || self.ducking.attack_ms < 0.0
            || !self.ducking.release_ms.is_finite()
            || self.ducking.release_ms < 0.0
        {
            return Err(DomainError::OutOfBounds { msg: "ducking parameters invalid".into() });
        }
        if let Some(LoudnessTarget::Custom { lufs }) = self.loudness
            && (!lufs.is_finite() || !(-70.0..=0.0).contains(&lufs))
        {
            return Err(DomainError::OutOfBounds {
                msg: "custom loudness target must be finite in -70.0..=0.0 LUFS".into(),
            });
        }
        if let Some(stem) = &self.stem_group
            && stem.trim().is_empty()
        {
            return Err(DomainError::OutOfBounds { msg: "stem_group cannot be empty".into() });
        }
        Ok(())
    }
}

/// Computes downsampled absolute peak envelope for waveform rendering (#76).
pub fn waveform_peaks(samples: &[f32], bucket_size: usize) -> Result<Vec<f32>, DomainError> {
    if bucket_size == 0 {
        return Err(DomainError::OutOfBounds { msg: "bucket_size must be > 0".into() });
    }
    Ok(samples
        .chunks(bucket_size)
        .map(|chunk| chunk.iter().fold(0.0f32, |acc, &s| acc.max(s.abs())))
        .collect())
}

/// Simple true-peak ceiling limiter in linear domain (#66, #75).
pub fn apply_peak_limiter(samples: &mut [f32], ceiling_dbtp: f32) {
    let ceiling = 10.0f32.powf(ceiling_dbtp / 20.0);
    for s in samples {
        *s = s.clamp(-ceiling, ceiling);
    }
}

/// Computes sidechain gain multiplier (linear) for music ducking when voice RMS
/// exceeds `voice_threshold` (#73).
pub fn ducking_gain(voice_rms: f32, voice_threshold: f32, duck_db: f32) -> f32 {
    if voice_rms >= voice_threshold { 10.0f32.powf(duck_db / 20.0) } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_validation_and_dsp_helpers() {
        let mut strip = AudioChannelStrip::default();
        assert_eq!(strip.validate(), Ok(()));
        strip.pan = 1.5;
        assert!(strip.validate().is_err());

        let peaks = waveform_peaks(&[0.1, -0.8, 0.2, 0.4], 2).unwrap();
        assert_eq!(peaks, vec![0.8, 0.4]);

        let mut buf = [0.5, -1.2, 1.5];
        apply_peak_limiter(&mut buf, -1.0);
        let ceil = 10.0f32.powf(-1.0 / 20.0);
        assert!(buf.iter().all(|s| s.abs() <= ceil + 1e-6));

        assert!((ducking_gain(0.01, 0.1, -12.0) - 1.0).abs() < 1e-6);
        assert!(ducking_gain(0.5, 0.1, -12.0) < 0.3);

        let mut bad_eq = AudioChannelStrip::default();
        bad_eq.eq.push(EqBand { freq_hz: -10.0, gain_db: 3.0, q: 1.0 });
        assert!(bad_eq.validate().is_err());

        let mut bad_comp = AudioChannelStrip::default();
        bad_comp.compressor.ratio = 0.5;
        assert!(bad_comp.validate().is_err());

        let bad_lufs = AudioChannelStrip {
            loudness: Some(LoudnessTarget::Custom { lufs: f32::NAN }),
            ..Default::default()
        };
        assert!(bad_lufs.validate().is_err());
    }
}
