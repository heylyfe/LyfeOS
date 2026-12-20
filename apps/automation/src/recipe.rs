use crate::{Plan, MAX_TEXT_LENGTH};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const RECIPE_FORMAT: &str = "automation-recipe";
pub const RECIPE_VERSION: u32 = 1;
pub const MAX_RECIPE_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLabel {
    Low,
    Medium,
    High,
}

impl RiskLabel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecipeError {
    TooLarge,
    InvalidJson(String),
    InvalidFormat,
    UnsupportedVersion(u32),
    InvalidDescription,
}

impl fmt::Display for RecipeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(formatter, "Recipe exceeds {MAX_RECIPE_BYTES} bytes"),
            Self::InvalidJson(message) => write!(formatter, "Invalid recipe JSON: {message}"),
            Self::InvalidFormat => write!(formatter, "Recipe format must be {RECIPE_FORMAT}"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "Unsupported recipe version: {version}")
            }
            Self::InvalidDescription => write!(
                formatter,
                "Recipe description must be non-empty and at most {MAX_TEXT_LENGTH} characters"
            ),
        }
    }
}

impl std::error::Error for RecipeError {}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    format: String,
    version: u32,
    description: String,
    plan: Plan,
}

impl Recipe {
    pub fn new(plan: Plan, description: impl Into<String>) -> Result<Self, RecipeError> {
        let recipe = Self {
            format: RECIPE_FORMAT.to_owned(),
            version: RECIPE_VERSION,
            description: description.into(),
            plan,
        };
        recipe.validate()?;
        Ok(recipe)
    }

    pub fn from_json(json: &str) -> Result<Self, RecipeError> {
        if json.len() > MAX_RECIPE_BYTES {
            return Err(RecipeError::TooLarge);
        }
        let recipe: Self = serde_json::from_str(json)
            .map_err(|error| RecipeError::InvalidJson(error.to_string()))?;
        recipe.validate()?;
        Ok(recipe)
    }

    pub fn to_json_pretty(&self) -> Result<String, RecipeError> {
        self.validate()?;
        serde_json::to_string_pretty(self)
            .map_err(|error| RecipeError::InvalidJson(error.to_string()))
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>, RecipeError> {
        self.validate()?;
        serde_json::to_vec(self).map_err(|error| RecipeError::InvalidJson(error.to_string()))
    }

    pub fn format(&self) -> &str {
        &self.format
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn into_plan(self) -> Plan {
        self.plan
    }

    fn validate(&self) -> Result<(), RecipeError> {
        if self.format != RECIPE_FORMAT {
            return Err(RecipeError::InvalidFormat);
        }
        if self.version != RECIPE_VERSION {
            return Err(RecipeError::UnsupportedVersion(self.version));
        }
        if self.description.trim().is_empty() || self.description.chars().count() > MAX_TEXT_LENGTH
        {
            return Err(RecipeError::InvalidDescription);
        }
        Ok(())
    }
}
