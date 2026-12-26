//! Pure-Rust audio graph parameters, DSP building blocks, waveform peaks,
//! ducking, loudness normalization targets, and mixdown bus (#60–#79).

use crate::error::DomainError;
use crate::time::Frame;
use serde::{Deserialize, Serialize};

/// Per-clip or per-track fade lengths in integer frames (#62).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioFades {
    pub fade_in: Frame,
    pub fade_out: Frame,
    pub fade_curve: i32, // 0=linear, 1=equal-power, 2=smooth
}

/// Parametric EQ band (#64).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqBand {
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl Default for EqBand {
    fn default() -> Self {
        EqBand { freq_hz: 1000.0, gain_db: 0.0, q: 1.0 }
    }
}

/// Dynamics processor settings (#65–#68).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
#[serde(default)]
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
#[serde(default)]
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
#[serde(default)]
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
#[serde(default)]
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
#[serde(default)]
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

/// Fun voice treatments applied to a whole buffer in place.
///
/// Original preset set; every effect is deterministic and keeps the buffer
/// length, so it can run on any decoded clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceEffect {
    /// Ring modulation - metallic robot voice.
    Robot,
    /// Slap-back echo with feedback.
    Echo,
    /// Narrow telephone band.
    Telephone,
    /// 5-bit bit-crush grit.
    Crusher,
    /// Amplitude tremolo.
    Tremolo,
    /// Short modulated delay - doubled, wider voice.
    Chorus,
    /// Multi-tap cathedral echo.
    Cathedral,
    /// Muffled, wobbling underwater voice.
    Underwater,
    /// Envelope-following compressor.
    Compressor,
    /// Soft-clip drive.
    Distortion,
    /// Modulated short delay with feedback.
    Flanger,
    /// LFO-swept band-pass.
    Wah,
    /// Tape: saturation, wow and hiss.
    Tape,
    /// Pitch wobble via a modulated delay.
    Vibrato,
}

impl VoiceEffect {
    /// Preset catalog, in menu order.
    pub const ALL: [VoiceEffect; 3] =
        [VoiceEffect::Robot, VoiceEffect::Echo, VoiceEffect::Telephone];

