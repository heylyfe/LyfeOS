use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::jarvis::JarvisCoreAdapter;
use crate::model::{DryRunReport, Permission};
use crate::recipe::{Recipe, RecipeError, RiskLabel};
use crate::signature::{verify_recipe, RecipeSignError, RecipeSignature, RecipeSignatureVerifier};
use crate::summary::{JarvisRecipeSummary, RecipeSignatureStatus};

pub const RECIPE_LIBRARY_FORMAT: &str = "automation-recipe-library";
pub const RECIPE_LIBRARY_VERSION: u32 = 1;
pub const MAX_LIBRARY_BYTES: usize = 64 * 1024;

#[derive(Debug)]
pub enum RecipeLibraryError {
    Io(String),
    InvalidManifest(String),
    Recipe(RecipeError),
    Signature(RecipeSignError),
    MissingVerifier(String),
    PermissionMismatch(String),
    DescriptionMismatch(String),
    DryRun(String),
}

impl fmt::Display for RecipeLibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "recipe library I/O failed: {message}"),
            Self::InvalidManifest(message) => write!(f, "invalid recipe library: {message}"),
            Self::Recipe(error) => write!(f, "{error}"),
            Self::Signature(error) => write!(f, "{error}"),
            Self::MissingVerifier(file) => {
                write!(f, "recipe {file} is signed but no verifier was supplied")
            }
            Self::PermissionMismatch(file) => write!(
                f,
                "recipe {file} manifest permissions do not exactly match its plan"
            ),
            Self::DescriptionMismatch(file) => write!(
                f,
                "recipe {file} manifest description does not match the recipe"
            ),
            Self::DryRun(message) => write!(f, "recipe dry run failed: {message}"),
        }
    }
}

impl std::error::Error for RecipeLibraryError {}

impl From<RecipeError> for RecipeLibraryError {
    fn from(value: RecipeError) -> Self {
        Self::Recipe(value)
    }
}

impl From<RecipeSignError> for RecipeLibraryError {
    fn from(value: RecipeSignError) -> Self {
        Self::Signature(value)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeLibraryManifest {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub description: String,
    pub recipes: Vec<LibraryRecipeEntry>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryRecipeEntry {
    pub file: String,
    pub name: String,
    pub description: String,
    pub required_permissions: Vec<Permission>,
    pub risk: RiskLabel,
    #[serde(default)]
    pub signature: Option<RecipeSignature>,
}

#[derive(Clone, Debug)]
pub struct RecipeImport {
    pub entry: LibraryRecipeEntry,
    pub recipe: Recipe,
    pub dry_run: DryRunReport,
    pub summary: JarvisRecipeSummary,
    pub signature: RecipeSignatureStatus,
}

#[derive(Clone, Debug)]
pub struct RecipeLibraryImport {
    pub library_name: String,
    pub recipes: Vec<RecipeImport>,
}

#[derive(Clone, Debug)]
pub struct RecipeLibrary {
    folder: PathBuf,
    manifest: RecipeLibraryManifest,
}

impl RecipeLibrary {
    pub fn load(folder: impl AsRef<Path>) -> Result<Self, RecipeLibraryError> {
        let folder = folder.as_ref().to_path_buf();
        let manifest_path = folder.join("library.json");
        let json = read_capped(&manifest_path, MAX_LIBRARY_BYTES)?;
        let manifest: RecipeLibraryManifest = serde_json::from_str(&json)
            .map_err(|error| RecipeLibraryError::InvalidManifest(error.to_string()))?;
        validate_manifest(&manifest)?;
        Ok(Self { folder, manifest })
    }

    pub fn manifest(&self) -> &RecipeLibraryManifest {
        &self.manifest
    }

    pub fn import_all(
        &self,
        adapter: &JarvisCoreAdapter,
        verifier: Option<&dyn RecipeSignatureVerifier>,
    ) -> Result<RecipeLibraryImport, RecipeLibraryError> {
        let mut recipes = Vec::with_capacity(self.manifest.recipes.len());
        for entry in &self.manifest.recipes {
            recipes.push(self.import_entry(entry, adapter, verifier)?);
        }
        Ok(RecipeLibraryImport {
            library_name: self.manifest.name.clone(),
            recipes,
        })
    }

    pub fn import_entry(
        &self,
        entry: &LibraryRecipeEntry,
        adapter: &JarvisCoreAdapter,
        verifier: Option<&dyn RecipeSignatureVerifier>,
    ) -> Result<RecipeImport, RecipeLibraryError> {
        validate_entry(entry)?;
        let path = self.folder.join(&entry.file);
        let json = read_capped(&path, crate::recipe::MAX_RECIPE_BYTES)?;
        let recipe = Recipe::from_json(&json)?;
        if entry.description != recipe.description() {
            return Err(RecipeLibraryError::DescriptionMismatch(entry.file.clone()));
        }
        if !permissions_match(entry, &recipe) {
            return Err(RecipeLibraryError::PermissionMismatch(entry.file.clone()));
        }
        let signature = match &entry.signature {
            Some(signature) => {
                let verifier = verifier
                    .ok_or_else(|| RecipeLibraryError::MissingVerifier(entry.file.clone()))?;
                let verified = verify_recipe(&recipe, signature, verifier)?;
                RecipeSignatureStatus::Verified {
                    key_id: verified.key_id,
                    recipe_id: verified.recipe_id,
                }
            }
            None => RecipeSignatureStatus::Unsigned,
        };
        let dry_run = adapter
            .propose_plan(recipe.plan())
            .map_err(|error| RecipeLibraryError::DryRun(error.to_string()))?;
        let summary = JarvisRecipeSummary::new(
            &entry.name,
            &entry.description,
            entry.risk,
            &dry_run,
            Some(&signature),
        );
        Ok(RecipeImport {
            entry: entry.clone(),
            recipe,
            dry_run,
            summary,
            signature,
        })
    }
}

fn validate_manifest(manifest: &RecipeLibraryManifest) -> Result<(), RecipeLibraryError> {
    if manifest.format != RECIPE_LIBRARY_FORMAT {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "format must be {RECIPE_LIBRARY_FORMAT}"
        )));
    }
    if manifest.version != RECIPE_LIBRARY_VERSION {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "unsupported version {}",
            manifest.version
        )));
    }
    if manifest.name.trim().is_empty() || manifest.description.trim().is_empty() {
        return Err(RecipeLibraryError::InvalidManifest(
            "library name and description must be non-empty".into(),
        ));
    }
    if manifest.recipes.is_empty() || manifest.recipes.len() > 64 {
        return Err(RecipeLibraryError::InvalidManifest(
            "a library must contain between 1 and 64 recipes".into(),
        ));
    }
    let mut files = BTreeSet::new();
    for entry in &manifest.recipes {
        validate_entry(entry)?;
        if !files.insert(entry.file.clone()) {
            return Err(RecipeLibraryError::InvalidManifest(format!(
                "duplicate recipe file {}",
                entry.file
            )));
        }
    }
    Ok(())
}

