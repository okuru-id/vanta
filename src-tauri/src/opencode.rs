use crate::{
    agent_providers::{api_key_name, Provider},
    agent_versions::{
        fetch_pi_models_http, mask_pi_comments, parse_pi_base_url, parse_positive_u64, run_output,
        sanitize_pi_input_modalities, sanitize_pi_input_slice, shell_env_var,
        validate_pi_model_details, validate_pi_models, PiFetchedModel, PiModelDetails,
    },
    i18n::tr,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeProviderConfig {
    config_path: PathBuf,
    providers: HashMap<String, OpenCodeConfiguredProvider>,
    #[serde(skip_serializing_if = "Option::is_none")]
    discovered_providers: Option<HashMap<String, OpenCodeDiscoveredProvider>>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeDiscoveredProvider {
    models: Vec<String>,
    auth_stored: bool,
    auth_type: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenCodeConfiguredProvider {
    name: Option<String>,
    npm: Option<String>,
    base_url: Option<String>,
    models: Vec<String>,
    model_details: HashMap<String, PiModelDetails>,
    has_api_key: bool,
    api_key_env: Option<String>,
    auth: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeNewProvider {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    npm: Option<String>,
    base_url: String,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    model_details: HashMap<String, PiModelDetails>,
    auth: OpenCodeProviderAuth,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeUpdateProvider {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    npm: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    model_details: Option<HashMap<String, PiModelDetails>>,
    auth: OpenCodeUpdateProviderAuth,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum OpenCodeProviderAuth {
    Profile,
    OpencodeAuth,
    None,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum OpenCodeUpdateProviderAuth {
    Profile,
    OpencodeAuth,
    None,
    Keep,
}

static OPENCODE_CONFIG_LOCK: Mutex<()> = Mutex::new(());

fn unavailable() -> String {
    tr(
        "Konfigurasi OpenCode tidak tersedia.",
        "OpenCode configuration is unavailable.",
    )
    .into()
}

fn invalid_opencode_config() -> String {
    tr(
        "Konfigurasi opencode.json tidak valid.",
        "OpenCode configuration (opencode.json) is invalid.",
    )
    .into()
}

fn opencode_provider_exists() -> String {
    tr(
        "ID sudah digunakan oleh provider OpenCode lain. Pilih ID lain.",
        "Another OpenCode provider already uses this ID. Choose another ID.",
    )
    .into()
}

fn opencode_provider_not_found() -> String {
    tr(
        "Provider OpenCode tidak ditemukan di opencode.json.",
        "OpenCode provider was not found in opencode.json.",
    )
    .into()
}

fn expand_path(cwd: &Path, home: &Path, raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        return home.join(rest);
    }
    cwd.join(trimmed)
}

fn pick_config_file_in_dir(dir: &Path) -> PathBuf {
    let json_path = dir.join("opencode.json");
    if json_path.exists() {
        return json_path;
    }
    let jsonc_path = dir.join("opencode.jsonc");
    if jsonc_path.exists() {
        return jsonc_path;
    }
    json_path
}

async fn resolve_opencode_config_path(
    cwd: &str,
    config_path: Option<String>,
    config_dir: Option<String>,
    xdg_config_home: Option<String>,
) -> Result<PathBuf, String> {
    let cwd_path = PathBuf::from(crate::acp::workdir(cwd)?);
    let home = dirs::home_dir().ok_or_else(unavailable)?;

    let explicit_file = match config_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => Some(p.to_owned()),
        None => shell_env_var(&cwd_path, "OPENCODE_CONFIG").await,
    };
    if let Some(path) = explicit_file {
        return Ok(expand_path(&cwd_path, &home, &path));
    }

    let explicit_dir = match config_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => Some(d.to_owned()),
        None => shell_env_var(&cwd_path, "OPENCODE_CONFIG_DIR").await,
    };
    if let Some(dir) = explicit_dir {
        return Ok(pick_config_file_in_dir(&expand_path(&cwd_path, &home, &dir)));
    }

    let xdg = match xdg_config_home.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(x) => Some(x.to_owned()),
        None => shell_env_var(&cwd_path, "XDG_CONFIG_HOME").await,
    };
    let dir = match xdg {
        Some(x) => expand_path(&cwd_path, &home, &x).join("opencode"),
        None => home.join(".config").join("opencode"),
    };
    Ok(pick_config_file_in_dir(&dir))
}

fn opencode_env_var_name(key: &str) -> Option<String> {
    static ENV_NAME: OnceLock<regex::Regex> = OnceLock::new();
    let env_name = ENV_NAME.get_or_init(|| regex::Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap());
    let candidate = key
        .strip_prefix("{env:")
        .and_then(|rest| rest.strip_suffix('}'))
        .or_else(|| key.strip_prefix("${").and_then(|rest| rest.strip_suffix('}')))
        .or_else(|| key.strip_prefix('$'));
    candidate
        .filter(|name| env_name.is_match(name))
        .map(str::to_owned)
}

fn opencode_default_env_placeholder(id: &str) -> String {
    let suffix: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{{env:VANTA_OPENCODE_KEY_{suffix}}}")
}

/// Mask JSONC comments and trailing commas with spaces of identical byte length so
/// `serde_json::value::RawValue` offsets map 1:1 back to the original source string.
fn mask_jsonc(content: &str) -> String {
    let comment_masked = mask_pi_comments(content);
    let mut bytes = comment_masked.into_owned().into_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_string = false;
    while i < len {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b',' {
            let mut j = i + 1;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && matches!(bytes[j], b'}' | b']') {
                bytes[i] = b' ';
            }
        }
        i += 1;
    }
    String::from_utf8(bytes).unwrap_or_else(|_| content.to_owned())
}

fn parse_provider_map(
    map: &serde_json::Map<String, Value>,
    out: &mut HashMap<String, OpenCodeConfiguredProvider>,
) {
    for (id, config) in map {
        let name = config
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let npm = config
            .get("npm")
            .or_else(|| config.get("package"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let options = config
            .get("options")
            .and_then(Value::as_object)
            .or_else(|| config.get("settings").and_then(Value::as_object));
        let base_url = options
            .and_then(|o| o.get("baseURL").or_else(|| o.get("baseUrl")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let key = options
            .and_then(|o| o.get("apiKey"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let api_key_env = key.and_then(opencode_env_var_name);
        let auth = match key {
            Some("vanta-no-auth") => "none",
            Some(_) if api_key_env.is_some() => "profile",
            None => "opencodeAuth",
            Some(_) => "custom",
        }
        .to_owned();

        let mut models = Vec::new();
        let mut model_details = HashMap::new();
        if let Some(models_obj) = config.get("models").and_then(Value::as_object) {
            for (model_id, model_val) in models_obj {
                models.push(model_id.clone());
                let details = PiModelDetails {
                    name: model_val
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && *s != model_id)
                        .map(str::to_owned),
                    context_window: model_val
                        .get("limit")
                        .and_then(|l| l.get("context"))
                        .and_then(parse_positive_u64)
                        .or_else(|| model_val.get("contextWindow").and_then(parse_positive_u64)),
                    max_tokens: model_val
                        .get("limit")
                        .and_then(|l| l.get("output"))
                        .and_then(parse_positive_u64)
                        .or_else(|| model_val.get("maxTokens").and_then(parse_positive_u64)),
                    reasoning: model_val.get("reasoning").and_then(Value::as_bool),
                    input: sanitize_pi_input_modalities(
                        model_val
                            .get("modalities")
                            .and_then(|m| m.get("input"))
                            .or_else(|| model_val.get("input")),
                    ),
                };
                if !details.is_empty() {
                    model_details.insert(model_id.clone(), details);
                }
            }
        }
        out.insert(
            id.clone(),
            OpenCodeConfiguredProvider {
                name,
                npm,
                base_url,
                models,
                model_details,
                has_api_key: key.is_some(),
                api_key_env,
                auth,
            },
        );
    }
}

fn parse_opencode_providers(
    content: &str,
) -> serde_json::Result<HashMap<String, OpenCodeConfiguredProvider>> {
    let stripped = mask_jsonc(content.trim_start_matches('\u{feff}'));
    let data: Value = serde_json::from_str(&stripped)?;
    let mut out = HashMap::new();
    if let Some(map) = data.get("providers").and_then(Value::as_object) {
        parse_provider_map(map, &mut out);
    }
    if let Some(map) = data.get("provider").and_then(Value::as_object) {
        parse_provider_map(map, &mut out);
    }
    Ok(out)
}

fn apply_opencode_model_details(
    model_obj: &mut serde_json::Map<String, Value>,
    model_id: &str,
    details: Option<&PiModelDetails>,
    sync_limits: bool,
) {
    if let Some(d) = details {
        if let Some(name) = d.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            model_obj.insert("name".into(), Value::String(name.to_owned()));
        } else if !model_obj.contains_key("name") {
            model_obj.insert("name".into(), Value::String(model_id.to_owned()));
        }
        let mut limit = model_obj
            .get("limit")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        match d.context_window {
            Some(cw) if cw > 0 => {
                limit.insert("context".into(), Value::from(cw));
            }
            None if sync_limits => {
                limit.remove("context");
            }
            _ => {}
        }
        match d.max_tokens {
            Some(mt) if mt > 0 => {
                limit.insert("output".into(), Value::from(mt));
            }
            None if sync_limits => {
                limit.remove("output");
            }
            _ => {}
        }
        if limit.is_empty() {
            if sync_limits {
                model_obj.remove("limit");
            }
        } else {
            model_obj.insert("limit".into(), Value::Object(limit));
        }
        if let Some(reasoning) = d.reasoning {
            model_obj.insert("reasoning".into(), Value::Bool(reasoning));
        }
        if let Some(input) = d.input.as_deref().and_then(sanitize_pi_input_slice) {
            let mut modalities = model_obj
                .get("modalities")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            modalities.insert("input".into(), json!(input));
            modalities
                .entry("output".to_owned())
                .or_insert_with(|| json!(["text"]));
            model_obj.insert("modalities".into(), Value::Object(modalities));
        }
    } else {
        if !model_obj.contains_key("name") {
            model_obj.insert("name".into(), Value::String(model_id.to_owned()));
        }
        if sync_limits {
            if let Some(limit) = model_obj.get_mut("limit").and_then(Value::as_object_mut) {
                limit.remove("context");
                limit.remove("output");
                if limit.is_empty() {
                    model_obj.remove("limit");
                }
            }
        }
    }
}

fn build_opencode_model_value(model_id: &str, details: Option<&PiModelDetails>) -> Value {
    let mut obj = serde_json::Map::new();
    apply_opencode_model_details(&mut obj, model_id, details, false);
    Value::Object(obj)
}

fn validate_npm_package(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(tr(
            "Paket SDK provider tidak valid.",
            "The provider SDK package is invalid.",
        )
        .into());
    }
    Ok(trimmed.to_owned())
}

fn npm_to_fetch_api(npm: Option<&str>) -> Option<&'static str> {
    match npm.map(str::trim) {
        Some("@ai-sdk/anthropic") => Some("anthropic-messages"),
        Some("@ai-sdk/google") | Some("@ai-sdk/google-vertex") => Some("google-generative-ai"),
        _ => Some("openai-completions"),
    }
}

/// Insert one provider entry without reformatting the rest of opencode.json or removing comments.
fn insert_opencode_provider(content: &mut String, id: &str, config: Value) -> Result<(), String> {
    use serde_json::value::RawValue;
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let masked = mask_jsonc(body);
    let root: &RawValue = serde_json::from_str(&masked).map_err(|_| invalid_opencode_config())?;
    let fields: HashMap<String, &RawValue> =
        serde_json::from_str(root.get()).map_err(|_| invalid_opencode_config())?;

    // Check duplicates across both "provider" and "providers" if present.
    for section in ["provider", "providers"] {
        if let Some(raw_map) = fields.get(section) {
            let entries: HashMap<String, &RawValue> =
                serde_json::from_str(raw_map.get()).map_err(|_| invalid_opencode_config())?;
            if entries.contains_key(id) {
                return Err(opencode_provider_exists());
            }
        }
    }

    let (object, comma, entry) = match fields.get("provider") {
        Some(providers) => {
            let entries: HashMap<String, &RawValue> =
                serde_json::from_str(providers.get()).map_err(|_| invalid_opencode_config())?;
            (
                providers.get(),
                !entries.is_empty(),
                format!("{}: {config}", json!(id)),
            )
        }
        None => (
            root.get(),
            !fields.is_empty(),
            format!("\"provider\": {}", json!({ id: config })),
        ),
    };
    let offset = content.len() - body.len() + (object.as_ptr() as usize - masked.as_ptr() as usize) + 1;
    let comma = if comma { "," } else { "" };
    content.insert_str(offset, &format!("\n  {entry}{comma}\n"));
    Ok(())
}

/// Update one provider entry in-place without reformatting the rest of opencode.json or removing comments.
fn replace_opencode_provider(
    content: &mut String,
    update: &OpenCodeUpdateProvider,
) -> Result<(), String> {
    use serde_json::value::RawValue;
    let id = update.id.trim();
    if id.is_empty() {
        return Err(opencode_provider_not_found());
    }
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let bom_len = content.len() - body.len();
    let masked = mask_jsonc(body);
    let root: &RawValue = serde_json::from_str(&masked).map_err(|_| invalid_opencode_config())?;
    let fields: HashMap<String, &RawValue> =
        serde_json::from_str(root.get()).map_err(|_| invalid_opencode_config())?;

    let mut found: Option<&RawValue> = None;
    for section in ["provider", "providers"] {
        if let Some(raw_map) = fields.get(section) {
            let entries: HashMap<String, &RawValue> =
                serde_json::from_str(raw_map.get()).map_err(|_| invalid_opencode_config())?;
            if let Some(existing) = entries.get(id) {
                found = Some(existing);
                break;
            }
        }
    }
    let existing = found.ok_or_else(opencode_provider_not_found)?;
    let mut obj = match serde_json::from_str::<Value>(existing.get())
        .map_err(|_| invalid_opencode_config())?
    {
        Value::Object(map) => map,
        _ => return Err(invalid_opencode_config()),
    };

    if let Some(name) = update.name.as_deref().map(str::trim) {
        if name.is_empty() {
            obj.remove("name");
        } else {
            obj.insert("name".into(), Value::String(name.to_owned()));
        }
    }

    let pkg_key = if obj.contains_key("package") && !obj.contains_key("npm") {
        "package"
    } else {
        "npm"
    };
    if let Some(npm) = update.npm.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        obj.insert(pkg_key.into(), Value::String(validate_npm_package(npm)?));
    }

    let opts_key = if obj.contains_key("settings") && !obj.contains_key("options") {
        "settings"
    } else {
        "options"
    };
    let mut options = obj
        .get(opts_key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let had_base_url = options
        .get("baseURL")
        .or_else(|| options.get("baseUrl"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    match update.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            options.remove("baseUrl");
            options.insert("baseURL".into(), Value::String(parse_pi_base_url(raw)?));
        }
        None if had_base_url => {
            return Err(tr(
                "URL dasar provider tidak valid.",
                "The provider base URL is invalid.",
            )
            .into());
        }
        None => {}
    }

    match update.auth {
        OpenCodeUpdateProviderAuth::Keep => {}
        OpenCodeUpdateProviderAuth::Profile => {
            let keep_env = options
                .get("apiKey")
                .and_then(Value::as_str)
                .is_some_and(|key| opencode_env_var_name(key).is_some());
            if !keep_env {
                options.insert(
                    "apiKey".into(),
                    Value::String(opencode_default_env_placeholder(id)),
                );
            }
        }
        OpenCodeUpdateProviderAuth::None => {
            options.insert("apiKey".into(), Value::String("vanta-no-auth".into()));
        }
        OpenCodeUpdateProviderAuth::OpencodeAuth => {
            options.remove("apiKey");
        }
    }

    if options.is_empty() {
        obj.remove(opts_key);
    } else {
        obj.insert(opts_key.into(), Value::Object(options));
    }

    validate_pi_models(&update.models, true)?;
    if let Some(details) = update.model_details.as_ref() {
        validate_pi_model_details(details)?;
    }
    if update.models.is_empty() {
        obj.remove("models");
    } else {
        let mut existing_models: HashMap<String, Value> = obj
            .get("models")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut next_models = serde_json::Map::new();
        for model_id in &update.models {
            let mut value = existing_models
                .remove(model_id)
                .unwrap_or_else(|| json!({ "name": model_id }));
            if !value.is_object() {
                value = json!({ "name": model_id });
            }
            if let Some(details_map) = update.model_details.as_ref() {
                if let Some(map) = value.as_object_mut() {
                    apply_opencode_model_details(map, model_id, details_map.get(model_id), true);
                }
            }
            next_models.insert(model_id.clone(), value);
        }
        obj.insert("models".into(), Value::Object(next_models));
    }

    let start = bom_len + (existing.get().as_ptr() as usize - masked.as_ptr() as usize);
    let end = start + existing.get().len();
    content.replace_range(start..end, &Value::Object(obj).to_string());
    Ok(())
}

/// Remove one entry from `provider` (or `providers`) without reformatting the rest of opencode.json.
fn remove_opencode_provider_entry(content: &mut String, id: &str) -> Result<(), String> {
    use serde_json::value::RawValue;
    let id = id.trim();
    if id.is_empty() {
        return Err(opencode_provider_not_found());
    }
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let bom_len = content.len() - body.len();
    let masked = mask_jsonc(body);
    let root: &RawValue = serde_json::from_str(&masked).map_err(|_| invalid_opencode_config())?;
    let fields: HashMap<String, &RawValue> =
        serde_json::from_str(root.get()).map_err(|_| invalid_opencode_config())?;

    let mut found: Option<&RawValue> = None;
    for section in ["provider", "providers"] {
        if let Some(raw_map) = fields.get(section) {
            let entries: HashMap<String, &RawValue> =
                serde_json::from_str(raw_map.get()).map_err(|_| invalid_opencode_config())?;
            if let Some(existing) = entries.get(id) {
                found = Some(existing);
                break;
            }
        }
    }
    let existing = found.ok_or_else(opencode_provider_not_found)?;
    let bytes = masked.as_bytes();
    let val_start = existing.get().as_ptr() as usize - masked.as_ptr() as usize;
    let val_end = val_start + existing.get().len();

    let mut cursor = val_start;
    while cursor > 0 && bytes[cursor - 1].is_ascii_whitespace() {
        cursor -= 1;
    }
    if cursor == 0 || bytes[cursor - 1] != b':' {
        return Err(invalid_opencode_config());
    }
    cursor -= 1;
    while cursor > 0 && bytes[cursor - 1].is_ascii_whitespace() {
        cursor -= 1;
    }
    if cursor == 0 || bytes[cursor - 1] != b'"' {
        return Err(invalid_opencode_config());
    }
    cursor -= 1;
    let mut key_start = None;
    while cursor > 0 {
        cursor -= 1;
        if bytes[cursor] == b'"' {
            let mut slashes = 0usize;
            let mut back = cursor;
            while back > 0 && bytes[back - 1] == b'\\' {
                slashes += 1;
                back -= 1;
            }
            if slashes % 2 == 0 {
                key_start = Some(cursor);
                break;
            }
        }
    }
    let key_start = key_start.ok_or_else(invalid_opencode_config)?;

    let mut after = val_end;
    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
        after += 1;
    }
    // Check original content bytes for comma (masked may have cleared a trailing comma)
    let orig_bytes = body.as_bytes();
    let after_comma = (after < orig_bytes.len() && orig_bytes[after] == b',').then_some(after);

    let before_comma = if after_comma.is_none() {
        let mut before = key_start;
        while before > 0 && bytes[before - 1].is_ascii_whitespace() {
            before -= 1;
        }
        (before > 0 && orig_bytes[before - 1] == b',').then_some(before - 1)
    } else {
        None
    };

    if let Some(comma) = after_comma {
        content.remove(bom_len + comma);
        content.replace_range((bom_len + key_start)..(bom_len + val_end), "");
    } else if let Some(comma) = before_comma {
        content.replace_range((bom_len + key_start)..(bom_len + val_end), "");
        content.remove(bom_len + comma);
    } else {
        content.replace_range((bom_len + key_start)..(bom_len + val_end), "");
    }
    Ok(())
}

fn mutate_opencode_config_file(
    path: PathBuf,
    require_existing: bool,
    mutate: impl FnOnce(&mut String) -> Result<(), String>,
) -> Result<OpenCodeProviderConfig, String> {
    use std::{fs, io::Write};
    let write_error = |_| {
        tr(
            "Gagal menyimpan opencode.json.",
            "Could not save opencode.json.",
        )
        .to_owned()
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(write_error)?;
    }
    let resolved = match fs::symlink_metadata(&path) {
        Ok(_) => fs::canonicalize(&path).map_err(write_error)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => path.clone(),
        Err(error) => return Err(write_error(error)),
    };
    let original = match fs::read_to_string(&resolved) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(write_error(error)),
    };
    if require_existing && original.is_none() {
        return Err(opencode_provider_not_found());
    }
    let mut updated = original
        .as_deref()
        .unwrap_or("{\n  \"$schema\": \"https://opencode.ai/config.json\"\n}\n")
        .to_owned();
    mutate(&mut updated)?;
    let providers = parse_opencode_providers(&updated).map_err(|_| invalid_opencode_config())?;
    let mut file = tempfile::NamedTempFile::new_in(resolved.parent().ok_or_else(unavailable)?)
        .map_err(write_error)?;
    file.write_all(updated.as_bytes()).map_err(write_error)?;
    file.as_file().sync_all().map_err(write_error)?;
    if original.is_some() {
        if fs::read_to_string(&resolved).map_err(write_error).ok().as_ref() != original.as_ref() {
            return Err(tr(
                "Konfigurasi OpenCode berubah. Coba simpan provider lagi.",
                "OpenCode configuration changed. Try saving the provider again.",
            )
            .into());
        }
        file.persist(&resolved)
            .map_err(|error| write_error(error.error))?;
    } else {
        file.persist_noclobber(&resolved)
            .map_err(|error| write_error(error.error))?;
    }
    Ok(OpenCodeProviderConfig {
        config_path: path,
        providers,
        discovered_providers: None,
    })
}

fn opencode_data_dirs(cwd: &Path, xdg_data_home: Option<&str>) -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();
    let home = dirs::home_dir();
    if let Some(raw) = xdg_data_home.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(home_dir) = home.as_deref() {
            dirs_out.push(expand_path(cwd, home_dir, raw).join("opencode"));
        } else {
            dirs_out.push(cwd.join(raw).join("opencode"));
        }
    } else if let Ok(raw) = std::env::var("XDG_DATA_HOME") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            dirs_out.push(PathBuf::from(trimmed).join("opencode"));
        }
    }
    if let Some(home_dir) = home.as_deref() {
        let xdg_default = home_dir.join(".local").join("share").join("opencode");
        if !dirs_out.contains(&xdg_default) {
            dirs_out.push(xdg_default);
        }
    }
    if let Some(local_data) = dirs::data_local_dir() {
        let local_opencode = local_data.join("opencode");
        if !dirs_out.contains(&local_opencode) {
            dirs_out.push(local_opencode);
        }
    }
    dirs_out
}

