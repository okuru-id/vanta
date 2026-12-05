// Pet Codex (format codex-pets.net / Petdex): folder berisi `pet.json` dan spritesheet
// (192×208 per sel, 8 kolom, 9 atau 11 baris). Vanta membaca pet di folder pet Codex
// (`$CODEX_HOME/pets`, bawaan `~/.codex/pets`) dan pet yang diimpor ke folder konfigurasi Vanta.

use crate::i18n::tr;
use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Batas ukuran spritesheet dan pet.json; spritesheet asli biasanya < 2 MB.
const MAX_SHEET: u64 = 16 * 1024 * 1024;
const MAX_JSON: u64 = 256 * 1024;
const SHEETS: [&str; 3] = ["webp", "png", "gif"];

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PetInfo {
    /// `codex:<folder>` atau `vanta:<folder>`.
    pub id: String,
    pub name: String,
    pub description: String,
    /// Bisa dihapus dari Vanta (hanya pet yang diimpor).
    pub removable: bool,
}

fn codex_dir() -> Option<PathBuf> {
    let home = std::env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".codex")))?;
    Some(home.join("pets"))
}
fn vanta_dir() -> PathBuf {
    crate::profile::config_dir().join("pets")
}

/// Nama folder yang aman: huruf, angka, `-`, `_`, `.`; tanpa `..`.
fn safe_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && s != "." && s != ".." && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}
fn slug(s: &str) -> String {
    let out: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let out = out.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if out.is_empty() { "pet".into() } else { out.chars().take(60).collect() }
}

