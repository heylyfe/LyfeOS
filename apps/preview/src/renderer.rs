use crate::budget::{read_bounded, Deadline};
use crate::{detect_format, Preview, PreviewError, PreviewKind, PreviewOptions};
use std::path::Path;
use syntax_highlight::Language;

pub trait Renderer {
    fn render(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        options: &PreviewOptions,
    ) -> Result<Preview, PreviewError>;

    fn render_page(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
    ) -> Result<Preview, PreviewError> {
        if page == 0 {
            self.render(kind, bytes, options)
        } else {
            Err(PreviewError::InvalidData(
                "page navigation is only available for paged formats".to_string(),
            ))
        }
    }

    fn render_page_with_language(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
        language: Option<Language>,
    ) -> Result<Preview, PreviewError> {
        let _ = language;
        self.render_page(kind, bytes, page, options)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct LocalRenderer;

impl Renderer for LocalRenderer {
    fn render(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        options: &PreviewOptions,
    ) -> Result<Preview, PreviewError> {
        crate::preview_bytes(kind, bytes, options)
    }

    fn render_page(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
    ) -> Result<Preview, PreviewError> {
        crate::preview_bytes_page(kind, bytes, page, options)
    }

    fn render_page_with_language(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
        language: Option<Language>,
    ) -> Result<Preview, PreviewError> {
        crate::preview_bytes_page_with_language(kind, bytes, page, options, language)
    }
}

pub fn render_path(
    renderer: &impl Renderer,
    path: impl AsRef<Path>,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    render_path_page(renderer, path, 0, options)
}

pub fn render_path_page(
    renderer: &impl Renderer,
    path: impl AsRef<Path>,
    page: u32,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    let path = path.as_ref();
    let (kind, bytes) = read_path(path, options)?;
    let language = syntax_language(kind, path);
    renderer.render_page_with_language(kind, &bytes, page, options, language)
}

pub fn render_path_page_cancellable(
    renderer: &crate::worker::ProcessRenderer,
    path: impl AsRef<Path>,
    page: u32,
    options: &PreviewOptions,
    cancellation: &crate::worker::RenderCancellation,
) -> Result<Preview, PreviewError> {
    if cancellation.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }
    let path = path.as_ref();
    let (kind, bytes) = read_path(path, options)?;
    if cancellation.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }
    let language = syntax_language(kind, path);
    renderer.render_page_cancellable_with_language(
        kind,
        &bytes,
        page,
        options,
        cancellation,
        language,
    )
}

fn syntax_language(kind: PreviewKind, path: &Path) -> Option<Language> {
    match kind {
        PreviewKind::Code | PreviewKind::Markdown => Language::from_path(path),
        _ => None,
    }
}

fn read_path(
    path: impl AsRef<Path>,
    options: &PreviewOptions,
) -> Result<(PreviewKind, Vec<u8>), PreviewError> {
    options.validate()?;
    let deadline = Deadline::new(options.timeout);
    let path = path.as_ref();
    let metadata = std::fs::symlink_metadata(path)?;
    deadline.check()?;
    if !metadata.file_type().is_file() {
        return Err(PreviewError::InvalidData(
            "preview input must be a regular file, not a symlink or special file".to_string(),
        ));
    }
    if metadata.len() > options.max_input_bytes as u64 {
        return Err(PreviewError::InputTooLarge {
            limit: options.max_input_bytes,
        });
    }
    let file = std::fs::File::open(path)?;
    let opened_metadata = file.metadata()?;
    if !opened_metadata.file_type().is_file() {
        return Err(PreviewError::InvalidData(
            "preview input is not a regular file".to_string(),
        ));
    }
    if opened_metadata.len() > options.max_input_bytes as u64 {
        return Err(PreviewError::InputTooLarge {
            limit: options.max_input_bytes,
        });
    }
    let bytes = read_bounded(file, options.max_input_bytes, &deadline)?;
    let kind = detect_format(path, &bytes);
    Ok((kind, bytes))
}
