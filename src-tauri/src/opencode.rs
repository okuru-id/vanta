use crate::{agent_providers::{api_key_name, Provider}, i18n::tr};
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) fn apply_providers(
    env: &mut HashMap<String, String>,
    providers: &[Provider],
) -> Result<(), String> {
    if providers.is_empty() {
        return Ok(());
    }
    let content = "OPENCODE_CONFIG_CONTENT";
    let existing = env
        .get(content)
        .cloned()
        .or_else(|| std::env::var(content).ok());
    let invalid_config = || {
        tr(
            "OPENCODE_CONFIG_CONTENT harus berupa objek JSON untuk menambahkan provider.",
            "OPENCODE_CONFIG_CONTENT must be a JSON object to add providers.",
        )
        .to_string()
    };
    let mut config = match existing.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => serde_json::from_str::<Value>(raw).map_err(|_| invalid_config())?,
        None => json!({}),
    };
    let configured = config
        .as_object_mut()
        .ok_or_else(invalid_config)?
        .entry("provider")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(invalid_config)?;

    for provider in providers {
        let key = api_key_name("OPENCODE", &provider.id);
        let mut options = json!({ "baseURL": provider.base_url });
        if env.get(&key).is_some_and(|key| !key.is_empty()) {
            options["apiKey"] = Value::String(format!("{{env:{key}}}"));
        }
        let models = provider
            .models
            .iter()
            .map(|id| (id.clone(), json!({ "name": id })))
            .collect::<serde_json::Map<_, _>>();
        // The legacy provider schema is accepted by both OpenCode v1 and v2.
        configured.insert(
            provider.id.clone(),
            json!({
                "name": provider.id,
                "npm": "@ai-sdk/openai-compatible",
                "options": options,
                "models": models,
            }),
        );
    }
    env.insert(content.into(), config.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_config_keeps_existing_settings_and_references_vault_key() {
        let mut env = HashMap::from([
            (
                "OPENCODE_CONFIG_CONTENT".into(),
                r#"{"model":"openai/default","provider":{"other":{"name":"Other"}}}"#.into(),
            ),
            ("VANTA_OPENCODE_KEY_MY_PROXY".into(), "test-secret".into()),
        ]);
        let providers = [
            Provider {
                id: "my-proxy".into(),
                base_url: "https://example.com/v1".into(),
                models: vec!["vendor/model".into(), "second".into()],
            },
            Provider {
                id: "local".into(),
                base_url: "http://localhost:11434/v1".into(),
                models: vec!["local-model".into()],
            },
        ];
        apply_providers(&mut env, &providers).unwrap();
        let raw = &env["OPENCODE_CONFIG_CONTENT"];
        let config: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(config["model"], "openai/default");
        assert_eq!(config["provider"]["other"]["name"], "Other");
        assert_eq!(
            config["provider"]["my-proxy"]["options"]["apiKey"],
            "{env:VANTA_OPENCODE_KEY_MY_PROXY}"
        );
        assert_eq!(
            config["provider"]["my-proxy"]["models"]["vendor/model"]["name"],
            "vendor/model"
        );
        assert!(config["provider"]["local"]["options"]
            .get("apiKey")
            .is_none());
        assert!(!raw.contains("test-secret"));
    }

}
