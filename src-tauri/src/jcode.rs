use crate::{
    agent_providers::{api_key_name, Provider},
    i18n::tr,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Default, serde::Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Providers {
    pub(crate) providers: Vec<Provider>,
    pub(crate) default_provider: String,
    pub(crate) default_model: String,
}

pub(crate) struct Runtime {
    _home: tempfile::TempDir,
    pub(crate) provider: Provider,
}

#[derive(Serialize)]
struct Config<'a> {
    providers: BTreeMap<&'a str, NamedProvider<'a>>,
}

#[derive(Serialize)]
struct NamedProvider<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    base_url: &'a str,
    auth: &'static str,
    api_key_env: Option<String>,
    requires_api_key: bool,
    default_model: &'a str,
    models: Vec<Model<'a>>,
}

#[derive(Serialize)]
struct Model<'a> {
    id: &'a str,
}

impl Providers {
    fn selected(&self) -> Option<&Provider> {
        let matches_model = |provider: &&Provider| {
            self.default_model.is_empty() || provider.models.contains(&self.default_model)
        };
        self.providers
            .iter()
            .filter(matches_model)
            .find(|provider| provider.id == self.default_provider)
            .or_else(|| self.providers.iter().find(matches_model))
    }

    /// Jcode ACP can change the model within an endpoint, but does not reliably
    /// change endpoints with the model ID. Pin the provider for the whole session.
    pub(crate) fn prepare(
        &self,
        command: &str,
        env: &mut HashMap<String, String>,
    ) -> Result<(String, Option<Runtime>), String> {
        let Some(provider) = self.selected() else {
            return Ok((command.to_owned(), None));
        };
        let invalid = || {
            tr(
                "Konfigurasi provider Jcode tidak valid.",
                "The Jcode provider configuration is invalid.",
            )
            .to_string()
        };
        if !provider
            .id
            .as_bytes()
            .first()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            || !provider
                .id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err(invalid());
        }
        let default_model = if self.default_model.is_empty() {
            provider.models.first().ok_or_else(invalid)?
        } else {
            &self.default_model
        };
        let key = api_key_name("JCODE", &provider.id);
        let has_key = env.get(&key).is_some_and(|value| !value.is_empty());
        let config = toml::to_string(&Config {
            providers: BTreeMap::from([(
                provider.id.as_str(),
                NamedProvider {
                    kind: "openai-compatible",
                    base_url: &provider.base_url,
                    auth: if has_key { "bearer" } else { "none" },
                    api_key_env: has_key.then_some(key),
                    requires_api_key: has_key,
                    default_model,
                    models: provider.models.iter().map(|id| Model { id }).collect(),
                },
            )]),
        })
        .map_err(|e| e.to_string())?;
        let home = tempfile::Builder::new()
            .prefix("vanta-jc-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        crate::platform::write_private(&home.path().join("config.toml"), &config)
            .map_err(|e| e.to_string())?;
        let path = home.path().to_string_lossy().into_owned();
        env.insert("JCODE_HOME".into(), path.clone());
        env.insert("JCODE_RUNTIME_DIR".into(), path);
        env.insert(
            "JCODE_SOCKET".into(),
            home.path()
                .join("jcode.sock")
                .to_string_lossy()
                .into_owned(),
        );
        Ok((
            format!("{command} --provider-profile {}", provider.id),
            Some(Runtime {
                _home: home,
                provider: provider.clone(),
            }),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_model_ids_use_the_selected_provider_and_isolate_the_endpoint() {
        let providers = Providers {
            providers: ["first", "second"]
                .map(|id| Provider {
                    id: id.into(),
                    base_url: format!("http://localhost/{id}/v1"),
                    models: vec!["vendor/other".into(), "vendor/shared".into()],
                })
                .into(),
            default_provider: "second".into(),
            default_model: "vendor/shared".into(),
        };
        let mut env = HashMap::from([("VANTA_JCODE_KEY_SECOND".into(), "test-secret".into())]);
        let (command, runtime) = providers.prepare("jcode acp", &mut env).unwrap();
        assert_eq!(command, "jcode acp --provider-profile second");
        assert_eq!(runtime.as_ref().unwrap().provider.id, "second");
        let home = std::path::Path::new(&env["JCODE_HOME"]);
        let config = std::fs::read_to_string(home.join("config.toml")).unwrap();
        assert!(!config.contains("test-secret"));
        let config: toml::Value = toml::from_str(&config).unwrap();
        let named = config["providers"].as_table().unwrap();
        assert_eq!(named.len(), 1);
        assert_eq!(
            named["second"]["default_model"].as_str(),
            Some("vendor/shared")
        );
        assert_eq!(
            named["second"]["api_key_env"].as_str(),
            Some("VANTA_JCODE_KEY_SECOND")
        );
        drop(runtime);
        assert!(!home.exists());

        let built_in = Providers {
            default_model: "builtin".into(),
            ..providers
        };
        let mut env = HashMap::new();
        let (command, runtime) = built_in.prepare("jcode acp", &mut env).unwrap();
        assert_eq!(command, "jcode acp");
        assert!(runtime.is_none());
        assert!(env.is_empty());
    }
}
