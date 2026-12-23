//! Picking Echo's model by name, once a cloud engine is chosen.

use crate::Store;
use settings::{
    cloud_models, default_cloud_model, find_cloud_model, model_for_engine, ApplyReport,
    SettingsError, ECHO_BIG_ENGINE, ECHO_BIG_MODEL, ECHO_ENGINE, ECHO_MODEL,
};

/// The setting that says which engine the model of `key` is for.
fn engine_key(key: &str) -> Option<&'static str> {
    match key {
        ECHO_MODEL => Some(ECHO_ENGINE),
        ECHO_BIG_MODEL => Some(ECHO_BIG_ENGINE),
        _ => None,
    }
}

fn text(store: &mut Store, key: &str) -> Result<String, SettingsError> {
    Ok(store.get(key)?.as_str().unwrap_or_default().to_owned())
}

/// The engine, and the model it would really use, for a model setting.
fn now(store: &mut Store, key: &str) -> Option<(String, String)> {
    let engine = text(store, engine_key(key)?).ok()?;
    let model = model_for_engine(&engine, &text(store, key).ok()?);
    Some((engine, model))
}

/// The names to pick from. Empty when the model's name has to be typed.
pub fn model_names(store: &mut Store, key: &str) -> Vec<&'static str> {
    let engine = engine_key(key).and_then(|engine| text(store, engine).ok());
    let models = cloud_models(engine.as_deref().unwrap_or_default());
    models.iter().map(|model| model.name).collect()
}

/// "Sonnet", as the window shows it. `None` for any setting or engine without
/// a list.
pub fn model_name(store: &mut Store, key: &str) -> Option<String> {
    let (engine, model) = now(store, key)?;
    if cloud_models(&engine).is_empty() {
        return None;
    }
    let known = match model.as_str() {
        "" => default_cloud_model(&engine),
        id => find_cloud_model(id),
    };
    Some(match known {
        Some(known) => known.name.into(),
        None if model.is_empty() => "Codex's own choice".into(),
        None => model,
    })
}

/// Saves a model that was typed: a name from the list, or any other id.
pub fn pick_model(store: &mut Store, key: &str, typed: &str) -> Result<ApplyReport, SettingsError> {
    let own = engine_key(key).map(|engine| text(store, engine));
    let model = match own.transpose()? {
        Some(engine) => model_for_engine(&engine, typed),
        None => typed.trim().into(),
    };
    store.set(key, model.into(), Default::default())
}

/// The next model of the list, then the first again.
pub fn next_model(store: &mut Store, key: &str) -> Result<ApplyReport, SettingsError> {
    let (engine, model) = now(store, key).unwrap_or_default();
    let models = cloud_models(&engine);
    let model = match model.as_str() {
        "" => default_cloud_model(&engine).map_or(String::new(), |model| model.id.into()),
        _ => model,
    };
    let at = models.iter().position(|known| known.id == model);
    let next = at.map_or(0, |at| (at + 1) % models.len());
    let id = models.get(next).map_or(model.as_str(), |known| known.id);
    store.set(key, id.into(), Default::default())
}
