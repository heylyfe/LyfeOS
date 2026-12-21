use crate::clipboard::{write_text_with_retry, ClipboardBackend, ClipboardError, RetryPolicy};
use crate::image::{Frame, ImageError};
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::time::Duration;

pub const MAX_OCR_TEXT_BYTES: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OcrError {
    Backend(String),
    NoText,
    InvalidText(String),
    TextTooLarge,
    Clipboard(ClipboardError),
    Image(ImageError),
}

impl fmt::Display for OcrError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backend(message) => write!(formatter, "local OCR failed: {message}"),
            Self::NoText => {
                formatter.write_str("no text was recognized; the clipboard was not changed")
            }
            Self::InvalidText(message) => write!(formatter, "OCR returned invalid text: {message}"),
            Self::TextTooLarge => write!(
                formatter,
                "OCR text exceeds the {MAX_OCR_TEXT_BYTES}-byte clipboard limit"
            ),
            Self::Clipboard(error) => write!(formatter, "could not copy OCR text: {error}"),
            Self::Image(error) => write!(formatter, "could not prepare the OCR image: {error}"),
        }
    }
}

impl Error for OcrError {}

impl From<ClipboardError> for OcrError {
    fn from(error: ClipboardError) -> Self {
        Self::Clipboard(error)
    }
}

impl From<ImageError> for OcrError {
    fn from(error: ImageError) -> Self {
        Self::Image(error)
    }
}

pub trait OcrBackend {
    fn recognize(&mut self, frame: &Frame) -> Result<String, OcrError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextCopy {
    pub text: String,
    pub clipboard_attempts: usize,
}

#[derive(Debug, Default)]
pub struct FakeOcr {
    pub results: VecDeque<Result<String, OcrError>>,
    pub calls: usize,
}

impl FakeOcr {
    pub fn new(result: impl Into<String>) -> Self {
        Self {
            results: VecDeque::from([Ok(result.into())]),
            calls: 0,
        }
    }

    pub fn fail_next(&mut self, error: OcrError) {
        self.results.push_back(Err(error));
    }
}

impl OcrBackend for FakeOcr {
    fn recognize(&mut self, _frame: &Frame) -> Result<String, OcrError> {
        self.calls += 1;
        self.results
            .pop_front()
            .unwrap_or_else(|| Ok(String::new()))
    }
}

pub fn prepare_ocr_frame(frame: &Frame, maximum: u32) -> Result<Frame, OcrError> {
    if maximum == 0 {
        return Err(OcrError::Backend(
            "the OCR engine reported a zero maximum image dimension".to_owned(),
        ));
    }
    if frame.width().max(frame.height()) > maximum {
        Ok(frame.thumbnail(maximum)?)
    } else {
        Ok(frame.clone())
    }
}

pub fn validate_ocr_text(text: &str) -> Result<(), OcrError> {
    if text.trim().is_empty() {
        return Err(OcrError::NoText);
    }
    if text.len() > MAX_OCR_TEXT_BYTES {
        return Err(OcrError::TextTooLarge);
    }
    if text.contains('\0') {
        return Err(OcrError::InvalidText(
            "null characters are not supported".to_owned(),
        ));
    }
    if text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(OcrError::InvalidText(
            "unsupported control characters".to_owned(),
        ));
    }
    Ok(())
}

pub fn copy_text(
    clipboard: &mut dyn ClipboardBackend,
    text: &str,
    retry: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
) -> Result<TextCopy, OcrError> {
    validate_ocr_text(text)?;
    let clipboard_attempts = write_text_with_retry(clipboard, text, retry, sleep)?;
    Ok(TextCopy {
        text: text.to_owned(),
        clipboard_attempts,
    })
}

pub fn recognize_and_copy(
    clipboard: &mut dyn ClipboardBackend,
    ocr: &mut dyn OcrBackend,
    frame: &Frame,
    retry: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
) -> Result<TextCopy, OcrError> {
    let text = ocr.recognize(frame)?;
    copy_text(clipboard, &text, retry, sleep)
}
