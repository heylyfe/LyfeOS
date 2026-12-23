use crate::{prepare_ocr_frame, table, Frame, OcrBackend, OcrError, Word};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrResult};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

struct ComMta;

impl ComMta {
    fn new() -> Result<Self, OcrError> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|error| backend("COM initialization", error))?;
        Ok(Self)
    }
}

impl Drop for ComMta {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub struct WindowsOcr {
    /// Rows and columns instead of lines.
    table: bool,
}

impl WindowsOcr {
    pub fn new(table: bool) -> Self {
        Self { table }
    }
}

impl OcrBackend for WindowsOcr {
    fn recognize(&mut self, frame: &Frame) -> Result<String, OcrError> {
        let _com = ComMta::new()?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|error| {
            OcrError::Backend(format!(
                "no installed recognizer language matches the Windows profile: {error}"
            ))
        })?;
        let maximum =
            OcrEngine::MaxImageDimension().map_err(|error| backend("dimension query", error))?;
        let prepared = prepare_ocr_frame(frame, maximum)?;
        let width = i32::try_from(prepared.width())
            .map_err(|_| OcrError::Backend("OCR image width is too large".to_owned()))?;
        let height = i32::try_from(prepared.height())
            .map_err(|_| OcrError::Backend("OCR image height is too large".to_owned()))?;
        let pixels = prepared.to_packed_bgra();
        let buffer = CryptographicBuffer::CreateFromByteArray(&pixels)
            .map_err(|error| backend("buffer creation", error))?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            width,
            height,
            BitmapAlphaMode::Straight,
        )
        .map_err(|error| backend("bitmap creation", error))?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|error| backend("starting recognition", error))?
            .join()
            .map_err(|error| backend("recognition", error))?;
        let text = if self.table {
            words(&result).map(table)
        } else {
            lines(&result)
        }
        .map_err(|error| backend("reading the result", error))?;
        bitmap
            .Close()
            .map_err(|error| backend("closing the bitmap", error))?;
        Ok(text)
    }
}

/// `OcrResult::Text` puts everything on one line, so the lines are read here.
fn lines(result: &OcrResult) -> windows::core::Result<String> {
    let mut lines = Vec::new();
    for line in &result.Lines()? {
        lines.push(line.Text()?.to_string_lossy());
    }
    Ok(lines.join("\r\n"))
}

fn words(result: &OcrResult) -> windows::core::Result<Vec<Word>> {
    let mut words = Vec::new();
    for line in &result.Lines()? {
        for word in &line.Words()? {
            let place = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string_lossy(),
                left: place.X,
                top: place.Y,
                width: place.Width,
                height: place.Height,
            });
        }
    }
    Ok(words)
}

fn backend(operation: &str, error: windows::core::Error) -> OcrError {
    OcrError::Backend(format!("{operation}: {error}"))
}