fn validate_entry(entry: &LibraryRecipeEntry) -> Result<(), RecipeLibraryError> {
    if entry.name.trim().is_empty() || entry.description.trim().is_empty() {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "{} needs a name and description",
            entry.file
        )));
    }
    if !valid_file_name(&entry.file) {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "unsafe recipe file name {}",
            entry.file
        )));
    }
    if entry.required_permissions.is_empty() {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "{} must declare exact required permissions",
            entry.file
        )));
    }
    let permissions: BTreeSet<(&str, &str)> = entry
        .required_permissions
        .iter()
        .map(|permission| (permission.capability.as_str(), permission.resource.as_str()))
        .collect();
    if permissions.len() != entry.required_permissions.len() {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "{} contains duplicate permissions",
            entry.file
        )));
    }
    Ok(())
}

fn valid_file_name(file: &str) -> bool {
    !file.is_empty()
        && file.ends_with(".json")
        && file != "library.json"
        && !file.contains('/')
        && !file.contains('\\')
        && !file.contains(':')
        && file != ".json"
}

fn permissions_match(entry: &LibraryRecipeEntry, recipe: &Recipe) -> bool {
    let declared: BTreeSet<(&str, &str)> = entry
        .required_permissions
        .iter()
        .map(|permission| (permission.capability.as_str(), permission.resource.as_str()))
        .collect();
    let actual: BTreeSet<(&str, &str)> = recipe
        .plan()
        .actions
        .iter()
        .map(|action| {
            (
                action.permission.capability.as_str(),
                action.permission.resource.as_str(),
            )
        })
        .collect();
    declared == actual && actual.len() == recipe.plan().actions.len()
}

fn read_capped(path: &Path, cap: usize) -> Result<String, RecipeLibraryError> {
    let bytes = fs::read(path).map_err(|error| RecipeLibraryError::Io(error.to_string()))?;
    if bytes.len() > cap {
        return Err(RecipeLibraryError::InvalidManifest(format!(
            "{} exceeds {cap} bytes",
            path.display()
        )));
    }
    String::from_utf8(bytes).map_err(|error| RecipeLibraryError::Io(error.to_string()))
}
