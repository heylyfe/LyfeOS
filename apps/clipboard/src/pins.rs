use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{Display, Formatter};
use zeroize::{Zeroize, Zeroizing};

use crate::content::{ClipboardContent, ContentError};
use crate::history::{ExclusionReason, HistoryConfig, SensitiveKind};
use crate::search::matches_query;
use crate::sensitivity;

pub const MAX_PINS: usize = 500;
pub const MAX_USER_CATEGORIES: usize = 50;
pub const MAX_PIN_TOTAL_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_CATEGORY_CHARS: usize = 60;
pub const MAX_LABEL_CHARS: usize = 120;
pub const GENERAL_CATEGORY_ID: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: u64,
    pub name: String,
    pub position: u32,
    pub created_at_unix_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: u64,
    pub category_id: u64,
    pub label: String,
    pub content: ClipboardContent,
    pub source_app: Option<String>,
    pub position: u32,
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
}

impl Drop for Pin {
    fn drop(&mut self) {
        self.label.zeroize();
        if let Some(source_app) = &mut self.source_app {
            source_app.zeroize();
        }
    }
}

#[derive(Debug)]
pub struct PinDraft<'a> {
    pub content: ClipboardContent,
    pub label: &'a str,
    pub category: &'a str,
    pub source_app: Option<&'a str>,
    pub now_unix_ms: u64,
    pub allow_sensitive: bool,
}

impl<'a> PinDraft<'a> {
    pub fn new(
        content: ClipboardContent,
        label: &'a str,
        category: &'a str,
        source_app: Option<&'a str>,
        now_unix_ms: u64,
    ) -> Self {
        Self {
            content,
            label,
            category,
            source_app,
            now_unix_ms,
            allow_sensitive: false,
        }
    }

