//! Menu Video: naskah dari AI, suara ElevenLabs (cadangan Supertonic lokal), dan render FFmpeg.
//! Gambar dilukis halaman web (`ui/src/lib/video/mesin.js`) dan dikirim ke sini sebagai JPEG,
//! jadi pratinjau dan hasil memakai kode yang sama.
use crate::i18n::tr;
use crate::platform;
use reqwest::{RequestBuilder, StatusCode, Url};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, State};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;

const ELEVEN: &str = "https://api.elevenlabs.io";
/// Sample rate semua audio setelah `video_convert`; sama dengan SR di `audio.ts`.
const RATE: &str = "44100";
/// Penanda untuk UI: kuota ElevenLabs habis, lanjutkan dengan Supertonic.
const QUOTA: &str = "VIDEO_QUOTA";

const SHERPA: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
const MODEL: (&str, &str) = ("sherpa-onnx-supertonic-3-tts-int8-2026-05-11", "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427");
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const ENGINE: (&str, &str) = ("sherpa-onnx-v1.13.8-linux-x64-shared", "c0bdb7907d3a74bba1d55d22bf4d9fa75586cf1530614ebe88a27b9118e015c4");
#[cfg(all(target_os = "linux", not(target_arch = "x86_64")))]
const ENGINE: (&str, &str) = ("sherpa-onnx-v1.13.8-linux-aarch64-shared-cpu", "4e3734f82bc1379fd91f219f5869c7e9d03b7a4f7561907d8abca4849c51a789");
#[cfg(target_os = "macos")]
const ENGINE: (&str, &str) = ("sherpa-onnx-v1.13.8-osx-universal2-shared", "2249f97f10df7d828af1b0d10e3d1eeaa2198b60b9a999a7ed853c150181ccfd");
#[cfg(windows)]
const ENGINE: (&str, &str) = ("sherpa-onnx-v1.13.8-win-x64-shared-MT-Release", "6dffdc715a4465b989446a6105265d2cb345e7101591a17d35534b6758f6e8df");

struct Render {
    id: String,
    /// GPU yang memampatkan video; kosong = prosesor.
    gpu: &'static str,
    child: Child,
    stdin: ChildStdin,
    // Folder sementara dan log FFmpeg ikut terhapus saat render selesai atau dibatalkan.
    dir: tempfile::TempDir,
}

#[derive(Default)]
pub struct Video {
    render: Mutex<Option<Render>>,
    /// Satu proses Supertonic (dan satu unduhan) sekaligus: modelnya sudah memakai banyak thread.
    local: Mutex<()>,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join(format!("vanta-video{}", platform::dev_suffix()))
}

fn output_dir() -> Result<PathBuf, String> {
    let base = dirs::video_dir().or_else(|| dirs::home_dir().map(|h| h.join("Videos"))).ok_or("No home folder")?;
    let dir = base.join("Vanta");
    std::fs::create_dir_all(&dir).map_err(text)?;
    Ok(dir)
}

fn ffmpeg_path() -> Option<String> {
    platform::find_program("ffmpeg", &["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"])
}

fn ffmpeg() -> Result<Command, String> {
    let path = ffmpeg_path().ok_or_else(|| tr("FFmpeg tidak ditemukan. Pasang FFmpeg, lalu coba lagi.", "FFmpeg was not found. Install FFmpeg, then try again."))?;
    let mut cmd = Command::from(platform::command(&path));
    cmd.args(["-v", "error", "-y"]).kill_on_drop(true);
    Ok(cmd)
}

/// Nama berkas hasil dibuat UI; tolak apa pun yang bisa keluar dari folder hasil.
fn valid_name(name: &str) -> Result<(), String> {
    if !name.is_empty() && name.len() <= 100 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(())
    } else {
        Err("Invalid file name".into())
    }
}

fn header<'a>(request: &'a Request, name: &str) -> Result<&'a str, String> {
    request.headers().get(name).and_then(|v| v.to_str().ok()).ok_or_else(|| format!("Missing {name}"))
}

fn raw<'a>(request: &'a Request) -> Result<&'a [u8], String> {
    match request.body() {
        InvokeBody::Raw(bytes) => Ok(bytes),
        _ => Err("Expected a raw body".into()),
    }
}

// ---------- HTTP ----------

fn client(timeout: u64) -> Result<reqwest::Client, String> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    // Tanpa redirect: header kunci API tidak boleh terbawa ke alamat lain.
    reqwest::Client::builder().timeout(Duration::from_secs(timeout)).redirect(reqwest::redirect::Policy::none()).build().map_err(text)
}