fn extract_account_credential_secret(account: &Value) -> Option<String> {
    let cred = account.get("credential")?;
    for field in ["key", "access", "token"] {
        if let Some(val) = cred
            .get(field)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return Some(val.to_owned());
        }
    }
    None
}

fn parse_opencode_accounts_json(
    content: &str,
    out: &mut HashMap<String, OpenCodeDiscoveredProvider>,
) {
    let Ok(data) = serde_json::from_str::<Value>(content) else {
        return;
    };
    let Some(accounts) = data.get("accounts").and_then(Value::as_object) else {
        return;
    };
    let active = data.get("active").and_then(Value::as_object);
    for (account_id, account) in accounts {
        let Some(service_id) = account
            .get("serviceID")
            .or_else(|| account.get("serviceId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let is_active = active
            .and_then(|map| map.get(service_id))
            .and_then(Value::as_str)
            .map_or(true, |id| id == account_id);
        let auth_type = account
            .get("credential")
            .and_then(|c| c.get("type"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let entry = out.entry(service_id.to_owned()).or_default();
        entry.auth_stored = true;
        if is_active || entry.auth_type.is_none() {
            if let Some(t) = auth_type {
                entry.auth_type = Some(t);
            }
        }
    }
}

fn parse_opencode_auth_json(
    content: &str,
    out: &mut HashMap<String, OpenCodeDiscoveredProvider>,
) {
    let Ok(data) = serde_json::from_str::<Value>(content) else {
        return;
    };
    let Some(map) = data.as_object() else {
        return;
    };
    for (provider_id, val) in map {
        let id = provider_id.trim();
        if id.is_empty() || !val.is_object() {
            continue;
        }
        let has_cred = ["key", "access", "token", "refresh", "type"]
            .iter()
            .any(|field| {
                val.get(*field)
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
            });
        if !has_cred {
            continue;
        }
        let auth_type = val
            .get("type")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let entry = out.entry(id.to_owned()).or_default();
        entry.auth_stored = true;
        if entry.auth_type.is_none() {
            entry.auth_type = auth_type;
        }
    }
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn parse_opencode_models_output(
    output: &str,
    out: &mut HashMap<String, OpenCodeDiscoveredProvider>,
) {
    for raw_line in output.lines() {
        let cleaned = strip_ansi(raw_line);
        let line = cleaned.trim();
        if line.is_empty() || line.chars().any(|c| c.is_whitespace() || c.is_control()) {
            continue;
        }
        let Some((provider, model)) = line.split_once('/') else {
            continue;
        };
        if provider.is_empty()
            || provider.len() > 64
            || !provider.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !provider
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            continue;
        }
        if model.is_empty() || model.starts_with('/') {
            continue;
        }
        let entry = out.entry(provider.to_owned()).or_default();
        if !entry.models.iter().any(|existing| existing == model) {
            entry.models.push(model.to_owned());
        }
    }
}

async fn discover_opencode_providers(
    cwd: &Path,
    config_path: Option<&str>,
    config_dir: Option<&str>,
    xdg_config_home: Option<&str>,
    xdg_data_home: Option<&str>,
) -> HashMap<String, OpenCodeDiscoveredProvider> {
    let mut out = HashMap::new();
    for dir in opencode_data_dirs(cwd, xdg_data_home) {
        if let Ok(content) = tokio::fs::read_to_string(dir.join("account.json")).await {
            parse_opencode_accounts_json(&content, &mut out);
        }
        if let Ok(content) = tokio::fs::read_to_string(dir.join("auth.json")).await {
            parse_opencode_auth_json(&content, &mut out);
        }
    }

    let mut process = crate::acp::shell("opencode models");
    process.current_dir(cwd);
    for (name, value) in [
        ("OPENCODE_CONFIG", config_path),
        ("OPENCODE_CONFIG_DIR", config_dir),
        ("XDG_CONFIG_HOME", xdg_config_home),
        ("XDG_DATA_HOME", xdg_data_home),
    ] {
        if let Some(val) = value.map(str::trim).filter(|s| !s.is_empty()) {
            process.env(name, val);
        }
    }
    if let Ok(output) = run_output(process, Duration::from_secs(6)).await {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            parse_opencode_models_output(&stdout, &mut out);
        }
    }
    out
}

async fn resolve_stored_opencode_api_key(
    cwd: &Path,
    config_path: &Path,
    xdg_data_home: Option<&str>,
    provider_id: &str,
) -> Option<String> {
    if let Ok(content) = tokio::fs::read_to_string(config_path).await {
        let stripped = mask_jsonc(content.trim_start_matches('\u{feff}'));
        if let Ok(data) = serde_json::from_str::<Value>(&stripped) {
            for section in ["provider", "providers"] {
                let entry = &data[section][provider_id];
                let key = entry["options"]["apiKey"]
                    .as_str()
                    .or_else(|| entry["settings"]["apiKey"].as_str())
                    .map(str::trim)
                    .filter(|k| !k.is_empty());
                if let Some(key) = key {
                    if key == "vanta-no-auth" || key.starts_with("{file:") {
                        return None;
                    }
                    if let Some(env_name) = opencode_env_var_name(key) {
                        if let Ok(val) = std::env::var(env_name) {
                            if !val.trim().is_empty() {
                                return Some(val.trim().to_owned());
                            }
                        }
                    } else {
                        return Some(key.to_owned());
                    }
                }
            }
        }
    }
    for dir in opencode_data_dirs(cwd, xdg_data_home) {
        if let Ok(content) = tokio::fs::read_to_string(dir.join("account.json")).await {
            if let Ok(data) = serde_json::from_str::<Value>(&content) {
                if let Some(accounts) = data.get("accounts").and_then(Value::as_object) {
                    if let Some(active_id) = data
                        .get("active")
                        .and_then(|a| a.get(provider_id))
                        .and_then(Value::as_str)
                    {
                        if let Some(account) = accounts.get(active_id) {
                            if let Some(secret) = extract_account_credential_secret(account) {
                                return Some(secret);
                            }
                        }
                    }
                    for account in accounts.values() {
                        let matches = account
                            .get("serviceID")
                            .or_else(|| account.get("serviceId"))
                            .and_then(Value::as_str)
                            .is_some_and(|s| s.trim() == provider_id);
                        if matches {
                            if let Some(secret) = extract_account_credential_secret(account) {
                                return Some(secret);
                            }
                        }
                    }
                }
            }
        }
        if let Ok(content) = tokio::fs::read_to_string(dir.join("auth.json")).await {
            if let Ok(auth) = serde_json::from_str::<Value>(&content) {
                for field in ["key", "access"] {
                    if let Some(val) = auth[provider_id][field]
                        .as_str()
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                    {
                        return Some(val.to_owned());
                    }
                }
            }
        }
    }
    None
}

#[tauri::command]
pub async fn opencode_provider_config(
    cwd: String,
    config_path: Option<String>,
    config_dir: Option<String>,
    xdg_config_home: Option<String>,
    xdg_data_home: Option<String>,
) -> Result<OpenCodeProviderConfig, String> {
    let cwd_path = PathBuf::from(crate::acp::workdir(&cwd)?);
    let path = resolve_opencode_config_path(
        &cwd,
        config_path.clone(),
        config_dir.clone(),
        xdg_config_home.clone(),
    )
    .await?;
    let providers = match tokio::fs::read_to_string(&path).await {
        Ok(content) => parse_opencode_providers(&content).map_err(|_| invalid_opencode_config())?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
        Err(_) => {
            return Err(tr(
                "Gagal membaca opencode.json.",
                "Could not read opencode.json.",
            )
            .into())
        }
    };
    let discovered = discover_opencode_providers(
        &cwd_path,
        config_path.as_deref(),
        config_dir.as_deref(),
        xdg_config_home.as_deref(),
        xdg_data_home.as_deref(),
    )
    .await;
    Ok(OpenCodeProviderConfig {
        config_path: path,
        providers,
        discovered_providers: Some(discovered),
    })
}

#[tauri::command]
pub async fn opencode_add_provider(
    cwd: String,
    config_path: Option<String>,
    config_dir: Option<String>,
    xdg_config_home: Option<String>,
    provider: OpenCodeNewProvider,
) -> Result<OpenCodeProviderConfig, String> {
    let id = provider.id.trim();
    if id.is_empty()
        || id.len() > 64
        || !id.starts_with(|c: char| c.is_ascii_lowercase())
        || !id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
    {
        return Err(tr(
            "Gunakan huruf kecil, angka, tanda hubung, atau garis bawah untuk ID provider. Awali dengan huruf.",
            "Use lowercase letters, numbers, hyphens, or underscores for the provider ID. Start with a letter.",
        )
        .into());
    }
    let base_url = parse_pi_base_url(&provider.base_url)?;
    validate_pi_models(&provider.models, true)?;
    validate_pi_model_details(&provider.model_details)?;
    let npm = match provider.npm.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pkg) => validate_npm_package(pkg)?,
        None => "@ai-sdk/openai-compatible".to_owned(),
    };
    let display_name = provider
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id);

    let mut options = serde_json::Map::new();
    options.insert("baseURL".into(), Value::String(base_url));
    match provider.auth {
        OpenCodeProviderAuth::Profile => {
            options.insert(
                "apiKey".into(),
                Value::String(opencode_default_env_placeholder(id)),
            );
        }
        OpenCodeProviderAuth::None => {
            options.insert("apiKey".into(), Value::String("vanta-no-auth".into()));
        }
        OpenCodeProviderAuth::OpencodeAuth => {}
    }

    let mut config = json!({
        "name": display_name,
        "npm": npm,
        "options": options,
    });
    if !provider.models.is_empty() {
        let mut models = serde_json::Map::new();
        for model_id in &provider.models {
            models.insert(
                model_id.clone(),
                build_opencode_model_value(model_id, provider.model_details.get(model_id)),
            );
        }
        config["models"] = Value::Object(models);
    }

    let path = resolve_opencode_config_path(&cwd, config_path, config_dir, xdg_config_home).await?;
    let id = id.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = OPENCODE_CONFIG_LOCK.lock().map_err(|_| unavailable())?;
        mutate_opencode_config_file(path, false, |updated| {
            insert_opencode_provider(updated, &id, config)
        })
    })
    .await
    .map_err(|_| unavailable())?
}

