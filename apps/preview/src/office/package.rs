use super::xml::{local_name, XmlCursor};
use crate::budget::Deadline;
use crate::{PreviewError, PreviewOptions};
use quick_xml::events::Event;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub(crate) struct Relationship {
    pub(crate) kind: String,
    pub(crate) target: String,
    pub(crate) external: bool,
}

pub(crate) struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    options: &'a PreviewOptions,
    deadline: &'a Deadline,
    extracted_bytes: u64,
    images: usize,
}

#[derive(Clone, Copy)]
enum PartKind {
    Xml,
    Image,
}

impl PartKind {
    fn limit(self, options: &PreviewOptions) -> usize {
        match self {
            Self::Xml => options.max_office_xml_bytes,
            Self::Image => options.max_office_image_bytes,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Xml => "office XML part cap",
            Self::Image => "office image byte cap",
        }
    }
}

impl<'a> Package<'a> {
    pub(crate) fn new(
        bytes: &'a [u8],
        options: &'a PreviewOptions,
        deadline: &'a Deadline,
    ) -> Result<Self, PreviewError> {
        deadline.check()?;
        validate_central_directory(bytes, options.max_archive_entries)?;
        let archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|error| PreviewError::InvalidData(format!("invalid Office ZIP: {error}")))?;
        if archive.len() > options.max_archive_entries {
            return Err(PreviewError::LimitExceeded("office entry cap"));
        }
        Ok(Self {
            archive,
            options,
            deadline,
            extracted_bytes: 0,
            images: 0,
        })
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.archive
            .file_names()
            .any(|candidate| candidate.is_ok_and(|candidate| candidate == name))
    }

    pub(crate) fn read_xml(&mut self, name: &str) -> Result<Vec<u8>, PreviewError> {
        self.read_part(name, PartKind::Xml)
    }

    pub(crate) fn read_optional_xml(
        &mut self,
        name: &str,
    ) -> Result<Option<Vec<u8>>, PreviewError> {
        if self.contains(name) {
            self.read_xml(name).map(Some)
        } else {
            Ok(None)
        }
    }

    pub(crate) fn read_image(&mut self, name: &str) -> Result<Vec<u8>, PreviewError> {
        if self.images >= self.options.max_office_images {
            return Err(PreviewError::LimitExceeded("office image count cap"));
        }
        let bytes = self.read_part(name, PartKind::Image)?;
        self.images += 1;
        Ok(bytes)
    }

    fn read_part(&mut self, name: &str, kind: PartKind) -> Result<Vec<u8>, PreviewError> {
        let limit = kind.limit(self.options);
        let deadline = self.deadline;
        let mut extracted = self.extracted_bytes;
        let mut entry = self.archive.by_name(name).map_err(|error| {
            PreviewError::InvalidData(format!("missing or invalid Office part {name}: {error}"))
        })?;
        let declared = entry.size();
        let compressed = entry.compressed_size();
        if declared > limit as u64 {
            return Err(PreviewError::LimitExceeded(kind.label()));
        }
        if declared.saturating_add(extracted) > self.options.max_office_uncompressed_bytes {
            return Err(PreviewError::LimitExceeded("office uncompressed byte cap"));
        }
        if declared > 1024 * 1024 && declared > compressed.saturating_mul(1000) {
            return Err(PreviewError::LimitExceeded("office compression ratio cap"));
        }

        let mut output = Vec::new();
        let mut buffer = [0_u8; 8192];
        loop {
            deadline.check()?;
            let count = entry.read(&mut buffer).map_err(|error| {
                PreviewError::InvalidData(format!("cannot decompress Office part {name}: {error}"))
            })?;
            if count == 0 {
                break;
            }
            if output.len().saturating_add(count) > limit {
                return Err(PreviewError::LimitExceeded(kind.label()));
            }
            extracted = extracted.saturating_add(count as u64);
            if extracted > self.options.max_office_uncompressed_bytes {
                return Err(PreviewError::LimitExceeded("office uncompressed byte cap"));
            }
            output.extend_from_slice(&buffer[..count]);
        }
        drop(entry);
        self.extracted_bytes = extracted;
        deadline.check()?;
        Ok(output)
    }

    pub(crate) fn relationships(
        &mut self,
        source_part: &str,
    ) -> Result<HashMap<String, Relationship>, PreviewError> {
        let path = relationship_path(source_part);
        let Some(bytes) = self.read_optional_xml(&path)? else {
            return Ok(HashMap::new());
        };
        let mut cursor = XmlCursor::new(&bytes, self.options, self.deadline);
        let mut relationships = HashMap::new();
        loop {
            match cursor.next()? {
                Event::Start(start) | Event::Empty(start)
                    if local_name(start.name().as_ref()) == b"Relationship" =>
                {
                    let id = cursor.attribute(&start, b"Id")?;
                    let kind = cursor.attribute(&start, b"Type")?;
                    let target = cursor.attribute(&start, b"Target")?;
                    let external = cursor
                        .attribute(&start, b"TargetMode")?
                        .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
                    if let (Some(id), Some(kind), Some(target)) = (id, kind, target) {
                        relationships.insert(
                            id,
                            Relationship {
                                kind,
                                target,
                                external,
                            },
                        );
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(relationships)
    }

    pub(crate) fn resolve_relationship(
        &self,
        source_part: &str,
        relationship: &Relationship,
        expected_kind: &str,
    ) -> Result<Option<String>, PreviewError> {
        if relationship.external || !relationship.kind.ends_with(expected_kind) {
            return Ok(None);
        }
        resolve_target(source_part, &relationship.target).map(Some)
    }
}

pub(crate) fn relationship_path(source_part: &str) -> String {
    let (parent, file) = source_part.rsplit_once('/').unwrap_or(("", source_part));
    if parent.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{parent}/_rels/{file}.rels")
    }
}

pub(crate) fn resolve_target(source_part: &str, target: &str) -> Result<String, PreviewError> {
    if target.is_empty()
        || target.starts_with("//")
        || target.contains('\\')
        || target.contains('\0')
    {
        return Err(PreviewError::InvalidData(
            "unsafe OOXML relationship target".to_string(),
        ));
    }
    let parent = source_part
        .rsplit_once('/')
        .map(|(parent, _)| parent)
        .unwrap_or("");
    let combined = if let Some(rooted) = target.strip_prefix('/') {
        rooted.to_string()
    } else if parent.is_empty() {
        target.to_string()
    } else {
        format!("{parent}/{target}")
    };
    let mut components = Vec::new();
    for component in combined.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if components.pop().is_none() {
                    return Err(PreviewError::InvalidData(
                        "OOXML relationship escapes the package root".to_string(),
                    ));
                }
            }
            _ if component.contains(':') => {
                return Err(PreviewError::InvalidData(
                    "OOXML relationship contains a drive or stream".to_string(),
                ));
            }
            _ => components.push(component),
        }
    }
    if components.is_empty() {
        return Err(PreviewError::InvalidData(
            "empty OOXML relationship target".to_string(),
        ));
    }
    Ok(components.join("/"))
}