fn text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// File spritesheet sebuah pet: `spritesheetPath` di pet.json, selain itu `spritesheet.*`.
fn sheet_path(dir: &Path, meta: &Value) -> Option<PathBuf> {
    if let Some(rel) = text(meta, &["spritesheetPath", "spritesheet", "sprite"]) {
        // Hanya nama file di folder pet itu sendiri.
        let name = Path::new(&rel).file_name()?.to_str()?.to_string();
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    SHEETS.iter().map(|ext| dir.join(format!("spritesheet.{ext}"))).find(|p| p.is_file())
}

fn read_meta(dir: &Path) -> Option<Value> {
    let path = dir.join("pet.json");
    if fs::metadata(&path).ok()?.len() > MAX_JSON {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn scan(root: &Path, source: &str, removable: bool) -> Vec<PetInfo> {
    let Ok(entries) = fs::read_dir(root) else { return vec![] };
    let mut pets: Vec<PetInfo> = entries
        .flatten()
        .filter_map(|e| {
            let folder = e.file_name().to_str()?.to_string();
            let dir = e.path();
            if !safe_name(&folder) || !dir.is_dir() {
                return None;
            }
            let meta = read_meta(&dir)?;
            sheet_path(&dir, &meta)?;
            Some(PetInfo {
                id: format!("{source}:{folder}"),
                name: text(&meta, &["displayName", "name", "id"]).unwrap_or_else(|| folder.clone()),
                description: text(&meta, &["description"]).unwrap_or_default(),
                removable,
            })
        })
        .collect();
    pets.sort_by_key(|p| p.name.to_lowercase());
    pets
}

fn list_in(codex: Option<&Path>, vanta: &Path) -> Vec<PetInfo> {
    let mut pets = scan(vanta, "vanta", true);
    if let Some(c) = codex {
        pets.extend(scan(c, "codex", false));
    }
    pets
}

fn resolve(id: &str, codex: Option<&Path>, vanta: &Path) -> Result<PathBuf, String> {
    let (source, folder) = id.split_once(':').ok_or_else(|| tr("Pet tidak dikenal", "Unknown pet").to_string())?;
    if !safe_name(folder) {
        return Err(tr("Pet tidak dikenal", "Unknown pet").into());
    }
    let root = match source {
        "vanta" => vanta.to_path_buf(),
        "codex" => codex.ok_or_else(|| tr("Folder pet Codex tidak ditemukan", "The Codex pets folder was not found").to_string())?.to_path_buf(),
        _ => return Err(tr("Pet tidak dikenal", "Unknown pet").into()),
    };
    Ok(root.join(folder))
}

fn data_url(path: &Path) -> Result<String, String> {
    let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_SHEET {
        return Err(tr("Spritesheet terlalu besar", "The spritesheet is too large").into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mime = match &bytes[..bytes.len().min(12)] {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => "image/webp",
        _ => return Err(tr("Spritesheet harus WebP, PNG, atau GIF", "The spritesheet must be WebP, PNG or GIF").into()),
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Isi pet yang akan diimpor: pet.json dan spritesheet, dari folder atau zip.
struct Incoming {
    meta: Value,
    sheet: Vec<u8>,
    ext: &'static str,
    folder_hint: String,
}

fn sheet_ext(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..12)? {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'G', b'I', b'F', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => Some("webp"),
        _ => None,
    }
}

fn from_folder(dir: &Path) -> Result<Incoming, String> {
    let meta = read_meta(dir).ok_or_else(|| tr("pet.json tidak ditemukan atau tidak valid", "pet.json is missing or invalid").to_string())?;
    let path = sheet_path(dir, &meta).ok_or_else(|| tr("Spritesheet tidak ditemukan di folder pet", "No spritesheet in the pet folder").to_string())?;
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_SHEET {
        return Err(tr("Spritesheet terlalu besar", "The spritesheet is too large").into());
    }
    let sheet = fs::read(&path).map_err(|e| e.to_string())?;
    let ext = sheet_ext(&sheet).ok_or_else(|| tr("Spritesheet harus WebP, PNG, atau GIF", "The spritesheet must be WebP, PNG or GIF").to_string())?;
    let folder_hint = dir.file_name().and_then(|n| n.to_str()).unwrap_or("pet").to_string();
    Ok(Incoming { meta, sheet, ext, folder_hint })
}

/// Zip dari codex-pets.net / Petdex: pet.json dan spritesheet, boleh di dalam satu subfolder.
/// Hanya dua file itu yang dibaca (berdasarkan nama file); entri lain diabaikan.
fn from_zip(path: &Path) -> Result<Incoming, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| trf!("Zip tidak valid: {e}", "Invalid zip: {e}"))?;
    let base = |name: &str| name.rsplit(['/', '\\']).next().unwrap_or(name).to_string();
    let read = |zip: &mut zip::ZipArchive<fs::File>, i: usize, max: u64| -> Result<Vec<u8>, String> {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.size() > max {
            return Err(tr("File di dalam zip terlalu besar", "A file in the zip is too large").into());
        }
        let mut buf = Vec::new();
        entry.take(max + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if buf.len() as u64 > max {
            return Err(tr("File di dalam zip terlalu besar", "A file in the zip is too large").into());
        }
        Ok(buf)
    };
    let names: Vec<String> = (0..zip.len()).map(|i| zip.by_index_raw(i).ok().and_then(|e| e.name().ok().map(|n| n.into_owned())).unwrap_or_default()).collect();
    let json_at = names
        .iter()
        .position(|n| base(n) == "pet.json" && !n.starts_with("__MACOSX"))
        .ok_or_else(|| tr("pet.json tidak ada di dalam zip", "The zip has no pet.json").to_string())?;
    let meta: Value = serde_json::from_slice(&read(&mut zip, json_at, MAX_JSON)?).map_err(|_| tr("pet.json tidak valid", "pet.json is invalid").to_string())?;
    let wanted = text(&meta, &["spritesheetPath", "spritesheet", "sprite"]).map(|s| base(&s));
    let sheet_at = names
        .iter()
        .position(|n| !n.starts_with("__MACOSX") && Some(base(n)) == wanted)
        .or_else(|| {
            names.iter().position(|n| {
                let b = base(n);
                !n.starts_with("__MACOSX") && SHEETS.iter().any(|ext| b == format!("spritesheet.{ext}"))
            })
        })
        .ok_or_else(|| tr("Spritesheet tidak ada di dalam zip", "The zip has no spritesheet").to_string())?;
    let sheet = read(&mut zip, sheet_at, MAX_SHEET)?;
    let ext = sheet_ext(&sheet).ok_or_else(|| tr("Spritesheet harus WebP, PNG, atau GIF", "The spritesheet must be WebP, PNG or GIF").to_string())?;
    let folder_hint = path.file_stem().and_then(|n| n.to_str()).unwrap_or("pet").to_string();
    Ok(Incoming { meta, sheet, ext, folder_hint })
}

fn import_into(source: &Path, vanta: &Path) -> Result<PetInfo, String> {
    let inc = if source.is_dir() {
        from_folder(source)?
    } else if source.file_name().and_then(|n| n.to_str()) == Some("pet.json") {
        from_folder(source.parent().ok_or_else(|| tr("Folder pet tidak valid", "Invalid pet folder").to_string())?)?
    } else {
        from_zip(source)?
    };
    let name = text(&inc.meta, &["displayName", "name", "id"]).unwrap_or_else(|| inc.folder_hint.clone());
    let base = slug(&text(&inc.meta, &["id"]).unwrap_or_else(|| inc.folder_hint.clone()));
    fs::create_dir_all(vanta).map_err(|e| e.to_string())?;
    // Pet dengan id yang sama diganti versi barunya.
    let dir = vanta.join(&base);
    let tmp = vanta.join(format!(".{base}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut meta = inc.meta;
    let sheet_name = format!("spritesheet.{}", inc.ext);
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("spritesheetPath".into(), Value::String(sheet_name.clone()));
    }
    let write = || -> std::io::Result<()> {
        fs::write(tmp.join(&sheet_name), &inc.sheet)?;
        fs::write(tmp.join("pet.json"), serde_json::to_vec_pretty(&meta).unwrap_or_default())?;
        let _ = fs::remove_dir_all(&dir);
        fs::rename(&tmp, &dir)
    };
    if let Err(e) = write() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e.to_string());
    }
    Ok(PetInfo {
        id: format!("vanta:{base}"),
        name,
        description: text(&meta, &["description"]).unwrap_or_default(),
        removable: true,
    })
}

/// Nama pet dari slug (`holo`), tautan codex-pets.net / petscodex.com, atau perintah
/// `npx codex-pets add holo` / `npx petscodex install holo`.
fn pet_slug(input: &str) -> Option<String> {
    let s = input.trim();
    let candidate = if let Some(at) = s.find("/api/pets/").or_else(|| s.find("/pets/")) {
        let rest = &s[at..];
        rest.trim_start_matches("/api/pets/").trim_start_matches("/pets/").split(['/', '?', '#', '"', '\'', ' ']).next()?
    } else if let Some(at) = s.find("codex-pets add ") {
        s[at + "codex-pets add ".len()..].split_whitespace().next()?
    } else if let Some(at) = s.find("petscodex install ") {
        s[at + "petscodex install ".len()..].split_whitespace().find(|w| !w.starts_with('-'))?
    } else {
        s
    };
    let valid = !candidate.is_empty()
        && candidate.len() <= 80
        && candidate.split('-').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    valid.then(|| candidate.to_string())
}

/// Pasang dari zip pet yang sudah diunduh ke `<codex>/pets/<id>`, seperti CLI `codex-pets`:
/// pet.json (id harus sama) dan spritesheet.webp di akar zip.
fn install_codex_zip(bytes: &[u8], slug: &str, codex: &Path) -> Result<PetInfo, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| trf!("Unduhan bukan zip pet: {e}", "The download is not a pet zip: {e}"))?;
    let mut take = |name: &str, max: u64| -> Result<Vec<u8>, String> {
        let entry = zip.by_name(name).map_err(|_| trf!("Unduhan tidak berisi {name}", "The download has no {name}"))?;
        let mut buf = Vec::new();
        entry.take(max + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if buf.len() as u64 > max {
            return Err(trf!("{name} terlalu besar", "{name} is too large"));
        }
        Ok(buf)
    };
    let json = take("pet.json", MAX_JSON)?;
    let sheet = take("spritesheet.webp", MAX_SHEET)?;
    save_codex_pet(json, sheet, slug, codex)
}

/// Simpan pet.json (id harus sama) dan spritesheet.webp ke `<codex>/pets/<slug>`.
fn save_codex_pet(json: Vec<u8>, sheet: Vec<u8>, slug: &str, codex: &Path) -> Result<PetInfo, String> {
    let meta: Value = serde_json::from_slice(&json).map_err(|_| tr("pet.json tidak valid", "pet.json is invalid").to_string())?;
    if text(&meta, &["id"]).as_deref() != Some(slug) {
        return Err(tr("Id di pet.json tidak sama dengan pet yang diminta", "The id in pet.json does not match the requested pet").into());
    }
    if sheet_ext(&sheet) != Some("webp") {
        return Err(tr("Spritesheet harus WebP", "The spritesheet must be WebP").into());
    }
    let dir = codex.join(slug);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("pet.json"), &json).map_err(|e| e.to_string())?;
    fs::write(dir.join("spritesheet.webp"), &sheet).map_err(|e| e.to_string())?;
    Ok(PetInfo {
        id: format!("codex:{slug}"),
        name: text(&meta, &["displayName", "name"]).unwrap_or_else(|| slug.to_string()),
        description: text(&meta, &["description"]).unwrap_or_default(),
        removable: false,
    })
}

/// Ambil isi URL; `None` jika 404. Ukuran dibatasi `max`.
async fn fetch(client: &reqwest::Client, url: &str, site: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
    let res = client.get(url).send().await.map_err(|e| trf!("Tidak bisa menghubungi {site}: {e}", "Could not reach {site}: {e}"))?;
    match res.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        code => return Err(trf!("{site} menjawab HTTP {code}", "{site} answered HTTP {code}")),
    }
    if res.content_length().is_some_and(|n| n > max) {
        return Err(tr("Unduhan terlalu besar", "The download is too large").into());
    }
    let bytes = res.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(tr("Unduhan terlalu besar", "The download is too large").into());
    }
    Ok(Some(bytes.to_vec()))
}

