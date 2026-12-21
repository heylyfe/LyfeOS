use super::{Vault, VaultError};
use crate::clipboard::ClipboardImage;
use std::io;

pub const INBOX_DIR: &str = "Inbox";
pub const ATTACHMENTS_DIR: &str = "Attachments";
const MAX_UNIQUE_ATTEMPTS: usize = 10_000;

pub fn is_inbox_path(rel_path: &str) -> bool {
    rel_path
        .strip_prefix(INBOX_DIR)
        .is_some_and(|rest| rest.starts_with('/'))
}

impl Vault {
    fn write_new_unique(
        &self,
        directory: &str,
        stem: &str,
        extension: &str,
        data: &[u8],
    ) -> Result<String, VaultError> {
        let absolute_dir = self.root.join(directory);
        self.fs.create_dir_all(&absolute_dir)?;
        for counter in 1..=MAX_UNIQUE_ATTEMPTS {
            let file_name = if counter == 1 {
                format!("{stem}.{extension}")
            } else {
                format!("{stem}-{counter}.{extension}")
            };
            let rel_path = format!("{directory}/{file_name}");
            match self.fs.write_new(&self.root.join(&rel_path), data) {
                Ok(()) => return Ok(rel_path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(VaultError::Io(error)),
            }
        }
        Err(VaultError::AlreadyExists(format!(
            "could not allocate a unique file in {directory}"
        )))
    }

    pub fn attach_image(&self, image: &ClipboardImage) -> Result<String, VaultError> {
        self.write_new_unique(
            ATTACHMENTS_DIR,
            "clipboard",
            image.extension(),
            image.as_bytes(),
        )
    }

    pub fn refresh_inbox(&mut self) -> Result<usize, VaultError> {
        let mut disk_files = Vec::new();
        if self.fs.exists(&self.root.join(INBOX_DIR)) {
            self.walk(INBOX_DIR, &mut disk_files)?;
        }
        disk_files.sort();
        let indexed = self
            .index
            .notes
            .keys()
            .filter(|path| is_inbox_path(path))
            .cloned()
            .collect::<Vec<_>>();
        let mut changed = 0;
        for rel_path in &disk_files {
            let meta = self.fs.meta(&self.root.join(rel_path))?;
            let stale = self.index.notes.get(rel_path).is_none_or(|note| {
                note.modified_ms != meta.modified_ms || note.len_bytes != meta.len_bytes
            });
            if stale {
                self.reindex_note(rel_path)?;
                changed += 1;
            }
        }
        for rel_path in indexed {
            if !disk_files.contains(&rel_path) {
                self.index.remove_note(&rel_path);
                changed += 1;
            }
        }
        if changed > 0 {
            self.save_cache()?;
        }
        Ok(changed)
    }
}
