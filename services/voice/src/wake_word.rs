use crate::audio::{AudioData, CancellationToken};
use crate::error::VoiceResult;
#[cfg(feature = "rustpotter-provider")]
use crate::error::VoiceError;
use crate::vad::rms_dbfs;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WakeWordDetection {
    pub name: String,
    pub score: f32,
}

pub trait WakeWordDetector: Send {
    fn name(&self) -> &str;
    fn process(
        &mut self,
        audio: &AudioData,
        cancel: &CancellationToken,
    ) -> VoiceResult<Vec<WakeWordDetection>>;
    fn reset(&mut self);
}

#[derive(Debug, Default)]
pub struct DisabledWakeWord;

impl WakeWordDetector for DisabledWakeWord {
    fn name(&self) -> &str {
        "disabled"
    }

    fn process(
        &mut self,
        _audio: &AudioData,
        _cancel: &CancellationToken,
    ) -> VoiceResult<Vec<WakeWordDetection>> {
        Ok(Vec::new())
    }

    fn reset(&mut self) {}
}

#[derive(Clone, Debug)]
pub struct MockWakeWordDetector {
    pub threshold_dbfs: f32,
    triggered: bool,
}

impl MockWakeWordDetector {
    pub fn new(threshold_dbfs: f32) -> Self {
        Self {
            threshold_dbfs,
            triggered: false,
        }
    }
}

impl WakeWordDetector for MockWakeWordDetector {
    fn name(&self) -> &str {
        "mock-energy-wake-word"
    }

    fn process(
        &mut self,
        audio: &AudioData,
        cancel: &CancellationToken,
    ) -> VoiceResult<Vec<WakeWordDetection>> {
        cancel.check()?;
        if !self.triggered && rms_dbfs(&audio.samples) >= self.threshold_dbfs {
            self.triggered = true;
            return Ok(vec![WakeWordDetection {
                name: "mock".to_string(),
                score: 1.0,
            }]);
        }
        if rms_dbfs(&audio.samples) < self.threshold_dbfs {
            self.triggered = false;
        }
        Ok(Vec::new())
    }

    fn reset(&mut self) {
        self.triggered = false;
    }
}

#[cfg(feature = "rustpotter-provider")]
pub struct RustpotterWakeWord {
    detector: rustpotter::Rustpotter,
    pending: Vec<f32>,
    frame_samples: usize,
    provider_name: String,
}

#[cfg(feature = "rustpotter-provider")]
impl RustpotterWakeWord {
    pub fn load(
        model_path: impl AsRef<std::path::Path>,
        name: impl Into<String>,
        threshold: f32,
        average_threshold: f32,
        min_scores: usize,
    ) -> VoiceResult<Self> {
        if !(0.0..=1.0).contains(&threshold) || !(0.0..=1.0).contains(&average_threshold) {
            return Err(VoiceError::InvalidConfig(
                "Rustpotter thresholds must be between zero and one".to_string(),
            ));
        }
        let name = name.into();
        let mut config = rustpotter::RustpotterConfig::default();
        config.detector.threshold = threshold;
        config.detector.avg_threshold = average_threshold;
        config.detector.min_scores = min_scores;
        let mut detector = rustpotter::Rustpotter::new(&config)
            .map_err(VoiceError::WakeWord)?;
        detector
            .add_wakeword_from_file(&name, &model_path.as_ref().to_string_lossy())
            .map_err(VoiceError::WakeWord)?;
        let frame_samples = detector.get_samples_per_frame();
        Ok(Self {
            detector,
            pending: Vec::with_capacity(frame_samples),
            frame_samples,
            provider_name: format!("rustpotter/3.0.2:{name}"),
        })
    }
}

#[cfg(feature = "rustpotter-provider")]
impl WakeWordDetector for RustpotterWakeWord {
    fn name(&self) -> &str {
        &self.provider_name
    }

    fn process(
        &mut self,
        audio: &AudioData,
        cancel: &CancellationToken,
    ) -> VoiceResult<Vec<WakeWordDetection>> {
        if audio.sample_rate != 16_000 || audio.channels != 1 {
            return Err(VoiceError::WakeWord(
                "Rustpotter adapter requires 16000 Hz mono float audio".to_string(),
            ));
        }
        self.pending.extend_from_slice(&audio.samples);
        let mut detections = Vec::new();
        while self.pending.len() >= self.frame_samples {
            cancel.check()?;
            let remainder = self.pending.split_off(self.frame_samples);
            let frame = std::mem::replace(&mut self.pending, remainder);
            if let Some(detection) = self.detector.process_samples(frame) {
                detections.push(WakeWordDetection {
                    name: detection.name,
                    score: detection.score,
                });
            }
        }
        Ok(detections)
    }

    fn reset(&mut self) {
        self.pending.clear();
        self.detector.reset();
    }
}