    pub fn name(self) -> &'static str {
        match self {
            VoiceEffect::Robot => "Robot",
            VoiceEffect::Echo => "Echo",
            VoiceEffect::Telephone => "Telephone",
            VoiceEffect::Crusher => "Crusher",
            VoiceEffect::Tremolo => "Tremolo",
            VoiceEffect::Chorus => "Chorus",
            VoiceEffect::Cathedral => "Cathedral",
            VoiceEffect::Underwater => "Underwater",
            VoiceEffect::Compressor => "Compressor",
            VoiceEffect::Distortion => "Distortion",
            VoiceEffect::Flanger => "Flanger",
            VoiceEffect::Wah => "Wah",
            VoiceEffect::Tape => "Tape",
            VoiceEffect::Vibrato => "Vibrato",
        }
    }

    /// Applies the effect in place. Samples must be finite and
    /// `sample_rate_hz` must be positive.
    pub fn apply(self, samples: &mut [f32], sample_rate_hz: u32) -> Result<(), DomainError> {
        if sample_rate_hz == 0 {
            return Err(DomainError::OutOfBounds { msg: "sample_rate_hz must be > 0".into() });
        }
        if samples.iter().any(|s| !s.is_finite()) {
            return Err(DomainError::OutOfBounds { msg: "samples must be finite".into() });
        }
        let rate = sample_rate_hz as f32;
        let dt = 1.0 / rate;
        match self {
            VoiceEffect::Robot => {
                // 50 Hz ring modulation, half dry so words stay intelligible.
                let carrier = 50.0;
                for (i, s) in samples.iter_mut().enumerate() {
                    let t = i as f32 / rate;
                    let m = (std::f32::consts::TAU * carrier * t).sin();
                    *s = (*s * 0.5 + *s * m * 0.7).clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Echo => {
                let delay = (rate * 0.25) as usize;
                if delay == 0 || delay >= samples.len() {
                    return Ok(());
                }
                let feedback = 0.35;
                for i in delay..samples.len() {
                    let echo = samples[i - delay] * feedback;
                    samples[i] = (samples[i] + echo).clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Crusher => {
                // 5-bit quantization: crunchy, retro.
                let levels = 32.0f32;
                for s in samples.iter_mut() {
                    *s = (*s * levels).round() / levels;
                }
            }
            VoiceEffect::Tremolo => {
                for (i, s) in samples.iter_mut().enumerate() {
                    let m = 0.5 + 0.5 * (std::f32::consts::TAU * 5.0 * i as f32 / rate).sin();
                    *s *= 1.0 - 0.6 * m;
                }
            }
            VoiceEffect::Chorus => {
                let base = (rate * 0.020) as usize;
                let depth = (rate * 0.003) as usize;
                if base == 0 || base + depth >= samples.len() {
                    return Ok(());
                }
                let dry = samples.to_vec();
                let lfo_hz = 0.5f32;
                for i in base + depth..samples.len() {
                    let t = i as f32 / rate;
                    let wobble = (std::f32::consts::TAU * lfo_hz * t).sin();
                    let delay = base + ((wobble * 0.5 + 0.5) * depth as f32) as usize;
                    let wet = dry[i - delay];
                    samples[i] = (dry[i] * 0.7 + wet * 0.5).clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Cathedral => {
                let taps: [(f32, f32); 3] = [(0.060, 0.4), (0.095, 0.25), (0.130, 0.15)];
                let dry = samples.to_vec();
                for (delay_s, gain) in taps {
                    let delay = (rate * delay_s) as usize;
                    if delay == 0 || delay >= dry.len() {
                        continue;
                    }
                    for i in delay..samples.len() {
                        samples[i] = (samples[i] + dry[i - delay] * gain).clamp(-1.0, 1.0);
                    }
                }
            }
            VoiceEffect::Compressor => {
                // Peak-following gain reduction: 4:1 above -18 dBFS.
                let threshold = 0.125f32;
                let attack = (-1.0 / (rate * 0.005)).exp();
                let release = (-1.0 / (rate * 0.100)).exp();
                let mut env = 0.0f32;
                for s in samples.iter_mut() {
                    let level = s.abs();
                    let coef = if level > env { attack } else { release };
                    env = coef * env + (1.0 - coef) * level;
                    if env > threshold {
                        let target = threshold + (env - threshold) * 0.25;
                        let gain = target / env;
                        *s = (*s * gain).clamp(-1.0, 1.0);
                    }
                }
            }
            VoiceEffect::Distortion => {
                // tanh soft clip with makeup gain.
                for s in samples.iter_mut() {
                    *s = (3.0 * *s).tanh() / 3.0f32.tanh();
                }
            }
            VoiceEffect::Flanger => {
                let base = (rate * 0.003) as usize;
                let depth = (rate * 0.002) as usize;
                if base == 0 || base + depth >= samples.len() {
                    return Ok(());
                }
                let mut buffer: Vec<f32> = samples.to_vec();
                for i in base + depth..samples.len() {
                    let t = i as f32 / rate;
                    let wobble = (std::f32::consts::TAU * 0.3 * t).sin();
                    let delay = base + ((wobble * 0.5 + 0.5) * depth as f32) as usize;
                    let wet = buffer[i - delay];
                    let out = (samples[i] + wet * 0.5).clamp(-1.0, 1.0);
                    buffer[i] = out;
                    samples[i] = out;
                }
            }
            VoiceEffect::Wah => {
                // Band-pass whose center sweeps with a 1.5 Hz LFO.
                let mut lp = 0.0f32;
                let mut hp = 0.0f32;
                let mut prev = 0.0f32;
                for (i, s) in samples.iter_mut().enumerate() {
                    let t = i as f32 / rate;
                    let cutoff =
                        500.0 + 1500.0 * (0.5 + 0.5 * (std::f32::consts::TAU * 1.5 * t).sin());
                    let rc = 1.0 / (std::f32::consts::TAU * cutoff);
                    let a = dt / (rc + dt);
                    lp += a * (*s - lp);
                    hp = a * (hp + lp - prev);
                    prev = lp;
                    *s = (hp * 2.0).clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Tape => {
                // Saturation + slow wow (fractional delay) + gentle hiss.
                let depth = (rate * 0.0015) as usize;
                if depth < 1 {
                    return Ok(());
                }
                let mut buffer: Vec<f32> = samples.to_vec();
                for i in depth..samples.len() {
                    let t = i as f32 / rate;
                    let wow = (std::f32::consts::TAU * 0.5 * t).sin();
                    let pos = i as f32 - (depth as f32 * (0.5 + 0.5 * wow));
                    let i0 = pos as usize;
                    let frac = pos - i0 as f32;
                    let delayed =
                        buffer[i0] * (1.0 - frac) + buffer[(i0 + 1).min(buffer.len() - 1)] * frac;
                    let hiss = ((i.wrapping_mul(2654435761) % 1000) as f32 / 1000.0 - 0.5) * 0.004;
                    let out = ((samples[i] * 0.7 + delayed * 0.3) * 1.4).tanh() * 0.8 + hiss;
                    buffer[i] = out;
                    samples[i] = out.clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Vibrato => {
                let depth = (rate * 0.004) as usize;
                if depth < 1 {
                    return Ok(());
                }
                let dry = samples.to_vec();
                for (offset, s) in samples[depth..].iter_mut().enumerate() {
                    let i = offset + depth;
                    let t = i as f32 / rate;
                    let pos = i as f32
                        - depth as f32 * (0.5 + 0.5 * (std::f32::consts::TAU * 5.0 * t).sin());
                    let i0 = pos as usize;
                    let frac = pos - i0 as f32;
                    let a = dry[i0];
                    let b = dry[(i0 + 1).min(dry.len() - 1)];
                    *s = (a + (b - a) * frac).clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Underwater => {
                // Heavy low-pass plus a slow amplitude wobble.
                let rc = 1.0 / (std::f32::consts::TAU * 600.0);
                let a = dt / (rc + dt);
                let mut lp = 0.0f32;
                for (i, s) in samples.iter_mut().enumerate() {
                    lp += a * (*s - lp);
                    let t = i as f32 / rate;
                    let wobble = 0.85 + 0.15 * (std::f32::consts::TAU * 3.0 * t).sin();
                    *s = (lp * 1.4 * wobble).clamp(-1.0, 1.0);
                }
            }
            VoiceEffect::Telephone => {
                // One-pole high-pass (~300 Hz) then low-pass (~3.4 kHz).
                let rc_hp = 1.0 / (std::f32::consts::TAU * 300.0);
                let a_hp = rc_hp / (rc_hp + dt);
                let rc_lp = 1.0 / (std::f32::consts::TAU * 3400.0);
                let a_lp = dt / (rc_lp + dt);
                let (mut prev_in, mut hp, mut lp) = (0.0f32, 0.0f32, 0.0f32);
                for s in samples.iter_mut() {
                    let x = *s;
                    hp = a_hp * (hp + x - prev_in);
                    prev_in = x;
                    lp += a_lp * (hp - lp);
                    *s = (lp * 1.6).clamp(-1.0, 1.0);
                }
            }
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

    #[test]
    fn voice_effects_keep_length_bound_output_and_reject_bad_input() {
        let rate = 16_000u32;
        let tone: Vec<f32> = (0..rate as usize / 2)
            .map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / rate as f32).sin() * 0.5)
            .collect();
        for effect in VoiceEffect::ALL {
            let mut out = tone.clone();
            effect.apply(&mut out, rate).unwrap();
            assert_eq!(out.len(), tone.len(), "{effect:?} must keep the length");
            assert!(
                out.iter().all(|s| s.is_finite() && s.abs() <= 1.0),
                "{effect:?} must stay bounded"
            );
            // Deterministic.
            let mut again = tone.clone();
            effect.apply(&mut again, rate).unwrap();
            assert_eq!(out, again);
        }
        // Telephone kills DC and the echo decays after the source stops.
        let mut dc = vec![0.5f32; rate as usize];
        VoiceEffect::Telephone.apply(&mut dc, rate).unwrap();
        assert!(dc[dc.len() - 1].abs() < 0.05, "telephone must high-pass DC");
        let mut click = vec![0.0f32; rate as usize];
        click[0] = 0.8;
        VoiceEffect::Echo.apply(&mut click, rate).unwrap();
        let first = click[(rate as f32 * 0.25) as usize];
        let second = click[(rate as f32 * 0.5) as usize];
        assert!(
            first > 0.0 && second > 0.0 && second < first,
            "echo must decay: {first} vs {second}"
        );

        // Invalid input is rejected.
        assert!(VoiceEffect::Robot.apply(&mut [0.0], 0).is_err());
        assert!(VoiceEffect::Robot.apply(&mut [f32::NAN], rate).is_err());
        // Catalog names are unique.
        let names: std::collections::BTreeSet<_> =
            VoiceEffect::ALL.iter().map(|e| e.name()).collect();
        assert_eq!(names.len(), VoiceEffect::ALL.len());
    }

    #[test]
    fn voice_effects_are_pairwise_distinct() {
        let rate = 16_000u32;
        // A short chirp exercises delays, filters and modulation differently.
        let input: Vec<f32> = (0..6000)
            .map(|i| {
                let t = i as f32 / rate as f32;
                (std::f32::consts::TAU * (300.0 + 800.0 * t) * t).sin() * 0.4
            })
            .collect();
        let mut outputs = Vec::new();
        for effect in VoiceEffect::ALL {
            let mut out = input.clone();
            effect.apply(&mut out, rate).unwrap();
            assert_ne!(out, input, "{effect:?} must change the signal");
            outputs.push((effect, out));
        }
        for (i, (a, oa)) in outputs.iter().enumerate() {
            for (b, ob) in &outputs[i + 1..] {
                assert_ne!(oa, ob, "{a:?} and {b:?} produce identical output - duplicate effect");
            }
        }
    }
}