fn key(id: &str) -> Option<String> {
    crate::db::secret_get(&format!("vault:video-{id}")).map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

struct Failure {
    status: u16,
    body: String,
}

impl Failure {
    /// Kode galat ElevenLabs: `code` (baru) atau `status` (lama).
    fn quota(&self) -> bool {
        let body: Value = serde_json::from_str(&self.body).unwrap_or_default();
        ["code", "status"].iter().any(|k| matches!(body["detail"][k].as_str(), Some("insufficient_credits" | "quota_exceeded")))
    }

    fn message(&self, site: &str) -> String {
        if self.status == 0 {
            return trf!("Tidak bisa menghubungi {}. Periksa koneksi internet.", "Could not reach {}. Check your connection.", site);
        }
        if self.quota() {
            return QUOTA.into();
        }
        let body: Value = serde_json::from_str(&self.body).unwrap_or_default();
        let detail = [&body["error"]["message"], &body["detail"]["message"], &body["error"], &body["message"]]
            .iter()
            .find_map(|v| v.as_str())
            .unwrap_or(&self.body)
            .chars()
            .take(300)
            .collect::<String>();
        // `code` (baru) atau `status` (lama) pada galat ElevenLabs.
        let is = |codes: &[&str]| ["code", "status"].iter().any(|k| body["detail"][k].as_str().is_some_and(|c| codes.contains(&c)));
        let hint = match self.status {
            _ if is(&["missing_permissions", "insufficient_permissions"]) => tr(" Kunci API belum diberi izin. Aktifkan Text to Speech pada kunci itu di ElevenLabs.", " The API key lacks permission. Turn on Text to Speech for that key in ElevenLabs."),
            _ if body["detail"].is_object() && self.status == 402 || is(&["subscription_required", "feature_not_available", "voice_access_denied"]) => tr(" Paket akun ini tidak bisa memakai suara tersebut lewat API. Pilih suara yang tidak bertanda Library, atau tingkatkan paketnya.", " This account's plan cannot use that voice through the API. Choose a voice not marked Library, or upgrade the plan."),
            401 | 403 => tr(" Periksa kunci API dan izinnya.", " Check the API key and its permissions."),
            _ => "",
        };
        trf!("{} menjawab {}: {}{}", "{} answered {}: {}{}", site, self.status, detail, hint)
    }
}

/// Kirim dengan ulangan untuk 429 dan 5xx, kecuali kuota memang habis.
async fn send(request: RequestBuilder) -> Result<Vec<u8>, Failure> {
    let mut attempt = 0;
    loop {
        let lost = |_| Failure { status: 0, body: String::new() };
        let response = request.try_clone().ok_or(Failure { status: 0, body: String::new() })?.send().await.map_err(lost)?;
        let status = response.status();
        let wait = response.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
        let body = response.bytes().await.map_err(lost)?.to_vec();
        if status.is_success() {
            return Ok(body);
        }
        let failure = Failure { status: status.as_u16(), body: String::from_utf8_lossy(&body).into_owned() };
        let retry = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
        if !retry || attempt == 3 || failure.quota() {
            return Err(failure);
        }
        attempt += 1;
        tokio::time::sleep(Duration::from_secs(wait.unwrap_or(1 << attempt).min(30))).await;
    }
}

// ---------- AI penulis naskah ----------

struct Provider {
    url: String,
    site: String,
    key: Option<String>,
}

fn provider(id: &str, custom: &str) -> Result<Provider, String> {
    let base = match id {
        "claude" => "https://api.anthropic.com/v1",
        "openai" => "https://api.openai.com/v1",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta/openai",
        "ollama" if custom.trim().is_empty() => "http://localhost:11434",
        "ollama" | "custom" => custom.trim(),
        _ => return Err("Unknown AI provider".into()),
    };
    let url = Url::parse(base)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.username().is_empty() && u.password().is_none() && u.query().is_none())
        .ok_or_else(|| tr("Alamat layanan AI tidak valid.", "The AI service address is invalid."))?;
    let site = url.host_str().unwrap_or_default().to_string();
    let key = key(id);
    if key.is_none() && matches!(id, "claude" | "openai" | "gemini") {
        return Err(tr("Kunci API untuk AI ini belum diisi.", "The API key for this AI is not set.").into());
    }
    Ok(Provider { url: url.as_str().trim_end_matches('/').to_string(), site, key })
}

fn sign(request: RequestBuilder, id: &str, key: &Option<String>) -> RequestBuilder {
    match key {
        Some(key) if id == "claude" => request.header("x-api-key", key).header("anthropic-version", "2023-06-01"),
        Some(key) => request.bearer_auth(key),
        None => request,
    }
}

