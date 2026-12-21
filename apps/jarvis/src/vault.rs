use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use crate::{
    adapters::{VaultPort, VaultSearchHit},
    cancellation::CancelToken,
    error::{CoreError, Result},
};

const MAX_QUERY_CHARS: usize = 512;
const MAX_RESULTS: usize = 20;
const MAX_DEPTH: usize = 32;
const MAX_FILES: usize = 4096;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct LocalVault {
    root: PathBuf,
}

impl LocalVault {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        if !root.is_absolute() || root.as_os_str().is_empty() {
            return Err(CoreError::InvalidInput(
                "The local vault root must be an absolute path".to_string(),
            ));
        }
        let root = fs::canonicalize(root).map_err(|error| {
            CoreError::InvalidInput(format!("Cannot open the local vault root: {error}"))
        })?;
        if !fs::metadata(&root)
            .map_err(|error| {
                CoreError::InvalidInput(format!("Cannot inspect the local vault root: {error}"))
            })?
            .is_dir()
        {
            return Err(CoreError::InvalidInput(
                "The local vault root must be an existing directory".to_string(),
            ));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl VaultPort for LocalVault {
    fn search(
        &self,
        query: &str,
        limit: usize,
        cancel: &CancelToken,
    ) -> Result<Vec<VaultSearchHit>> {
        validate_query(query)?;
        if !(1..=MAX_RESULTS).contains(&limit) {
            return Err(CoreError::InvalidArguments(
                "Vault search limit must be between 1 and 20".to_string(),
            ));
        }
        cancel.check()?;
        let terms = query_terms(query)?;
        let mut files = Vec::new();
        collect_markdown_files(&self.root, &self.root, 0, &mut files, cancel)?;
        files.sort();
        let mut hits = Vec::new();
        for path in files {
            cancel.check()?;
            let (title, content) = read_note(&path)?;
            let searchable = format!("{title}\n{content}").to_lowercase();
            if terms.iter().all(|term| searchable.contains(term.as_str())) {
                hits.push(VaultSearchHit {
                    title,
                    rel_path: relative_name(&self.root, &path)?,
                });
                if hits.len() == limit {
                    break;
                }
            }
        }
        cancel.check()?;
        Ok(hits)
    }
}

fn validate_query(query: &str) -> Result<()> {
    if query.trim().is_empty() || query.chars().count() > MAX_QUERY_CHARS {
        return Err(CoreError::InvalidArguments(
            "Vault search query must contain 1 to 512 characters".to_string(),
        ));
    }
    Ok(())
}

fn query_terms(query: &str) -> Result<Vec<String>> {
    let terms = query
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Err(CoreError::InvalidArguments(
            "Vault search query must contain letters or numbers".to_string(),
        ));
    }
    Ok(terms)
}

fn collect_markdown_files(
    root: &Path,
    directory: &Path,
    depth: usize,
    files: &mut Vec<PathBuf>,
    cancel: &CancelToken,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(CoreError::ResourceExceeded(
            "Local vault exceeds the maximum directory depth of 32".to_string(),
        ));
    }
    let entries = fs::read_dir(directory).map_err(|error| {
        CoreError::ToolFailed(format!("Cannot read the local vault directory: {error}"))
    })?;
    for entry in entries {
        cancel.check()?;
        let entry = entry.map_err(|error| {
            CoreError::ToolFailed(format!("Cannot inspect a local vault entry: {error}"))
        })?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let file_type = entry.file_type().map_err(|error| {
            CoreError::ToolFailed(format!("Cannot inspect a local vault entry: {error}"))
        })?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_markdown_files(root, &path, depth + 1, files, cancel)?;
            continue;
        }
        if !file_type.is_file() || !is_markdown(&path) {
            continue;
        }
        let canonical = fs::canonicalize(&path).map_err(|error| {
            CoreError::ToolFailed(format!("Cannot resolve a local vault note: {error}"))
        })?;
        if !canonical.starts_with(root) {
            continue;
        }
        files.push(canonical);
        if files.len() > MAX_FILES {
            return Err(CoreError::ResourceExceeded(
                "Local vault exceeds the maximum of 4096 Markdown notes".to_string(),
            ));
        }
    }
    Ok(())
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        })
}

fn read_note(path: &Path) -> Result<(String, String)> {
    let metadata = fs::metadata(path).map_err(|error| {
        CoreError::ToolFailed(format!("Cannot inspect a local vault note: {error}"))
    })?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(CoreError::ResourceExceeded(
            "A local vault note exceeds the maximum size of 4 MiB".to_string(),
        ));
    }
    let file = fs::File::open(path).map_err(|error| {
        CoreError::ToolFailed(format!("Cannot open a local vault note: {error}"))
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| {
            CoreError::ToolFailed(format!("Cannot read a local vault note: {error}"))
        })?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(CoreError::ResourceExceeded(
            "A local vault note exceeds the maximum size of 4 MiB".to_string(),
        ));
    }
    let content = String::from_utf8(bytes).map_err(|_| {
        CoreError::ToolFailed("Local vault notes must be valid UTF-8 Markdown".to_string())
    })?;
    let title = content
        .lines()
        .filter_map(|line| line.trim().strip_prefix("# "))
        .map(str::trim)
        .find(|title| !title.is_empty())
        .map(clean_display)
        .filter(|title| !title.is_empty())
        .or_else(|| {
            path.file_stem()
                .map(|stem| clean_display(&stem.to_string_lossy()))
                .filter(|title| !title.is_empty())
        })
        .unwrap_or_else(|| "Untitled note".to_string());
    Ok((title, content))
}

fn relative_name(root: &Path, path: &Path) -> Result<String> {
    let relative = path.strip_prefix(root).map_err(|_| {
        CoreError::PermissionDenied(
            "A local vault note resolved outside the configured root".to_string(),
        )
    })?;
    let name = relative
        .components()
        .map(|component| clean_display(&component.as_os_str().to_string_lossy()))
        .collect::<Vec<_>>()
        .join("/");
    if name.is_empty() {
        return Err(CoreError::ToolFailed(
            "A local vault note has an empty relative path".to_string(),
        ));
    }
    Ok(name)
}

fn clean_display(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(256)
        .collect::<String>()
        .trim()
        .to_string()
}