    pub fn allow_sensitive(mut self, allow: bool) -> Self {
        self.allow_sensitive = allow;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PinStore {
    format_version: u32,
    next_category_id: u64,
    next_pin_id: u64,
    categories: Vec<Category>,
    pins: Vec<Pin>,
}

impl Default for PinStore {
    fn default() -> Self {
        Self {
            format_version: 1,
            next_category_id: GENERAL_CATEGORY_ID + 1,
            next_pin_id: 1,
            categories: vec![Category {
                id: GENERAL_CATEGORY_ID,
                name: "General".to_string(),
                position: 0,
                created_at_unix_ms: 0,
            }],
            pins: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinBundle {
    pub format_version: u32,
    pub categories: Vec<Category>,
    pub pins: Vec<Pin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportReport {
    pub categories_added: usize,
    pub pins_added: usize,
}

#[derive(Debug)]
pub enum PinError {
    Content(ContentError),
    SensitiveBlocked(ExclusionReason),
    SensitiveWarning(SensitiveKind),
    InvalidLabel,
    InvalidCategory(String),
    DuplicateCategory,
    NotFound,
    Limit(&'static str),
    InvalidBundle(&'static str),
    IdExhausted,
}

impl Display for PinError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Content(source) => write!(formatter, "invalid pin content: {source}"),
            Self::SensitiveBlocked(reason) => write!(formatter, "pin blocked: {reason}"),
            Self::SensitiveWarning(kind) => write!(
                formatter,
                "warning: this pin looks like a secret ({}); explicit confirmation is required",
                sensitive_kind_name(*kind)
            ),
            Self::InvalidLabel => {
                write!(formatter, "pin labels must contain at most 120 characters")
            }
            Self::InvalidCategory(message) => write!(formatter, "invalid category: {message}"),
            Self::DuplicateCategory => {
                write!(formatter, "a category with that name already exists")
            }
            Self::NotFound => write!(formatter, "pin or category does not exist"),
            Self::Limit(kind) => write!(formatter, "pin store limit reached: {kind}"),
            Self::InvalidBundle(message) => write!(formatter, "invalid pin bundle: {message}"),
            Self::IdExhausted => write!(formatter, "pin identifiers are exhausted"),
        }
    }
}

impl Error for PinError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Content(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ContentError> for PinError {
    fn from(error: ContentError) -> Self {
        Self::Content(error)
    }
}

impl PinStore {
    pub fn validate(&self) -> Result<(), PinError> {
        if self.format_version != 1 {
            return Err(PinError::InvalidBundle("unsupported pin store version"));
        }
        if self.next_category_id <= GENERAL_CATEGORY_ID || self.next_pin_id == 0 {
            return Err(PinError::InvalidBundle("invalid next identifier"));
        }
        if self.pins.len() > MAX_PINS {
            return Err(PinError::Limit("pin count"));
        }
        if self.categories.len() > MAX_USER_CATEGORIES + 1 {
            return Err(PinError::Limit("category count"));
        }
        let mut category_ids = BTreeSet::new();
        let mut category_names = BTreeSet::new();
        for (position, category) in self.categories.iter().enumerate() {
            validate_category(category)?;
            if category.position as usize != position
                || category.id == 0
                || !category_ids.insert(category.id)
                || !category_names.insert(category.name.to_lowercase())
            {
                return Err(PinError::InvalidBundle(
                    "invalid category ordering or identity",
                ));
            }
            if category.id >= self.next_category_id {
                return Err(PinError::InvalidBundle(
                    "next category identifier is too small",
                ));
            }
        }
        if self.categories.first().map(|category| category.id) != Some(GENERAL_CATEGORY_ID)
            || self
                .categories
                .first()
                .map(|category| category.name.as_str())
                != Some("General")
        {
            return Err(PinError::InvalidBundle("General category is missing"));
        }
        let mut pin_ids = BTreeSet::new();
        let mut positions: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
        let mut total_bytes = 0_usize;
        for pin in &self.pins {
            validate_label(&pin.label)?;
            pin.content.validate()?;
            if pin.id == 0
                || pin.id >= self.next_pin_id
                || !pin_ids.insert(pin.id)
                || !category_ids.contains(&pin.category_id)
            {
                return Err(PinError::InvalidBundle("invalid pin identity or category"));
            }
            positions
                .entry(pin.category_id)
                .or_default()
                .push(pin.position);
            total_bytes = total_bytes.saturating_add(pin.content.byte_len());
        }
        if total_bytes > MAX_PIN_TOTAL_BYTES {
            return Err(PinError::Limit("total pin content"));
        }
        for mut category_positions in positions.into_values() {
            category_positions.sort_unstable();
            if category_positions
                .iter()
                .enumerate()
                .any(|(position, actual)| *actual as usize != position)
            {
                return Err(PinError::InvalidBundle("pin positions are not compact"));
            }
        }
        Ok(())
    }

    pub fn categories(&self) -> &[Category] {
        &self.categories
    }

    pub fn category(&self, id: u64) -> Option<&Category> {
        self.categories.iter().find(|category| category.id == id)
    }

    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    pub fn pin(&self, id: u64) -> Option<&Pin> {
        self.pins.iter().find(|pin| pin.id == id)
    }

    pub fn len(&self) -> usize {
        self.pins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
    }

    pub fn ordered_pins(&self) -> Vec<&Pin> {
        let mut pins: Vec<&Pin> = self.pins.iter().collect();
        pins.sort_by_key(|pin| {
            let category_position = self
                .category(pin.category_id)
                .map(|category| category.position)
                .unwrap_or(u32::MAX);
            (category_position, pin.position, pin.id)
        });
        pins
    }

    pub fn create_category(&mut self, name: &str, now_unix_ms: u64) -> Result<u64, PinError> {
        let name = validate_category_name(name)?;
        if self.category_by_name(&name).is_some() {
            return Err(PinError::DuplicateCategory);
        }
        self.insert_category(name, now_unix_ms)
    }

    pub fn rename_category(&mut self, id: u64, name: &str) -> Result<(), PinError> {
        if id == GENERAL_CATEGORY_ID {
            return Err(PinError::InvalidCategory(
                "General cannot be renamed".to_string(),
            ));
        }
        let name = validate_category_name(name)?;
        if self.category_by_name(&name).is_some() {
            return Err(PinError::DuplicateCategory);
        }
        let category = self.category_mut(id).ok_or(PinError::NotFound)?;
        category.name = name;
        Ok(())
    }

    pub fn move_category(&mut self, id: u64, new_position: usize) -> Result<(), PinError> {
        if id == GENERAL_CATEGORY_ID {
            return Err(PinError::InvalidCategory(
                "General cannot be reordered".to_string(),
            ));
        }
        let old_position = self.category(id).ok_or(PinError::NotFound)?.position as usize;
        let new_position = new_position.clamp(1, self.categories.len() - 1);
        let mut category = self.categories.remove(old_position);
        category.position = new_position as u32;
        self.categories.insert(new_position, category);
        self.reindex_categories();
        Ok(())
    }

    pub fn delete_category(&mut self, id: u64) -> Result<usize, PinError> {
        if id == GENERAL_CATEGORY_ID {
            return Err(PinError::InvalidCategory(
                "General cannot be deleted".to_string(),
            ));
        }
        let position = self.category(id).ok_or(PinError::NotFound)?.position as usize;
        self.categories.remove(position);
        let mut moved = 0;
        for pin in &mut self.pins {
            if pin.category_id == id {
                pin.category_id = GENERAL_CATEGORY_ID;
                moved += 1;
            }
        }
        self.reindex_categories();
        self.reindex_category(GENERAL_CATEGORY_ID);
        Ok(moved)
    }

    pub fn create_pin(
        &mut self,
        draft: PinDraft<'_>,
        policy: &HistoryConfig,
    ) -> Result<u64, PinError> {
        let PinDraft {
            content,
            label,
            category,
            source_app,
            now_unix_ms,
            allow_sensitive,
        } = draft;
        validate_label(label)?;
        assess_pin(&content, source_app, policy, allow_sensitive)?;
        let category_name = validate_category_name(category)?;
        if self.pins.len() >= MAX_PINS {
            return Err(PinError::Limit("pin count"));
        }
        if self.total_bytes().saturating_add(content.byte_len()) > MAX_PIN_TOTAL_BYTES {
            return Err(PinError::Limit("total pin content"));
        }
        let id = self.allocate_pin_id()?;
        let category_id = match self.category_by_name(&category_name) {
            Some(category) => category.id,
            None => self.insert_category(category_name, now_unix_ms)?,
        };
        let position = self.category_pin_count(category_id) as u32;
        self.pins.push(Pin {
            id,
            category_id,
            label: label.trim().to_string(),
            content,
            source_app: source_app.map(str::to_string),
            position,
            created_at_unix_ms: now_unix_ms,
            updated_at_unix_ms: now_unix_ms,
        });
        Ok(id)
    }

    pub fn update_pin(
        &mut self,
        id: u64,
        draft: PinDraft<'_>,
        policy: &HistoryConfig,
    ) -> Result<(), PinError> {
        let PinDraft {
            content,
            label,
            category,
            source_app,
            now_unix_ms,
            allow_sensitive,
        } = draft;
        validate_label(label)?;
        let index = self
            .pins
            .iter()
            .position(|pin| pin.id == id)
            .ok_or(PinError::NotFound)?;
        assess_pin(&content, source_app, policy, allow_sensitive)?;
        let category_name = validate_category_name(category)?;
        let old_category_id = self.pins[index].category_id;
        let old_bytes = self.pins[index].content.byte_len();
        let new_total = self
            .total_bytes()
            .saturating_sub(old_bytes)
            .saturating_add(content.byte_len());
        if new_total > MAX_PIN_TOTAL_BYTES {
            return Err(PinError::Limit("total pin content"));
        }
        let category_id = match self.category_by_name(&category_name) {
            Some(category) => category.id,
            None => self.insert_category(category_name, now_unix_ms)?,
        };
        let position = if old_category_id == category_id {
            self.pins[index].position
        } else {
            self.category_pin_count(category_id) as u32
        };
        self.pins[index].label = label.trim().to_string();
        self.pins[index].category_id = category_id;
        self.pins[index].position = position;
        self.pins[index].content = content;
        self.pins[index].source_app = source_app.map(str::to_string);
        self.pins[index].updated_at_unix_ms = now_unix_ms;
        self.reindex_category(old_category_id);
        self.reindex_category(category_id);
        Ok(())
    }

    pub fn move_pin(
        &mut self,
        id: u64,
        category_id: u64,
        new_position: usize,
        now_unix_ms: u64,
    ) -> Result<(), PinError> {
        if self.category(category_id).is_none() {
            return Err(PinError::NotFound);
        }
        let index = self
            .pins
            .iter()
            .position(|pin| pin.id == id)
            .ok_or(PinError::NotFound)?;
        let old_category_id = self.pins[index].category_id;
        let old_position = self.pins[index].position;
        let target_count =
            self.category_pin_count(category_id) - usize::from(old_category_id == category_id);
        let new_position = new_position.min(target_count);
        let mut pin = self.pins.remove(index);
        for other in &mut self.pins {
            if other.category_id == old_category_id && other.position > old_position {
                other.position -= 1;
            }
            if other.category_id == category_id && other.position as usize >= new_position {
                other.position += 1;
            }
        }
        pin.category_id = category_id;
        pin.position = new_position as u32;
        pin.updated_at_unix_ms = now_unix_ms;
        self.pins.push(pin);
        self.reindex_category(old_category_id);
        self.reindex_category(category_id);
        Ok(())
    }

    pub fn delete_pin(&mut self, id: u64) -> Result<ClipboardContent, PinError> {
        let index = self
            .pins
            .iter()
            .position(|pin| pin.id == id)
            .ok_or(PinError::NotFound)?;
        let category_id = self.pins[index].category_id;
        let mut pin = self.pins.remove(index);
        self.reindex_category(category_id);
        Ok(std::mem::take(&mut pin.content))
    }

    pub fn search(&self, query: &str) -> Vec<u64> {
        self.ordered_pins()
            .into_iter()
            .filter(|pin| {
                let category = self
                    .category(pin.category_id)
                    .map(|category| category.name.as_str())
                    .unwrap_or("");
                let content = pin.content.searchable_text();
                matches_query(query, &[&pin.label, category, &content])
            })
            .map(|pin| pin.id)
            .collect()
    }

    pub fn shortcut_pins(&self, query: &str) -> Vec<u64> {
        self.search(query).into_iter().take(9).collect()
    }

    pub fn export_bundle(&self) -> Result<PinBundle, PinError> {
        self.validate()?;
        Ok(PinBundle {
            format_version: 1,
            categories: self.categories.clone(),
            pins: self.pins.clone(),
        })
    }

    pub fn import_bundle(
        &mut self,
        bundle: &PinBundle,
        now_unix_ms: u64,
        policy: &HistoryConfig,
        allow_sensitive: bool,
    ) -> Result<ImportReport, PinError> {
        validate_bundle(bundle, policy, allow_sensitive)?;
        let mut candidate = self.clone();
        let report = candidate.merge_bundle(bundle, now_unix_ms, policy, allow_sensitive)?;
        candidate.validate()?;
        *self = candidate;
        Ok(report)
    }

    pub fn total_bytes(&self) -> usize {
        self.pins.iter().fold(0_usize, |total, pin| {
            total.saturating_add(pin.content.byte_len())
        })
    }

    fn merge_bundle(
        &mut self,
        bundle: &PinBundle,
        now_unix_ms: u64,
        policy: &HistoryConfig,
        allow_sensitive: bool,
    ) -> Result<ImportReport, PinError> {
        let mut category_map = BTreeMap::new();
        let mut categories_added = 0;
        for category in &bundle.categories {
            let local_id = if category.id == GENERAL_CATEGORY_ID
                || category.name.eq_ignore_ascii_case("General")
            {
                GENERAL_CATEGORY_ID
            } else if let Some(local) = self.category_by_name(&category.name) {
                local.id
            } else {
                categories_added += 1;
                self.insert_category(category.name.clone(), now_unix_ms)?
            };
            category_map.insert(category.id, local_id);
        }
        let mut ordered = bundle.pins.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|pin| {
            let category_position = bundle
                .categories
                .iter()
                .find(|category| category.id == pin.category_id)
                .map(|category| category.position)
                .unwrap_or(u32::MAX);
            (category_position, pin.position, pin.id)
        });
        for pin in ordered {
            let category = self
                .category(category_map[&pin.category_id])
                .ok_or(PinError::InvalidBundle("category mapping is missing"))?
                .name
                .clone();
            self.create_pin(
                PinDraft::new(
                    pin.content.clone(),
                    &pin.label,
                    &category,
                    pin.source_app.as_deref(),
                    now_unix_ms,
                )
                .allow_sensitive(allow_sensitive),
                policy,
            )?;
        }
        Ok(ImportReport {
            categories_added,
            pins_added: bundle.pins.len(),
        })
    }

    fn assess_new_category(&self) -> Result<(), PinError> {
        if self.categories.len() > MAX_USER_CATEGORIES {
            Err(PinError::Limit("category count"))
        } else {
            Ok(())
        }
    }

    fn insert_category(&mut self, name: String, now_unix_ms: u64) -> Result<u64, PinError> {
        self.assess_new_category()?;
        let id = self.next_category_id;
        self.next_category_id = self
            .next_category_id
            .checked_add(1)
            .ok_or(PinError::IdExhausted)?;
        let position = self.categories.len() as u32;
        self.categories.push(Category {
            id,
            name,
            position,
            created_at_unix_ms: now_unix_ms,
        });
        Ok(id)
    }

    fn allocate_pin_id(&mut self) -> Result<u64, PinError> {
        let id = self.next_pin_id;
        self.next_pin_id = self
            .next_pin_id
            .checked_add(1)
            .ok_or(PinError::IdExhausted)?;
        Ok(id)
    }

    fn category_by_name(&self, name: &str) -> Option<&Category> {
        let name = name.to_lowercase();
        self.categories
            .iter()
            .find(|category| category.name.to_lowercase() == name)
    }

    fn category_mut(&mut self, id: u64) -> Option<&mut Category> {
        self.categories
            .iter_mut()
            .find(|category| category.id == id)
    }

    fn category_pin_count(&self, category_id: u64) -> usize {
        self.pins
            .iter()
            .filter(|pin| pin.category_id == category_id)
            .count()
    }

    fn reindex_categories(&mut self) {
        for (position, category) in self.categories.iter_mut().enumerate() {
            category.position = position as u32;
        }
    }

    fn reindex_category(&mut self, category_id: u64) {
        let mut indices: Vec<usize> = self
            .pins
            .iter()
            .enumerate()
            .filter(|(_, pin)| pin.category_id == category_id)
            .map(|(index, _)| index)
            .collect();
        indices.sort_by_key(|index| (self.pins[*index].position, self.pins[*index].id));
        for (position, index) in indices.into_iter().enumerate() {
            self.pins[index].position = position as u32;
        }
    }
}

fn assess_pin(
    content: &ClipboardContent,
    source_app: Option<&str>,
    policy: &HistoryConfig,
    allow_sensitive: bool,
) -> Result<(), PinError> {
    content.validate()?;
    if content.byte_len() > policy.max_entry_bytes {
        return Err(PinError::Limit("individual pin content"));
    }
    if policy.excludes_app(source_app) {
        return Err(PinError::SensitiveBlocked(
            ExclusionReason::ExcludedApplication,
        ));
    }
    let searchable = Zeroizing::new(content.searchable_text());
    if let Some(kind) = sensitivity::classify(&searchable) {
        if kind == SensitiveKind::PasswordManagerFormat {
            return Err(PinError::SensitiveBlocked(ExclusionReason::Sensitive(kind)));
        }
        if !allow_sensitive {
            return Err(PinError::SensitiveWarning(kind));
        }
    }
    Ok(())
}

fn validate_bundle(
    bundle: &PinBundle,
    policy: &HistoryConfig,
    allow_sensitive: bool,
) -> Result<(), PinError> {
    if bundle.format_version != 1 {
        return Err(PinError::InvalidBundle("unsupported bundle version"));
    }
    if bundle.pins.len() > MAX_PINS || bundle.categories.len() > MAX_USER_CATEGORIES + 1 {
        return Err(PinError::InvalidBundle("bundle exceeds item limits"));
    }
    let mut category_ids = BTreeSet::new();
    let mut category_names = BTreeSet::new();
    for category in &bundle.categories {
        validate_category(category)?;
        if category.id == 0
            || !category_ids.insert(category.id)
            || !category_names.insert(category.name.to_lowercase())
        {
            return Err(PinError::InvalidBundle(
                "duplicate category identity or name",
            ));
        }
    }
    if !category_ids.contains(&GENERAL_CATEGORY_ID) {
        return Err(PinError::InvalidBundle("General category is missing"));
    }
    let mut pin_ids = BTreeSet::new();
    for pin in &bundle.pins {
        validate_label(&pin.label)?;
        if pin.id == 0 || !pin_ids.insert(pin.id) || !category_ids.contains(&pin.category_id) {
            return Err(PinError::InvalidBundle("invalid pin identity or category"));
        }
        assess_pin(
            &pin.content,
            pin.source_app.as_deref(),
            policy,
            allow_sensitive,
        )?;
    }
    Ok(())
}

fn validate_category(category: &Category) -> Result<(), PinError> {
    validate_category_name(&category.name)?;
    Ok(())
}

fn validate_category_name(name: &str) -> Result<String, PinError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_CATEGORY_CHARS {
        return Err(PinError::InvalidCategory(
            "names must contain 1 to 60 characters".to_string(),
        ));
    }
    Ok(name.to_string())
}

fn validate_label(label: &str) -> Result<(), PinError> {
    if label.chars().count() > MAX_LABEL_CHARS {
        Err(PinError::InvalidLabel)
    } else {
        Ok(())
    }
}

fn sensitive_kind_name(kind: SensitiveKind) -> &'static str {
    match kind {
        SensitiveKind::PasswordManagerFormat => "password-manager format",
        SensitiveKind::PrivateKey => "private key",
        SensitiveKind::CredentialAssignment => "credential assignment",
        SensitiveKind::TokenLikeString => "token-like string",
    }
}