fn validate_central_directory(bytes: &[u8], max_entries: usize) -> Result<(), PreviewError> {
    if bytes.len() < 22 {
        return Err(PreviewError::InvalidData(
            "truncated Office ZIP end record".to_string(),
        ));
    }
    let mut end_record = None;
    for index in (0..=bytes.len() - 22).rev().take(65_557) {
        if &bytes[index..index + 4] == b"PK\x05\x06" {
            let comment = u16::from_le_bytes([bytes[index + 20], bytes[index + 21]]) as usize;
            if index + 22 + comment == bytes.len() {
                end_record = Some(index);
                break;
            }
        }
    }
    let end_record = end_record.ok_or_else(|| {
        PreviewError::InvalidData("Office ZIP end record was not found".to_string())
    })?;
    let disk_entries = read_u16(bytes, end_record + 8)? as usize;
    let total_entries = read_u16(bytes, end_record + 10)? as usize;
    let central_size = read_u32(bytes, end_record + 12)? as usize;
    let central_offset = read_u32(bytes, end_record + 16)? as usize;
    if disk_entries != total_entries {
        return Err(PreviewError::InvalidData(
            "multi-disk Office ZIPs are unsupported".to_string(),
        ));
    }
    if total_entries == u16::MAX as usize
        || central_size == u32::MAX as usize
        || central_offset == u32::MAX as usize
    {
        return Err(PreviewError::UnsupportedFormat(
            "ZIP64 Office archives are unsupported".to_string(),
        ));
    }
    if total_entries > max_entries {
        return Err(PreviewError::LimitExceeded("office entry cap"));
    }
    let central_end = central_offset.checked_add(central_size).ok_or_else(|| {
        PreviewError::InvalidData("invalid Office ZIP central directory".to_string())
    })?;
    if central_end > end_record || central_offset > central_end {
        return Err(PreviewError::InvalidData(
            "invalid Office ZIP central directory bounds".to_string(),
        ));
    }

    let mut position = central_offset;
    let mut count = 0_usize;
    let mut names = HashSet::new();
    while position < central_end {
        if read_array::<4>(bytes, position)? != *b"PK\x01\x02" {
            return Err(PreviewError::InvalidData(
                "invalid Office ZIP central header".to_string(),
            ));
        }
        let name_length = read_u16(bytes, position + 28)? as usize;
        let extra_length = read_u16(bytes, position + 30)? as usize;
        let comment_length = read_u16(bytes, position + 32)? as usize;
        let name_start = position.checked_add(46).ok_or_else(|| {
            PreviewError::InvalidData("invalid Office ZIP entry bounds".to_string())
        })?;
        let name_end = name_start.checked_add(name_length).ok_or_else(|| {
            PreviewError::InvalidData("invalid Office ZIP entry bounds".to_string())
        })?;
        let entry_end = name_end
            .checked_add(extra_length)
            .and_then(|value| value.checked_add(comment_length))
            .ok_or_else(|| {
                PreviewError::InvalidData("invalid Office ZIP entry bounds".to_string())
            })?;
        if entry_end > central_end || name_end > bytes.len() {
            return Err(PreviewError::InvalidData(
                "truncated Office ZIP central entry".to_string(),
            ));
        }
        let name = String::from_utf8_lossy(&bytes[name_start..name_end]).into_owned();
        if !names.insert(name) {
            return Err(PreviewError::InvalidData(
                "duplicate Office ZIP part names are forbidden".to_string(),
            ));
        }
        count += 1;
        if count > max_entries {
            return Err(PreviewError::LimitExceeded("office entry cap"));
        }
        position = entry_end;
    }
    if position != central_end || count != total_entries {
        return Err(PreviewError::InvalidData(
            "Office ZIP central entry count mismatch".to_string(),
        ));
    }
    Ok(())
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, PreviewError> {
    Ok(u16::from_le_bytes(read_array(bytes, offset)?))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, PreviewError> {
    Ok(u32::from_le_bytes(read_array(bytes, offset)?))
}

fn read_array<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], PreviewError> {
    let end = offset
        .checked_add(N)
        .ok_or_else(|| PreviewError::InvalidData("invalid Office ZIP offset".to_string()))?;
    bytes
        .get(offset..end)
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| PreviewError::InvalidData("truncated Office ZIP".to_string()))
}
