use crate::i18n::tr;
use reqwest::{redirect::Policy, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Provider {
    pub(crate) id: String,
    pub(crate) base_url: String,
    pub(crate) models: Vec<String>,
}

pub(crate) fn api_key_name(agent: &str, id: &str) -> String {
    format!("VANTA_{agent}_KEY_{}", id.to_ascii_uppercase().replace('-', "_"))
}

#[tauri::command]
pub async fn agent_provider_test_connection(
    base_url: String,
    api_key: String,
    model: String,
) -> Result<(), String> {
    let mut endpoint = Url::parse(base_url.trim())
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        })
        .ok_or_else(|| {
            tr(
                "URL dasar provider tidak valid.",
                "The provider base URL is invalid.",
            )
            .to_string()
        })?;
    let mut path = endpoint.path_segments_mut().map_err(|_| {
        tr(
            "URL dasar provider tidak valid.",
            "The provider base URL is invalid.",
        )
    })?;
    path.pop_if_empty().extend(["chat", "completions"]);
    drop(path);
    let model = model.trim();
    if model.is_empty() {
        return Err(tr("Pilih model untuk diuji.", "Choose a model to test.").into());
    }

    let failed = || {
        tr(
            "Provider tidak mengembalikan respons model yang valid.",
            "The provider did not return a valid model response.",
        )
        .to_string()
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(Policy::none())
        .build()
        .map_err(|_| failed())?;
    let mut request = client.post(endpoint).json(&json!({
        "model": model,
        "messages": [{ "role": "user", "content": "Reply with OK." }],
        "stream": false,
    }));
    if !api_key.trim().is_empty() {
        request = request.bearer_auth(api_key.trim());
    }
    let response = request.send().await.map_err(|error| -> String {
        if error.is_timeout() {
            tr(
                "Waktu tunggu koneksi ke provider habis.",
                "The provider connection timed out.",
            )
            .into()
        } else {
            tr(
                "Tidak dapat menghubungi provider. Periksa URL dasar dan koneksi.",
                "Could not reach the provider. Check the base URL and connection.",
            )
            .into()
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => tr(
                "Autentikasi gagal. Periksa API key.",
                "Authentication failed. Check the API key.",
            )
            .into(),
            StatusCode::NOT_FOUND => tr(
                "Endpoint atau model tidak ditemukan. Periksa URL dasar dan ID model.",
                "The endpoint or model was not found. Check the base URL and model ID.",
            )
            .into(),
            StatusCode::TOO_MANY_REQUESTS => tr(
                "Provider membatasi permintaan atau kuota habis.",
                "The provider rate-limited the request or quota was exhausted.",
            )
            .into(),
            _ => trf!(
                "Provider mengembalikan HTTP {}.",
                "The provider returned HTTP {}.",
                status.as_u16()
            ),
        });
    }
    let body: Value = response.json().await.map_err(|_| failed())?;
    if body["error"].is_null() && body["choices"][0]["message"].is_object() {
        Ok(())
    } else {
        Err(failed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[tokio::test]
    async fn provider_connection_tests_the_selected_model_and_reports_auth_errors() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/proxy/v1/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (key, status, response) in [
                (
                    "test-key",
                    "200 OK",
                    r#"{"choices":[{"message":{"role":"assistant","content":"OK"}}]}"#,
                ),
                (
                    "bad-key",
                    "401 Unauthorized",
                    r#"{"error":{"message":"Rejected bad-key"}}"#,
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&mut stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert_eq!(line.trim_end(), "POST /proxy/v1/chat/completions HTTP/1.1");
                let mut length = 0;
                let mut auth = String::new();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((header, value)) = line.split_once(':') {
                        if header.eq_ignore_ascii_case("content-length") {
                            length = value.trim().parse().unwrap();
                        }
                        if header.eq_ignore_ascii_case("authorization") {
                            auth = value.trim().into();
                        }
                    }
                }
                assert_eq!(auth, format!("Bearer {key}"));
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let request: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(request["model"], "vendor/model");
                assert_eq!(request["messages"][0]["content"], "Reply with OK.");
                write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}", response.len()).unwrap();
            }
        });
        agent_provider_test_connection(url.clone(), "test-key".into(), "vendor/model".into())
            .await
            .unwrap();
        let error = agent_provider_test_connection(url, "bad-key".into(), "vendor/model".into())
            .await
            .unwrap_err();
        assert!(error.contains("API key"));
        assert!(!error.contains("bad-key"));
        server.join().unwrap();
    }
}