/// Repo GitHub di balik petscodex.com (sama dengan CLI `petscodex`).
const PETSCODEX_RAW: &str = "https://raw.githubusercontent.com/mn8821236/petscodex/main";

/// Pasang pet berdasarkan nama ke folder pet Codex (Codex juga melihatnya).
/// Dicari di codex-pets.net, lalu petscodex.com; tautan petscodex.com langsung ke sana.
#[tauri::command]
pub async fn pet_install(name: String) -> Result<PetInfo, String> {
    let slug = pet_slug(&name).ok_or_else(|| tr("Nama pet tidak valid. Contoh: holo, atau tautan halaman pet di codex-pets.net / petscodex.com", "Invalid pet name. For example: holo, or the link to a pet's page on codex-pets.net / petscodex.com").to_string())?;
    let codex = codex_dir().ok_or_else(|| tr("Folder home tidak ditemukan", "The home folder was not found").to_string())?;
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("Vanta/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    if !name.contains("petscodex") {
        let url = format!("https://codex-pets.net/api/pets/{slug}/download");
        if let Some(bytes) = fetch(&client, &url, "codex-pets.net", MAX_SHEET + MAX_JSON).await? {
            return tauri::async_runtime::spawn_blocking(move || install_codex_zip(&bytes, &slug, &codex))
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    let missing = || trf!("Pet \"{slug}\" tidak ada di codex-pets.net maupun petscodex.com", "There is no pet \"{slug}\" on codex-pets.net or petscodex.com");
    let json = fetch(&client, &format!("{PETSCODEX_RAW}/{slug}/pet.json"), "petscodex.com", MAX_JSON).await?.ok_or_else(missing)?;
    let sheet = fetch(&client, &format!("{PETSCODEX_RAW}/{slug}/spritesheet.webp"), "petscodex.com", MAX_SHEET).await?.ok_or_else(missing)?;
    tauri::async_runtime::spawn_blocking(move || save_codex_pet(json, sheet, &slug, &codex))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn pets_list() -> Vec<PetInfo> {
    list_in(codex_dir().as_deref(), &vanta_dir())
}

/// Spritesheet sebagai data URL, agar tidak perlu protokol aset.
#[tauri::command]
pub async fn pet_sheet(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = resolve(&id, codex_dir().as_deref(), &vanta_dir())?;
        let meta = read_meta(&dir).ok_or_else(|| tr("pet.json tidak ditemukan", "pet.json was not found").to_string())?;
        data_url(&sheet_path(&dir, &meta).ok_or_else(|| tr("Spritesheet tidak ditemukan", "The spritesheet was not found").to_string())?)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Impor dari zip, folder, atau pet.json ke folder pet Vanta.
#[tauri::command]
pub async fn pet_import(path: String) -> Result<PetInfo, String> {
    tauri::async_runtime::spawn_blocking(move || import_into(Path::new(&path), &vanta_dir()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn pet_remove(id: String) -> Result<(), String> {
    if !id.starts_with("vanta:") {
        return Err(tr("Hanya pet yang diimpor ke Vanta yang bisa dihapus", "Only pets imported into Vanta can be removed").into());
    }
    let dir = resolve(&id, None, &vanta_dir())?;
    fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 fake";

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vanta-pets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn pet_names_from_slug_link_or_command() {
        assert_eq!(pet_slug("holo").as_deref(), Some("holo"));
        assert_eq!(pet_slug(" tiny-dino ").as_deref(), Some("tiny-dino"));
        assert_eq!(pet_slug("npx codex-pets add holo").as_deref(), Some("holo"));
        assert_eq!(pet_slug("https://codex-pets.net/pets/holo").as_deref(), Some("holo"));
        assert_eq!(pet_slug("curl -L \"https://codex-pets.net/api/pets/holo/download?v=1\" -o x").as_deref(), Some("holo"));
        assert_eq!(pet_slug("https://petscodex.com/pets/cozy-turbo-granny").as_deref(), Some("cozy-turbo-granny"));
        assert_eq!(pet_slug("npx petscodex install --force tiga").as_deref(), Some("tiga"));
        assert_eq!(pet_slug("../etc"), None);
        assert_eq!(pet_slug("Holo"), None);
        assert_eq!(pet_slug(""), None);
    }

    #[test]
    fn lists_codex_pets_and_imports_a_zip() {
        let root = tmp("list");
        let codex = root.join("codex");
        let vanta = root.join("vanta");
        let cat = codex.join("space-cat");
        fs::create_dir_all(&cat).unwrap();
        fs::write(cat.join("pet.json"), r#"{"id":"space-cat","displayName":"Space Cat","description":"Meow","spritesheetPath":"spritesheet.webp"}"#).unwrap();
        fs::write(cat.join("spritesheet.webp"), WEBP).unwrap();
        // Folder tanpa spritesheet dilewati.
        fs::create_dir_all(codex.join("broken")).unwrap();
        fs::write(codex.join("broken/pet.json"), "{}").unwrap();

        let pets = list_in(Some(&codex), &vanta);
        assert_eq!(pets.len(), 1);
        assert_eq!(pets[0].id, "codex:space-cat");
        assert_eq!(pets[0].name, "Space Cat");
        assert!(data_url(&sheet_path(&resolve("codex:space-cat", Some(&codex), &vanta).unwrap(), &read_meta(&cat).unwrap()).unwrap())
            .unwrap()
            .starts_with("data:image/webp;base64,"));
        assert!(resolve("codex:../x", Some(&codex), &vanta).is_err());

        // Zip dengan subfolder dan entri yang mencoba keluar folder.
        let zip_path = root.join("Robo Dog.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        w.start_file("robo-dog/pet.json", opt).unwrap();
        w.write_all(br#"{"displayName":"Robo Dog"}"#).unwrap();
        w.start_file("robo-dog/spritesheet.webp", opt).unwrap();
        w.write_all(WEBP).unwrap();
        w.start_file("../evil.txt", opt).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        let pet = import_into(&zip_path, &vanta).unwrap();
        assert_eq!(pet.id, "vanta:robo-dog");
        assert!(vanta.join("robo-dog/spritesheet.webp").is_file());
        assert!(!root.join("evil.txt").exists());
        let pets = list_in(Some(&codex), &vanta);
        assert_eq!(pets.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["vanta:robo-dog", "codex:space-cat"]);

        // Impor ulang mengganti; folder juga bisa diimpor.
        assert_eq!(import_into(&cat, &vanta).unwrap().id, "vanta:space-cat");
        assert!(import_into(&root, &vanta).is_err());

        // Zip dari codex-pets.net dipasang ke folder pet Codex; id harus cocok.
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        w.start_file("pet.json", opt).unwrap();
        w.write_all(br#"{"id":"holo","displayName":"Holo","spritesheetPath":"spritesheet.webp"}"#).unwrap();
        w.start_file("spritesheet.webp", opt).unwrap();
        w.write_all(WEBP).unwrap();
        let bytes = w.finish().unwrap().into_inner();
        assert!(install_codex_zip(&bytes, "other", &codex).is_err());
        assert_eq!(install_codex_zip(&bytes, "holo", &codex).unwrap().id, "codex:holo");
        assert!(list_in(Some(&codex), &vanta).iter().any(|p| p.id == "codex:holo"));
        let _ = fs::remove_dir_all(root);
    }
}