#[tauri::command]
pub async fn opencode_update_provider(
    cwd: String,
    config_path: Option<String>,
    config_dir: Option<String>,
    xdg_config_home: Option<String>,
    provider: OpenCodeUpdateProvider,
) -> Result<OpenCodeProviderConfig, String> {
    let path = resolve_opencode_config_path(&cwd, config_path, config_dir, xdg_config_home).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = OPENCODE_CONFIG_LOCK.lock().map_err(|_| unavailable())?;
        mutate_opencode_config_file(path, true, |updated| {
            replace_opencode_provider(updated, &provider)
        })
    })
    .await
    .map_err(|_| unavailable())?
}

#[tauri::command]
pub async fn opencode_remove_provider(
    cwd: String,
    config_path: Option<String>,
    config_dir: Option<String>,
    xdg_config_home: Option<String>,
    id: String,
) -> Result<OpenCodeProviderConfig, String> {
    let path = resolve_opencode_config_path(&cwd, config_path, config_dir, xdg_config_home).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = OPENCODE_CONFIG_LOCK.lock().map_err(|_| unavailable())?;
        mutate_opencode_config_file(path, true, |updated| {
            remove_opencode_provider_entry(updated, &id)
        })
    })
    .await
    .map_err(|_| unavailable())?
}

