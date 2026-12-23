//! The local AI engines Echo can talk to, and the choice between a small,
//! quick model and a bigger one for long requests.
//!
//! Every engine is a separate program that serves OpenAI's chat format on
//! this computer. Echo never starts, downloads or installs one.

use crate::{PlanContext, Planner, PlannerCancellation};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

/// Makes llama.cpp write nothing but command lines Echo understands.
const GRAMMAR: &str = include_str!("echo.gbnf");

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Engine {
    #[default]
    #[serde(rename = "llama.cpp")]
    LlamaCpp,
    #[serde(rename = "unsloth")]
    Unsloth,
    #[serde(rename = "strata")]
    Strata,
    #[serde(rename = "radiance")]
    Radiance,
    #[serde(rename = "other")]
    Other,
}

impl Engine {
    pub fn parse(name: &str) -> Result<Self, String> {
        serde_json::from_value(json!(name)).map_err(|_| {
            format!("unknown engine {name:?}: use llama.cpp, unsloth, strata, radiance or other")
        })
    }

    /// Where the engine listens unless it was told otherwise.
    pub(crate) fn default_url(self) -> Option<&'static str> {
        match self {
            Self::LlamaCpp | Self::Strata => Some("http://127.0.0.1:8080"),
            Self::Unsloth => Some("http://127.0.0.1:8888"),
            Self::Radiance => Some("http://127.0.0.1:8000"),
            Self::Other => None,
        }
    }

    /// The model name to send when none was chosen, if the engine has one that
    /// means "whatever is loaded".
    pub(crate) fn default_model(self) -> Option<&'static str> {
        match self {
            Self::LlamaCpp => Some(crate::planner::DEFAULT_LLAMA_MODEL),
            Self::Unsloth => Some("default"),
            _ => None,
        }
    }

    /// The engine's own variable for its key. Keys are never read from a file.
    fn key_variable(self) -> &'static str {
        match self {
            Self::LlamaCpp => "LLAMA_API_KEY",
            Self::Unsloth => "UNSLOTH_STUDIO_AUTH_TOKEN",
            Self::Strata => "STRATA_API_KEY",
            Self::Radiance => "RADIANCE_API_KEY",
            Self::Other => "ECHO_ENGINE_KEY",
        }
    }

    pub(crate) fn api_key(self) -> Result<Option<String>, String> {
        let name = self.key_variable();
        match std::env::var(name) {
            Ok(key) if key.is_empty() => Ok(None),
            Ok(key) if key.trim() == key && !key.chars().any(char::is_control) => Ok(Some(key)),
            Ok(_) | Err(std::env::VarError::NotUnicode(_)) => {
                Err(format!("{name} must be a single-line value"))
            }
            Err(std::env::VarError::NotPresent) => Ok(None),
        }
    }

    /// Request fields only this engine knows. Thinking is off: it is slow, and
    /// Echo needs commands.
    pub(crate) fn extras(self) -> Value {
        match self {
            Self::LlamaCpp => json!({
                "cache_prompt": true,
                "grammar": GRAMMAR,
                "chat_template_kwargs": {"enable_thinking": false},
            }),
            Self::Unsloth => json!({"enable_thinking": false}),
            Self::Strata | Self::Radiance | Self::Other => {
                json!({"chat_template_kwargs": {"enable_thinking": false}})
            }
        }
    }

    /// Only the grammar guarantees that a reply holds commands and no thoughts,
    /// so only then may lines run while the model is still writing.
    pub(crate) fn runs_while_writing(self) -> bool {
        self == Self::LlamaCpp
    }

    /// Asks the engine to free the model's memory. Engines without such a
    /// request ignore it or answer with an error, which changes nothing.
    pub(crate) fn unload(self, endpoint: &str, model: &str, key: Option<&str>) {
        let path = match self {
            Self::LlamaCpp => "/models/unload",
            Self::Strata => "/model/unload",
            Self::Unsloth | Self::Radiance | Self::Other => return,
        };
        let Some(base) = endpoint.strip_suffix("/v1/chat/completions") else {
            return;
        };
        let mut request = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(5))
            .build()
            .post(&format!("{base}{path}"));
        if let Some(key) = key {
            request = request.set("Authorization", &format!("Bearer {key}"));
        }
        let body = json!({"model": model});
        // The task is over; nobody should wait for this.
        std::thread::spawn(move || {
            let _ = request.send_json(body);
        });
    }
}

/// True for a request that needs planning: a long one, or several steps.
pub fn needs_big_model(task: &str) -> bool {
    let task = format!(
        " {} ",
        crate::uia::normalize(task).replace([',', '.', ';'], " ")
    );
    let words = task.split_whitespace().count();
    let has = |any: &[&str]| any.iter().any(|word| task.contains(word));
    words >= 14
        || (words >= 5
            && has(&[
                " then ",
                " after that ",
                " puis ",
                " ensuite ",
                " après ça ",
            ]))
        || (words >= 8 && has(&[" and ", " et "]))
}

/// Short requests go to the small model; long ones to the big one, which is
/// unloaded when the task ends, so it never stays loaded into a game.
pub(crate) struct TwoModels {
    small: Box<dyn Planner>,
    big: Box<dyn Planner>,
    big_ran: bool,
}

impl TwoModels {
    pub(crate) fn new(small: Box<dyn Planner>, big: Box<dyn Planner>) -> Self {
        Self {
            small,
            big,
            big_ran: false,
        }
    }
}

impl Planner for TwoModels {
    fn plan(&mut self, task: &str) -> Result<String, String> {
        self.plan_with_context(task, &PlanContext::default())
    }

    fn plan_with_context(&mut self, task: &str, context: &PlanContext) -> Result<String, String> {
        self.plan_stream_with_context(task, context, &PlannerCancellation::new(), &mut |_| Ok(()))
    }

    fn plan_stream_with_context(
        &mut self,
        task: &str,
        context: &PlanContext,
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        if needs_big_model(task) {
            self.big_ran = true;
            let mut started = false;
            let result = self
                .big
                .plan_stream_with_context(task, context, cancel, &mut |chunk| {
                    started = true;
                    on_chunk(chunk)
                });
            match result {
                // Not running or too slow: the small model is better than nothing.
                Err(error) if !started && !cancel.is_cancelled() => {
                    eprintln!("the big model did not answer ({error}); using the small one");
                }
                result => return result,
            }
        }
        self.small
            .plan_stream_with_context(task, context, cancel, on_chunk)
    }

    fn finished(&mut self) {
        if std::mem::take(&mut self.big_ran) {
            self.big.finished();
        }
        // The small one stays loaded, that is what makes it quick.
    }
}

impl Drop for TwoModels {
    fn drop(&mut self) {
        self.finished();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_long_or_many_step_requests_need_the_big_model() {
        for task in [
            "open Spotify",
            "click the blue button",
            "search for cats and dogs",
            "ferme cette page",
            "write hello in the search box",
        ] {
            assert!(!needs_big_model(task), "{task}");
        }
        for task in [
            "open Notepad, then write my list",
            "find the invoice from Bob and put its total in my sheet",
            "ouvre Obsidian puis crée une note",
            "look through these settings for anything that slows down my games when I play online",
        ] {
            assert!(needs_big_model(task), "{task}");
        }
    }
}