#[tauri::command]
pub async fn video_models(provider_id: String, url: String) -> Result<Vec<String>, String> {
    crate::db::require_unlocked()?;
    let p = provider(&provider_id, &url)?;
    let path = match provider_id.as_str() {
        "claude" => "/models?limit=100",
        "ollama" => "/v1/models",
        _ => "/models",
    };
    let body = send(sign(client(30)?.get(format!("{}{path}", p.url)), &provider_id, &p.key)).await.map_err(|e| e.message(&p.site))?;
    let body: Value = serde_json::from_slice(&body).map_err(text)?;
    Ok(body["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).map(|m| m.trim_start_matches("models/").to_string()).collect())
}

/// Satu giliran percakapan; pemeriksaan dan perbaikan naskah dikerjakan UI.
#[tauri::command]
pub async fn video_ask(provider_id: String, url: String, model: String, system: String, messages: Vec<Value>, schema: Value) -> Result<String, String> {
    crate::db::require_unlocked()?;
    let p = provider(&provider_id, &url)?;
    let model = model.trim();
    if model.is_empty() {
        return Err(tr("Pilih model AI terlebih dahulu.", "Choose an AI model first.").into());
    }
    let http = client(300)?;
    let empty = || tr("AI tidak memberi jawaban. Coba lagi atau ganti model.", "The AI did not answer. Try again or change the model.").to_string();
    let post = |path: &str, body: Value| sign(http.post(format!("{}{path}", p.url)).json(&body), &provider_id, &p.key);

    if provider_id == "claude" {
        let body = json!({ "model": model, "max_tokens": 16000, "system": system, "messages": messages,
            "output_config": { "format": { "type": "json_schema", "schema": schema } } });
        let body: Value = serde_json::from_slice(&send(post("/messages", body)).await.map_err(|e| e.message(&p.site))?).map_err(text)?;
        if body["stop_reason"] == "refusal" {
            return Err(tr("Claude menolak topik ini. Coba ubah kalimat topiknya.", "Claude declined this topic. Try rewording it.").into());
        }
        let answer: String = body["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect();
        return if answer.is_empty() { Err(empty()) } else { Ok(answer) };
    }

    let mut all = vec![json!({ "role": "system", "content": system })];
    all.extend(messages);
    if provider_id == "ollama" {
        // API asli Ollama: konteks bawaannya terlalu pendek untuk naskah beserta perbaikannya.
        let body = json!({ "model": model, "messages": all, "stream": false, "format": schema, "options": { "num_ctx": 12288 } });
        let body: Value = serde_json::from_slice(&send(post("/api/chat", body)).await.map_err(|e| e.message(&p.site))?).map_err(text)?;
        return body["message"]["content"].as_str().map(Into::into).ok_or_else(empty);
    }
    // Turun bertahap untuk model yang belum mendukung skema: skema -> JSON -> teks biasa.
    let formats = [
        Some(json!({ "type": "json_schema", "json_schema": { "name": "naskah_video", "strict": true, "schema": schema } })),
        Some(json!({ "type": "json_object" })),
        None,
    ];
    let mut first = None;
    for format in formats {
        let mut body = json!({ "model": model, "messages": all });
        if let Some(format) = format {
            body["response_format"] = format;
        }
        match send(post("/chat/completions", body)).await {
            Ok(body) => {
                let body: Value = serde_json::from_slice(&body).map_err(text)?;
                return body["choices"][0]["message"]["content"].as_str().filter(|s| !s.is_empty()).map(Into::into).ok_or_else(empty);
            }
            Err(e) if matches!(e.status, 400 | 404 | 422) => first = first.or(Some(e)),
            Err(e) => return Err(e.message(&p.site)),
        }
    }
    Err(first.map(|e| e.message(&p.site)).unwrap_or_else(empty))
}

// ---------- Suara ----------

#[derive(Serialize)]
pub struct Voice {
    id: String,
    name: String,
}

fn eleven_key() -> Result<String, String> {
    key("elevenlabs").ok_or_else(|| tr("Kunci API ElevenLabs belum diisi.", "The ElevenLabs API key is not set.").into())
}

/// Suara salinan Voice Library ditandai karena tidak bisa dipakai lewat API pada paket gratis.
fn voice(v: &Value) -> Option<Voice> {
    let name = v["name"].as_str()?;
    let library = v["sharing"]["status"].as_str().is_some_and(|s| s.starts_with("copied"));
    Some(Voice { id: v["voice_id"].as_str()?.into(), name: if library { format!("{name} (Library)") } else { name.into() } })
}

#[tauri::command]
pub async fn video_voices() -> Result<Vec<Voice>, String> {
    crate::db::require_unlocked()?;
    let body = send(client(30)?.get(format!("{ELEVEN}/v2/voices?page_size=100")).header("xi-api-key", eleven_key()?)).await.map_err(|e| e.message("ElevenLabs"))?;
    let body: Value = serde_json::from_slice(&body).map_err(text)?;
    Ok(body["voices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(voice)
        .collect())
}

async fn eleven(base: &str, key: &str, voice: &str, model: &str, line: &str) -> Result<Vec<u8>, String> {
    if voice.is_empty() || !voice.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(tr("Pilih suara ElevenLabs terlebih dahulu.", "Choose an ElevenLabs voice first.").into());
    }
    let request = client(90)?
        .post(format!("{base}/v1/text-to-speech/{voice}?output_format=pcm_24000"))
        .header("xi-api-key", key)
        .json(&json!({ "text": line, "model_id": model }));
    send(request).await.map_err(|e| e.message("ElevenLabs"))
}

/// Unduh arsip sherpa-onnx, cocokkan SHA-256, lalu ekstrak dengan `tar` bawaan sistem.
async fn fetch(app: Option<&AppHandle>, root: &Path, url: &str, (name, sum): (&str, &str)) -> Result<PathBuf, String> {
    let dir = root.join(name);
    if dir.is_dir() {
        return Ok(dir);
    }
    std::fs::create_dir_all(root).map_err(text)?;
    let failed = |e: reqwest::Error| trf!("Gagal mengunduh suara Supertonic: {}", "Could not download the Supertonic voice: {}", e);
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(30)).read_timeout(Duration::from_secs(60)).build().map_err(failed)?;
    let mut response = http.get(url).send().await.and_then(|r| r.error_for_status()).map_err(failed)?;
    let total = response.content_length().unwrap_or(0);
    // Diekstrak di folder sementara lalu di-rename, jadi unduhan yang terputus tidak dianggap siap.
    let work = tempfile::tempdir_in(root).map_err(text)?;
    let mut file = tokio::fs::File::create(work.path().join("a.tar.bz2")).await.map_err(text)?;
    let (mut hash, mut done, mut shown) = (Sha256::new(), 0u64, 0u64);
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        hash.update(&chunk);
        file.write_all(&chunk).await.map_err(text)?;
        done += chunk.len() as u64;
        let percent = (done * 100).checked_div(total).unwrap_or(0);
        if let Some(app) = app.filter(|_| percent > shown) {
            shown = percent;
            let _ = app.emit_to("main", "video-download", percent);
        }
    }
    file.flush().await.map_err(text)?;
    drop(file);
    if format!("{:x}", hash.finalize()) != sum {
        return Err(tr("Unduhan suara Supertonic rusak. Coba lagi.", "The Supertonic voice download is corrupt. Try again.").into());
    }
    let out = Command::from(platform::command("tar")).args(["-xjf", "a.tar.bz2"]).current_dir(work.path()).kill_on_drop(true).output().await.map_err(text)?;
    if !out.status.success() {
        return Err(trf!("Gagal mengekstrak suara Supertonic (perlu tar dan bzip2): {}", "Could not extract the Supertonic voice (tar and bzip2 are required): {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    std::fs::rename(work.path().join(name), &dir).map_err(text)?;
    Ok(dir)
}

async fn supertonic(app: Option<&AppHandle>, root: &Path, voice: &str, line: &str) -> Result<Vec<u8>, String> {
    let sid: u8 = voice.parse().ok().filter(|v| *v < 10).ok_or("Invalid voice")?;
    let engine = fetch(app, root, &format!("{SHERPA}/v1.13.8/{}.tar.bz2", ENGINE.0), ENGINE).await?;
    let model = fetch(app, root, &format!("{SHERPA}/tts-models/{}.tar.bz2", MODEL.0), MODEL).await?;
    let work = tempfile::tempdir().map_err(text)?;
    let wav = work.path().join("a.wav");
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 6));
    let mut cmd = Command::from(platform::command(&engine.join("bin/sherpa-onnx-offline-tts").display().to_string()));
    for (flag, file) in [
        ("duration-predictor", "duration_predictor.int8.onnx"),
        ("text-encoder", "text_encoder.int8.onnx"),
        ("vector-estimator", "vector_estimator.int8.onnx"),
        ("vocoder", "vocoder.int8.onnx"),
        ("tts-json", "tts.json"),
        ("unicode-indexer", "unicode_indexer.bin"),
        ("voice-style", "voice.bin"),
    ] {
        cmd.arg(format!("--supertonic-{flag}={}", model.join(file).display()));
    }
    cmd.args(["--lang=id", "--num-steps=10", &format!("--sid={sid}"), &format!("--num-threads={threads}"), &format!("--output-filename={}", wav.display())])
        // Kalimat tidak boleh terbaca sebagai opsi.
        .arg(line.trim_start_matches('-'))
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(180), cmd.output()).await.map_err(|_| "Supertonic timed out")?.map_err(text)?;
    if !out.status.success() || !wav.is_file() {
        let log = String::from_utf8_lossy(&out.stderr);
        return Err(trf!("Supertonic gagal membuat suara: {}", "Supertonic could not create speech: {}", log.trim().lines().last().unwrap_or_default()));
    }
    let bytes = std::fs::read(&wav).map_err(text)?;
    // sherpa-onnx selalu menulis WAV PCM 16-bit mono dengan header 44 byte.
    bytes.get(44..).map(<[u8]>::to_vec).ok_or_else(|| "Invalid WAV".into())
}

/// Suara satu kalimat sebagai PCM 16-bit mono (ElevenLabs 24 kHz, Supertonic 44,1 kHz).
/// Disimpan per kalimat, jadi render ulang tidak memakai kuota lagi.
#[tauri::command]
pub async fn video_speak(app: AppHandle, state: State<'_, Video>, engine: String, voice: String, model: String, line: String) -> Result<Response, String> {
    crate::db::require_unlocked()?;
    if line.trim().is_empty() || line.len() > 1000 {
        return Err("Invalid sentence".into());
    }
    let cache = data_dir().join("speech");
    let file = cache.join(format!("{:x}.pcm", Sha256::digest(json!([1, engine, voice, model, line]).to_string())));
    if let Ok(pcm) = std::fs::read(&file) {
        return Ok(Response::new(pcm));
    }
    let pcm = match engine.as_str() {
        "elevenlabs" => eleven(ELEVEN, &eleven_key()?, &voice, &model, &line).await?,
        "supertonic" => {
            let _one = state.local.lock().await;
            supertonic(Some(&app), &data_dir(), &voice, &line).await?
        }
        _ => return Err("Unknown voice engine".into()),
    };
    // ponytail: cache tidak pernah dipangkas (±3 MB per video); hapus folder `speech` bila membesar.
    std::fs::create_dir_all(&cache).map_err(text)?;
    let part = file.with_extension(uuid::Uuid::new_v4().to_string());
    std::fs::write(&part, &pcm).and_then(|_| std::fs::rename(&part, &file)).map_err(text)?;
    Ok(Response::new(pcm))
}

async fn convert(pcm: Vec<u8>, rate: u32, tempo: f32) -> Result<Vec<u8>, String> {
    let mut child = ffmpeg()?
        .args(["-f", "s16le", "-ar", &rate.to_string(), "-ac", "1", "-i", "-", "-af", &format!("atempo={tempo:.4}"), "-ar", RATE, "-f", "s16le", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(text)?;
    let mut stdin = child.stdin.take().ok_or("No stdin")?;
    // Ditulis bersamaan dengan pembacaan supaya pipa tidak saling menunggu.
    let (_, out) = tokio::join!(async move { let _ = stdin.write_all(&pcm).await; }, child.wait_with_output());
    let out = out.map_err(text)?;
    if out.status.success() { Ok(out.stdout) } else { Err(format!("FFmpeg: {}", String::from_utf8_lossy(&out.stderr).trim())) }
}

/// Samakan sample rate dan tempo satu kalimat.
#[tauri::command]
pub async fn video_convert(request: Request<'_>) -> Result<Response, String> {
    let rate = header(&request, "x-rate")?.parse().map_err(text)?;
    let tempo: f32 = header(&request, "x-tempo")?.parse().map_err(text)?;
    if !(0.5..=2.0).contains(&tempo) {
        return Err("Invalid tempo".into());
    }
    convert(raw(&request)?.to_vec(), rate, tempo).await.map(Response::new)
}

// ---------- Musik latar ----------

#[tauri::command]
pub async fn video_music(musik: crate::musik::Musik, total: f32, scenes: Vec<f32>, speech: Vec<(f32, f32)>) -> Result<Response, String> {
    tauri::async_runtime::spawn_blocking(move || crate::musik::play(&musik, total, &scenes, &speech)).await.map(Response::new).map_err(text)
}

// ---------- Rekaman sendiri ----------

/// Rekaman lebih panjang dari ini pasti salah berkas: satu video paling lama 90 detik.
const MAX_RECORDING: usize = 300;

fn recording_file(root: &Path, id: &str) -> Result<PathBuf, String> {
    uuid::Uuid::parse_str(id).map_err(|_| "Invalid recording")?;
    Ok(root.join("recordings").join(format!("{id}.pcm")))
}

async fn import(root: &Path, source: &Path) -> Result<String, String> {
    if !source.is_absolute() || !source.is_file() {
        return Err(tr("Berkas rekaman tidak ditemukan.", "The recording file was not found.").into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let file = recording_file(root, &id)?;
    // Hanya protokol `file`: berkas media tidak boleh menyuruh FFmpeg membuka alamat lain.
    let out = ffmpeg()?
        .args(["-nostdin", "-protocol_whitelist", "file", "-t", &(MAX_RECORDING + 1).to_string(), "-i"])
        .arg(source)
        .args(["-map", "0:a:0", "-af", "highpass=f=70", "-ac", "1", "-ar", RATE, "-f", "s16le", "-"])
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(text)?;
    if !out.status.success() || out.stdout.len() < 88_200 {
        return Err(tr("Berkas ini tidak bisa dibaca sebagai audio, atau terlalu pendek.", "This file could not be read as audio, or it is too short.").into());
    }
    if out.stdout.len() > MAX_RECORDING * 88_200 {
        return Err(tr("Rekaman lebih dari 5 menit. Unggah bacaan naskahnya saja.", "The recording is longer than 5 minutes. Upload only the script reading.").into());
    }
    std::fs::create_dir_all(root.join("recordings")).map_err(text)?;
    std::fs::write(file, out.stdout).map_err(text)?;
    Ok(id)
}

/// Salin rekaman pengguna sebagai PCM 16-bit mono 44,1 kHz; berkas aslinya tidak diubah.
#[tauri::command]
pub async fn video_recording_import(path: String) -> Result<String, String> {
    import(&data_dir(), Path::new(&path)).await
}

#[tauri::command(async)]
pub fn video_recording(id: String) -> Result<Response, String> {
    let pcm = std::fs::read(recording_file(&data_dir(), &id)?);
    pcm.map(Response::new).map_err(|_| tr("Rekaman tidak ditemukan lagi. Unggah ulang berkasnya.", "The recording is no longer available. Upload the file again.").into())
}

#[tauri::command(async)]
pub fn video_recording_delete(id: String) -> Result<(), String> {
    let _ = std::fs::remove_file(recording_file(&data_dir(), &id)?);
    Ok(())
}

// ---------- Render ----------

/// (nama untuk UI, argumen sebelum input, akhir rantai filter, argumen encoder)
type Encoder = (&'static str, &'static [&'static str], &'static str, &'static [&'static str]);
const GPU: &[Encoder] = &[
    #[cfg(target_os = "macos")]
    ("Apple", &[], "format=yuv420p", &["-c:v", "h264_videotoolbox", "-q:v", "65"]),
    #[cfg(not(target_os = "macos"))]
    ("NVIDIA", &[], "format=yuv420p", &["-c:v", "h264_nvenc", "-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", "23", "-b:v", "0"]),
    #[cfg(windows)]
    ("AMD", &[], "format=yuv420p", &["-c:v", "h264_amf", "-rc", "cqp", "-qp_i", "20", "-qp_p", "20"]),
    #[cfg(windows)]
    ("Intel", &[], "format=nv12", &["-c:v", "h264_qsv", "-global_quality", "20"]),
    #[cfg(target_os = "linux")]
    ("VAAPI", &["-vaapi_device", "/dev/dri/renderD128"], "format=nv12,hwupload", &["-c:v", "h264_vaapi", "-qp", "20"]),
];
const CPU: Encoder = ("", &[], "format=yuv420p", &["-c:v", "libx264", "-preset", "veryfast", "-crf", "18"]);

/// Encoder bisa tercantum di FFmpeg tetapi GPU-nya tidak ada, jadi dicoba dulu dengan beberapa gambar.
async fn works(&(_, before, filter, codec): &Encoder, size: &str) -> bool {
    let Ok(mut cmd) = ffmpeg() else { return false };
    cmd.args(before).args(["-f", "lavfi", "-i", &format!("color=size={size}:rate=30"), "-frames:v", "3", "-vf", filter]).args(codec).args(["-f", "null", "-"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    matches!(tokio::time::timeout(Duration::from_secs(8), cmd.status()).await, Ok(Ok(status)) if status.success())
}

async fn encoder(size: &str) -> Encoder {
    for gpu in GPU {
        if works(gpu, size).await { return *gpu; }
    }
    CPU
}

async fn start(wav: &[u8], (gpu, before, filter, codec): Encoder) -> Result<Render, String> {
    // Sisakan setengah inti prosesor untuk aplikasi lain saat GPU tidak tersedia.
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1)).to_string();
    let dir = tempfile::tempdir().map_err(text)?;
    std::fs::write(dir.path().join("a.wav"), wav).map_err(text)?;
    let log = std::fs::File::create(dir.path().join("log")).map_err(text)?;
    let mut child = ffmpeg()?
        .current_dir(dir.path())
        .args(before)
        .args(["-f", "image2pipe", "-c:v", "mjpeg", "-framerate", "30", "-i", "pipe:0", "-i", "a.wav", "-map", "0:v", "-map", "1:a"])
        .args(["-vf", &format!("scale=in_color_matrix=bt601:in_range=pc:out_color_matrix=bt709:out_range=tv,{filter}")])
        .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"])
        .args(codec)
        .args(["-threads", &threads])
        .args(["-af", "loudnorm=I=-14:TP=-1.5", "-ar", "48000", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "a.mp4"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(text)?;
    let stdin = child.stdin.take().ok_or("No stdin")?;
    Ok(Render { id: uuid::Uuid::new_v4().to_string(), gpu, child, stdin, dir })
}

fn render_error(dir: &Path) -> String {
    let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    let tail: String = log.trim().chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect();
    trf!("FFmpeg gagal merender: {}", "FFmpeg could not render: {}", tail)
}

async fn finish(render: Render, target: &Path, srt: &str) -> Result<(), String> {
    let Render { mut child, stdin, dir, .. } = render;
    drop(stdin);
    if !child.wait().await.map_err(text)?.success() {
        return Err(render_error(dir.path()));
    }
    // Salin, bukan rename: folder sementara bisa berada di disk lain.
    std::fs::copy(dir.path().join("a.mp4"), target).map_err(text)?;
    std::fs::write(target.with_extension("srt"), srt).map_err(text)
}

#[tauri::command]
pub async fn video_render_start(state: State<'_, Video>, request: Request<'_>) -> Result<(String, &'static str), String> {
    crate::db::require_unlocked()?;
    // Uji GPU pada ukuran yang akan dipakai. Ukuran MP4 mengikuti JPEG dari worker.
    let size = if header(&request, "x-orientation").ok() == Some("horizontal") { "1920x1080" } else { "1080x1920" };
    let render = start(raw(&request)?, encoder(size).await).await?;
    let started = (render.id.clone(), render.gpu);
    // Render lama (mis. halaman dimuat ulang) dihentikan lewat kill_on_drop.
    *state.render.lock().await = Some(render);
    Ok(started)
}

/// Satu atau beberapa JPEG yang disambung.
#[tauri::command]
pub async fn video_render_frames(state: State<'_, Video>, request: Request<'_>) -> Result<(), String> {
    let id = header(&request, "x-render")?;
    let mut guard = state.render.lock().await;
    let render = guard.as_mut().filter(|r| r.id == id).ok_or("Render is not running")?;
    if render.stdin.write_all(raw(&request)?).await.is_err() {
        let _ = render.child.wait().await;
        let error = render_error(render.dir.path());
        *guard = None;
        return Err(error);
    }
    Ok(())
}

#[tauri::command]
pub async fn video_render_finish(state: State<'_, Video>, id: String, name: String, srt: String) -> Result<(), String> {
    valid_name(&name)?;
    let render = state.render.lock().await.take_if(|r| r.id == id).ok_or("Render is not running")?;
    finish(render, &output_dir()?.join(format!("{name}.mp4")), &srt).await
}

#[tauri::command]
pub async fn video_render_cancel(state: State<'_, Video>, id: String) -> Result<(), String> {
    drop(state.render.lock().await.take_if(|r| r.id == id));
    Ok(())
}

// ---------- Status dan hasil ----------

#[derive(Serialize)]
pub struct Status {
    ffmpeg: bool,
    supertonic: bool,
    /// Penyedia yang kuncinya tersimpan. Nilai kuncinya tidak pernah dikirim ke halaman.
    keys: Vec<&'static str>,
    /// Folder kosong untuk sesi agent penulis naskah, supaya tidak membaca proyek pengguna.
    workspace: String,
}

#[tauri::command(async)]
pub fn video_status() -> Result<Status, String> {
    crate::db::require_unlocked()?;
    let root = data_dir();
    let workspace = root.join("agent");
    std::fs::create_dir_all(&workspace).map_err(text)?;
    Ok(Status {
        workspace: workspace.to_string_lossy().into_owned(),
        ffmpeg: ffmpeg_path().is_some(),
        supertonic: root.join(ENGINE.0).is_dir() && root.join(MODEL.0).is_dir(),
        keys: ["claude", "openai", "gemini", "custom", "elevenlabs"].into_iter().filter(|id| key(id).is_some()).collect(),
    })
}

#[tauri::command(async)]
pub fn video_results() -> Result<Vec<String>, String> {
    let mut files: Vec<_> = std::fs::read_dir(output_dir()?)
        .map_err(text)?
        .flatten()
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.file_name().to_str()?.strip_suffix(".mp4")?.to_string())))
        .filter(|(_, name)| valid_name(name).is_ok())
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    Ok(files.into_iter().take(12).map(|(_, name)| name).collect())
}

/// Putar hasil di pemutar bawaan sistem; tanpa nama, buka foldernya.
#[tauri::command(async)]
pub fn video_open(app: AppHandle, name: Option<String>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let mut path = output_dir()?;
    if let Some(name) = name {
        valid_name(&name)?;
        path.push(format!("{name}.mp4"));
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(status: u16, body: &str) -> Failure {
        Failure { status, body: body.into() }
    }

    #[test]
    fn only_an_exhausted_quota_switches_to_supertonic() {
        assert_eq!(failure(402, r#"{"detail":{"type":"payment_required","code":"insufficient_credits","message":"x"}}"#).message("ElevenLabs"), QUOTA);
        assert_eq!(failure(401, r#"{"detail":{"status":"quota_exceeded","message":"x"}}"#).message("ElevenLabs"), QUOTA);
        // Kunci salah, suara berbayar, dan batas laju harus terlihat sebagai galat biasa.
        for (status, body) in [
            (401, r#"{"detail":{"status":"invalid_api_key","message":"Invalid API key"}}"#),
            (402, r#"{"detail":{"code":"paid_plan_required","message":"Upgrade"}}"#),
            (429, r#"{"detail":{"code":"rate_limit_exceeded","message":"Slow down"}}"#),
            (500, "oops"),
        ] {
            assert!(!failure(status, body).message("ElevenLabs").contains(QUOTA), "{body}");
        }
    }

    #[test]
    fn refused_voices_say_what_to_do() {
        let plan = "Library";
        let permission = "Text to Speech";
        for (status, body, hint) in [
            (402, r#"{"detail":{"type":"payment_required","code":"paid_plan_required","message":"Upgrade"}}"#, plan),
            (403, r#"{"detail":{"code":"voice_access_denied","message":"No"}}"#, plan),
            (401, r#"{"detail":{"status":"missing_permissions","message":"No"}}"#, permission),
            (403, r#"{"detail":{"code":"insufficient_permissions","message":"No"}}"#, permission),
        ] {
            assert!(failure(status, body).message("ElevenLabs").contains(hint), "{body}");
        }
        // Penyedia naskah juga memakai 402, tetapi bukan soal suara.
        assert!(!failure(402, r#"{"error":{"message":"Insufficient credits"}}"#).message("OpenRouter").contains(plan));
        let name = |v: Value| voice(&v).unwrap().name;
        assert_eq!(name(json!({ "voice_id": "a", "name": "Budi", "sharing": { "status": "copied" } })), "Budi (Library)");
        assert_eq!(name(json!({ "voice_id": "a", "name": "Sari", "sharing": null })), "Sari");
    }

    #[test]
    fn result_names_cannot_leave_the_folder() {
        assert!(valid_name("langit-biru-261224").is_ok());
        for bad in ["", "../a", "a/b", "a\\b", "a.b", "C:a"] {
            assert!(valid_name(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn elevenlabs_request_and_quota_response() {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (status, body) in [("200 OK", "PCM!"), ("402 Payment Required", r#"{"detail":{"code":"insufficient_credits"}}"#)] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut head, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" { break; }
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") { length = n.trim().parse().unwrap(); }
                    head += &line;
                }
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                assert!(head.starts_with("POST /v1/text-to-speech/abc123?output_format=pcm_24000 "), "{head}");
                assert!(head.contains("xi-api-key: kunci"));
                assert_eq!(serde_json::from_slice::<Value>(&sent).unwrap(), json!({ "text": "Halo.", "model_id": "eleven_multilingual_v2" }));
                write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let ask = || eleven(&base, "kunci", "abc123", "eleven_multilingual_v2", "Halo.");
        assert_eq!(ask().await.unwrap(), b"PCM!");
        assert_eq!(ask().await.unwrap_err(), QUOTA);
        server.join().unwrap();
        assert!(eleven(&base, "kunci", "../x", "m", "Halo.").await.is_err());
    }

    /// Mengunduh ±155 MB dan butuh FFmpeg: `cargo test video:: -- --ignored`.
    /// `VANTA_VIDEO_TEST_DIR` memakai unduhan yang sudah ada.
    #[test]
    fn recording_ids_cannot_leave_the_folder() {
        assert!(recording_file(Path::new("/x"), &uuid::Uuid::new_v4().to_string()).is_ok());
        for id in ["", "../speech/a", "/etc/passwd"] {
            assert!(recording_file(Path::new("/x"), id).is_err(), "{id}");
        }
    }

    /// Perlu FFmpeg.
    #[tokio::test]
    #[ignore]
    async fn recordings_are_decoded_to_mono_pcm() {
        let temp = tempfile::tempdir().unwrap();
        for name in ["a.mp3", "a.m4a", "a.ogg", "suara saya.wav"] {
            let file = temp.path().join(name);
            assert!(ffmpeg().unwrap().args(["-f", "lavfi", "-i", "sine=frequency=300:duration=2:sample_rate=48000", "-ac", "2"]).arg(&file).status().await.unwrap().success());
            let id = import(temp.path(), &file).await.unwrap();
            let seconds = std::fs::metadata(recording_file(temp.path(), &id).unwrap()).unwrap().len() as f32 / 88200.0;
            assert!((seconds - 2.0).abs() < 0.15, "{name}: {seconds}");
        }
        let notes = temp.path().join("catatan.mp3");
        std::fs::write(&notes, "bukan audio").unwrap();
        assert!(import(temp.path(), &notes).await.is_err());
        assert!(import(temp.path(), Path::new("relatif.mp3")).await.is_err());
    }

    #[tokio::test]
    #[ignore]
    async fn supertonic_speech_renders_to_mp4() {
        let temp = tempfile::tempdir().unwrap();
        let root = std::env::var_os("VANTA_VIDEO_TEST_DIR").map_or(temp.path().to_path_buf(), PathBuf::from);
        let pcm = supertonic(None, &root, "0", "Kenapa langit siang berwarna biru?").await.unwrap();
        let fast = convert(pcm.clone(), 44100, 1.2).await.unwrap();
        let ratio = pcm.len() as f32 / fast.len() as f32;
        assert!((ratio - 1.2).abs() < 0.05, "{ratio}");

        let mut wav = Vec::new();
        for part in [&b"RIFF"[..], &(36 + fast.len() as u32).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(),
            &44100u32.to_le_bytes(), &88200u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &(fast.len() as u32).to_le_bytes(), &fast] {
            wav.extend_from_slice(part);
        }
        let jpeg = ffmpeg().unwrap().args(["-f", "lavfi", "-i", "testsrc=size=1080x1920", "-frames:v", "1", "-f", "mjpeg", "-"]).output().await.unwrap().stdout;
        // Jalur prosesor selalu diuji, dan GPU bila komputer ini punya.
        for (i, used) in [CPU, encoder("1080x1920").await].into_iter().enumerate() {
            let mut render = start(&wav, used).await.unwrap();
            for _ in 0..30 {
                render.stdin.write_all(&jpeg).await.unwrap();
            }
            let target = temp.path().join(format!("hasil{i}.mp4"));
            finish(render, &target, "1\n").await.unwrap();
            assert!(std::fs::metadata(&target).unwrap().len() > 10_000, "{}", used.0);
            assert!(target.with_extension("srt").is_file());
        }
    }
}