#[tauri::command]
pub async fn opencode_fetch_provider_models(
    cwd: String,
    config_path: Option<String>,
    config_dir: Option<String>,
    xdg_config_home: Option<String>,
    xdg_data_home: Option<String>,
    provider_id: Option<String>,
    npm: Option<String>,
    base_url: String,
    api_key: Option<String>,
) -> Result<Vec<PiFetchedModel>, String> {
    let provided_key = api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned);
    let resolved_key = match provided_key {
        Some(key) => Some(key),
        None => match provider_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(id) => {
                let cwd_path = crate::acp::workdir(&cwd)
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("."));
                match resolve_opencode_config_path(
                    &cwd,
                    config_path,
                    config_dir,
                    xdg_config_home,
                )
                .await
                {
                    Ok(path) => {
                        resolve_stored_opencode_api_key(
                            &cwd_path,
                            &path,
                            xdg_data_home.as_deref(),
                            id,
                        )
                        .await
                    }
                    Err(_) => None,
                }
            }
            None => None,
        },
    };
    fetch_pi_models_http(&base_url, npm_to_fetch_api(npm.as_deref()), resolved_key.as_deref()).await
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

    #[test]
    fn parse_and_mutate_opencode_jsonc_preserves_comments_and_extra_fields() {
        let mut raw = r#"{
  // Global config comment
  "$schema": "https://opencode.ai/config.json",
  "provider": {
    "existing": {
      "name": "Existing Proxy",
      "npm": "@ai-sdk/openai-compatible",
      "options": {
        "baseURL": "https://old.example/v1",
        "apiKey": "{env:MY_EXISTING_KEY}",
        "timeout": 60000
      },
      "models": {
        "m1": {
          "name": "Model One",
          "limit": { "context": 64000, "output": 8192 },
          "options": { "temperature": 0.2 }
        },
      },
    },
  }
}"#
        .to_owned();

        let parsed = parse_opencode_providers(&raw).unwrap();
        let existing = parsed.get("existing").unwrap();
        assert_eq!(existing.base_url.as_deref(), Some("https://old.example/v1"));
        assert_eq!(existing.auth, "profile");
        assert_eq!(existing.api_key_env.as_deref(), Some("MY_EXISTING_KEY"));
        assert_eq!(existing.model_details["m1"].context_window, Some(64000));
        assert_eq!(existing.model_details["m1"].max_tokens, Some(8192));

        // Insert new provider
        insert_opencode_provider(
            &mut raw,
            "local-llm",
            json!({
                "name": "Local LLM",
                "npm": "@ai-sdk/openai-compatible",
                "options": { "baseURL": "http://localhost:11434/v1", "apiKey": "vanta-no-auth" },
                "models": { "llama3": { "name": "llama3", "limit": { "context": 131072 } } }
            }),
        )
        .unwrap();
        assert!(raw.contains("// Global config comment"));
        let after_insert = parse_opencode_providers(&raw).unwrap();
        assert_eq!(after_insert.len(), 2);
        assert_eq!(after_insert["local-llm"].auth, "none");

        // Update existing provider in-place, preserving timeout & model options
        let mut details = HashMap::new();
        details.insert(
            "m1".into(),
            PiModelDetails {
                name: Some("Model One Updated".into()),
                context_window: Some(128000),
                max_tokens: Some(16384),
                reasoning: Some(true),
                input: None,
            },
        );
        replace_opencode_provider(
            &mut raw,
            &OpenCodeUpdateProvider {
                id: "existing".into(),
                name: Some("Existing Proxy".into()),
                npm: Some("@ai-sdk/openai-compatible".into()),
                base_url: Some("https://new.example/v1".into()),
                models: vec!["m1".into(), "m2".into()],
                model_details: Some(details),
                auth: OpenCodeUpdateProviderAuth::Profile,
            },
        )
        .unwrap();
        let after_update = parse_opencode_providers(&raw).unwrap();
        assert_eq!(
            after_update["existing"].base_url.as_deref(),
            Some("https://new.example/v1")
        );
        assert_eq!(
            after_update["existing"].api_key_env.as_deref(),
            Some("MY_EXISTING_KEY")
        );
        assert_eq!(
            after_update["existing"].model_details["m1"].context_window,
            Some(128000)
        );
        let full: Value = serde_json::from_str(&mask_jsonc(&raw)).unwrap();
        assert_eq!(full["provider"]["existing"]["options"]["timeout"], 60000);
        assert_eq!(
            full["provider"]["existing"]["models"]["m1"]["options"]["temperature"],
            0.2
        );

        // Remove local-llm
        remove_opencode_provider_entry(&mut raw, "local-llm").unwrap();
        let after_remove = parse_opencode_providers(&raw).unwrap();
        assert_eq!(after_remove.len(), 1);
        assert!(after_remove.contains_key("existing"));
        assert!(raw.contains("// Global config comment"));
    }

    #[test]
    fn parse_discovered_opencode_accounts_auth_and_models() {
        let mut out = HashMap::new();
        parse_opencode_accounts_json(
            r#"{
              "version": 2,
              "accounts": {
                "acc1": {
                  "id": "acc1",
                  "serviceID": "opencode",
                  "credential": { "type": "api", "key": "secret" }
                },
                "acc2": {
                  "id": "acc2",
                  "serviceID": "zai-coding-plan",
                  "credential": { "type": "oauth", "access": "tok" }
                }
              },
              "active": { "opencode": "acc1", "zai-coding-plan": "acc2" }
            }"#,
            &mut out,
        );
        parse_opencode_auth_json(
            r#"{ "anthropic": { "type": "api", "key": "sk-ant" } }"#,
            &mut out,
        );
        parse_opencode_models_output(
            "\x1b[32mkenari/claude-sonnet-5\x1b[0m\n\
             ollama/rafw007/qwen35-claude-coder:4b\n\
             opencode/hy4-flash-free\n\
             opencode/hy4-flash-free\n\
             zai-coding-plan/glm-5.4\n\
             https://example.com/v1\n\
             /abs/path/not-a-model\n\
             some log line with spaces/here\n",
            &mut out,
        );

        assert_eq!(out["opencode"].auth_stored, true);
        assert_eq!(out["opencode"].auth_type.as_deref(), Some("api"));
        assert_eq!(out["opencode"].models, vec!["hy4-flash-free"]);
        assert_eq!(out["zai-coding-plan"].auth_type.as_deref(), Some("oauth"));
        assert_eq!(out["zai-coding-plan"].models, vec!["glm-5.4"]);
        assert_eq!(out["anthropic"].auth_stored, true);
        assert_eq!(out["kenari"].models, vec!["claude-sonnet-5"]);
        assert_eq!(
            out["ollama"].models,
            vec!["rafw007/qwen35-claude-coder:4b"]
        );
        assert!(!out.contains_key("https:"));
        assert!(!out.contains_key(""));
    }
}
