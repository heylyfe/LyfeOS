//! Picking Echo's model by name, once a cloud engine is chosen.

use crate::Store;
use settings::{
    cloud_models, default_cloud_model, find_cloud_model, model_for_engine, SettingValue,
    ECHO_BIG_ENGINE, ECHO_BIG_MODEL, ECHO_ENGINE, ECHO_MODEL,
};

/// "Sonnet" for a model that is on a list, whatever service has it.
pub fn model_name(key: &str, id: &str) -> Option<&'static str> {
    let known = matches!(key, ECHO_MODEL | ECHO_BIG_MODEL);
    known.then(|| find_cloud_model(id))?.map(|model| model.name)
}

/// The models to pick from and the one Echo would use now. `None` for any
/// other setting, and for an engine whose model has to be typed.
pub fn models(store: &mut Store, key: &str) -> Option<(Vec<(String, SettingValue)>, SettingValue)> {
    let engine = match key {
        ECHO_MODEL => ECHO_ENGINE,
        ECHO_BIG_MODEL => ECHO_BIG_ENGINE,
        _ => return None,
    };
    let engine = store.get(engine).ok()?.as_str()?.to_owned();
    let mut choices: Vec<(String, SettingValue)> = cloud_models(&engine)
        .iter()
        .map(|model| (model.name.into(), model.id.into()))
        .collect();
    if choices.is_empty() {
        return None;
    }
    let default = default_cloud_model(&engine);
    if default.is_none() {
        choices.insert(0, ("Codex decides".into(), "".into()));
    }
    let mut now = model_for_engine(&engine, store.get(key).ok()?.as_str()?);
    if let (true, Some(default)) = (now.is_empty(), default) {
        now = default.id.into();
    }
    // Typed before, for a model that is on no list.
    if !choices.iter().any(|(_, id)| id.as_str() == Some(&now)) {
        choices.push((now.clone(), now.clone().into()));
    }
    Some((choices, now.into()))
}
