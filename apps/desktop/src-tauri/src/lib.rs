use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use ocsm_core::installer::state_key;
use ocsm_core::model::{
    Catalog, CatalogSource, CatalogStats, ScanFinding, ScanReport, Severity, SkillEntry, SourceRef,
    TrustLevel,
};
use ocsm_core::paths::{
    global_skill_roots, global_skills_dir, opencode_cli_candidates, project_skill_roots,
    resolve_global_config_dir, system_skill_roots,
};
use ocsm_core::prompt::{build_prompt_bundle, PromptBundle};
use ocsm_core::{
    check_installed_modifications, find_conflicts, install_skill as core_install, load_state,
    uninstall_skill, InstallOptions, InstalledSkill, ModificationReport,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

const BUNDLED_CATALOG: &str = include_str!("../../../../catalog-dist/catalog.json");
const BUNDLED_SIGNATURE: &str = include_str!("../../../../catalog-dist/catalog.json.sig");
const BUNDLED_MCP_CATALOG: &str = include_str!("../../../../catalog-dist/mcp-catalog.json");
const BUNDLED_MCP_SIGNATURE: &str = include_str!("../../../../catalog-dist/mcp-catalog.json.sig");
const CATALOG_PUBLIC_KEY_B64: &str = "8I3rtKn7M9DpyV3jzVrlwpxS91RB1C+HnkqY75F+Gmk=";

// Public GitHub repository of the project.
const DEFAULT_CATALOG_BASE_URL: &str =
    "https://raw.githubusercontent.com/dengi4254-stack/opencode-skills-manager/main/catalog-dist";
const DEFAULT_REPO: &str = "dengi4254-stack/opencode-skills-manager";

const MAX_FILE_DOWNLOAD: u64 = 12 * 1024 * 1024;
const MAX_FILES_DOWNLOAD: usize = 350;

#[derive(Clone)]
struct Backend {
    data_dir: PathBuf,
    agent: ureq::Agent,
}

// ---------------------------------------------------------------------------
// Serialized DTOs
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default)]
    catalog_base_url: String,
    #[serde(default)]
    repo: String,
    #[serde(default = "default_true")]
    auto_refresh_catalog: bool,
    #[serde(default = "default_true")]
    show_community: bool,
    #[serde(default)]
    last_catalog_check: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            catalog_base_url: DEFAULT_CATALOG_BASE_URL.to_string(),
            repo: DEFAULT_REPO.to_string(),
            auto_refresh_catalog: true,
            show_community: true,
            last_catalog_check: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct CustomState {
    #[serde(default)]
    sources: Vec<CustomSourceRecord>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct CustomSourceRecord {
    repo: String,
    git_ref: String,
    commit: String,
    license: String,
    updated_at: String,
    skills: Vec<SkillEntry>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct CustomSourceMeta {
    repo: String,
    git_ref: String,
    commit: String,
    license: String,
    updated_at: String,
    skill_count: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct CatalogPayload {
    catalog: Catalog,
    custom_sources: Vec<CustomSourceMeta>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct OpenCodeInfo {
    detected: bool,
    version: Option<String>,
    cli_path: Option<String>,
    config_dir: String,
    skills_dir: String,
    config_exists: bool,
    skills_dir_exists: bool,
    source: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct PathsInfo {
    data_dir: String,
    global_config_dir: String,
    global_skills_dir: String,
    backup_dir: String,
    cache_dir: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    data_dir: String,
    opencode: OpenCodeInfo,
    paths: PathsInfo,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct InstalledView {
    installed: InstalledSkill,
    exists: bool,
    modified: bool,
    modification: ModificationReport,
    update_available: bool,
    primary_hash: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct InstallPlan {
    id: String,
    display_name: String,
    source_id: String,
    commit: String,
    scope: String,
    target_dir: String,
    target_exists: bool,
    owned: bool,
    modified: bool,
    modification: ModificationReport,
    conflicts: Vec<String>,
    warnings: Vec<ScanFinding>,
    requires_confirmation: bool,
    trust: TrustLevel,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct InstallOutcome {
    installed: InstalledSkill,
    backup_dir: Option<String>,
    target_dir: String,
    warnings_accepted: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct RemoveOutcome {
    removed: bool,
    backup_dir: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct RefreshOutcome {
    version: String,
    entries: usize,
    unique_ids: usize,
    verified: usize,
    scanned: usize,
    community: usize,
    signature_verified: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct CustomSourceOutcome {
    repo: String,
    commit: String,
    added: usize,
    rejected: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct ActivityEntry {
    time: String,
    kind: String,
    message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skill_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct BackupSidecar {
    id: String,
    created_at: String,
    reason: String,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    project_path: Option<String>,
    #[serde(default)]
    source: Option<String>,
    /// Install record that describes the backed-up files, so restoring also
    /// restores the app's knowledge of the installed skill.
    #[serde(default)]
    installed: Option<InstalledSkill>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct BackupFileView {
    path: String,
    size: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct BackupView {
    name: String,
    id: String,
    created_at: String,
    reason: String,
    scope: Option<String>,
    project_path: Option<String>,
    source: Option<String>,
    size_bytes: u64,
    file_count: usize,
    files: Vec<BackupFileView>,
    preview: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct RestoreBackupOutcome {
    id: String,
    target_dir: String,
    replaced_backup: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct AppUpdateInfo {
    available: bool,
    current: String,
    latest: Option<String>,
    url: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct LatestFile {
    version: String,
    sha256: String,
    size: u64,
    catalog: String,
    signature: String,
}

// ---------------------------------------------------------------------------
// Low-level helpers
// ---------------------------------------------------------------------------

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Users/Default"))
}

fn resolve_data_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("OCSM_DATA_DIR") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("OpenCodeSkillsManager");
    }
    home_dir().join(".local").join("share").join("OpenCodeSkillsManager")
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

fn verify_signature(data: &[u8], signature_b64: &str, public_key_b64: &str) -> Result<(), String> {
    let pk_bytes = base64::engine::general_purpose::STANDARD
        .decode(public_key_b64.trim())
        .map_err(|e| format!("некорректный публичный ключ каталога: {e}"))?;
    let pk: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| "публичный ключ каталога должен быть 32 байта".to_string())?;
    let vk = VerifyingKey::from_bytes(&pk).map_err(|e| format!("ошибка публичного ключа: {e}"))?;
    let sig_bytes = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|e| format!("некорректная подпись каталога: {e}"))?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "подпись каталога должна быть 64 байта".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);
    vk.verify_strict(data, &sig)
        .map_err(|_| "подпись каталога недействительна".to_string())
}

fn fetch_bytes(agent: &ureq::Agent, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let resp = agent
        .get(url)
        .set("User-Agent", "ocsm-manager/0.1")
        .call()
        .map_err(|e| format!("не удалось скачать {url}: {e}"))?;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("ошибка чтения {url}: {e}"))?;
    if buf.len() as u64 > max_bytes {
        return Err(format!("файл по адресу {url} превышает лимит {} МБ", max_bytes / 1024 / 1024));
    }
    Ok(buf)
}

fn fetch_text(agent: &ureq::Agent, url: &str, max_bytes: u64) -> Result<String, String> {
    let bytes = fetch_bytes(agent, url, max_bytes)?;
    String::from_utf8(bytes).map_err(|_| format!("файл {url} не является UTF-8"))
}

use std::io::Read;

fn system_time_iso(t: SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Utc> = t.into();
    dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Derive the original skill ID from a backup folder name (`<id>-<unix_nanos>[-<n>]`).
fn backup_name_id(name: &str) -> Option<String> {
    let is_digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let mut parts: Vec<&str> = name.split('-').collect();
    if parts.len() < 2 {
        return None;
    }
    // Conflict suffix "-1", "-2"... is only present when the preceding segment is a nanos timestamp.
    if parts.len() >= 3 {
        let last = parts[parts.len() - 1];
        let prev = parts[parts.len() - 2];
        if is_digits(last) && last.len() < 15 && is_digits(prev) && prev.len() >= 15 {
            parts.pop();
        }
    }
    let last = *parts.last()?;
    if !is_digits(last) || last.len() < 15 {
        return None;
    }
    parts.pop();
    let id = parts.join("-");
    if ocsm_core::util::is_valid_skill_id(&id) {
        Some(id)
    } else {
        None
    }
}

fn read_backup_preview(backup: &Path) -> Option<String> {
    const LIMIT: usize = 4000;
    let raw = fs::read(backup.join("SKILL.md")).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= LIMIT {
        Some(text.to_string())
    } else {
        let cut: String = text.chars().take(LIMIT).collect();
        Some(format!("{cut}\n…"))
    }
}

fn copy_dir_contents(src: &Path, dst: &Path) -> Result<(), String> {
    ocsm_core::copy_tree(src, dst).map_err(|e| e.to_string())
}

impl Backend {
    fn new() -> Result<Self, String> {
        Self::new_at(resolve_data_dir())
    }

    fn new_at(data_dir: PathBuf) -> Result<Self, String> {
        verify_signature(
            BUNDLED_CATALOG.as_bytes(),
            BUNDLED_SIGNATURE,
            CATALOG_PUBLIC_KEY_B64,
        )
        .map_err(|e| format!("встроенный каталог повреждён: {e}"))?;
        fs::create_dir_all(&data_dir).map_err(|e| format!("не удалось создать {}: {e}", data_dir.display()))?;
        fs::create_dir_all(data_dir.join("cache")).map_err(|e| e.to_string())?;
        fs::create_dir_all(data_dir.join("backups")).map_err(|e| e.to_string())?;
        fs::create_dir_all(data_dir.join("staging")).map_err(|e| e.to_string())?;
        let cache_catalog = data_dir.join("cache").join("catalog.json");
        let cache_sig = data_dir.join("cache").join("catalog.json.sig");
        // Prefer a newer, correctly signed catalog bundled with the app over an old or tampered cache.
        let bundled_cat: Catalog = serde_json::from_str(BUNDLED_CATALOG)
            .map_err(|e| format!("встроенный каталог некорректен: {e}"))?;
        let cached_raw = fs::read_to_string(&cache_catalog).ok();
        let cached_sig = fs::read_to_string(&cache_sig).ok();
        let cache_signature_ok = match (&cached_raw, &cached_sig) {
            (Some(raw), Some(sig)) => {
                verify_signature(raw.as_bytes(), sig.trim(), CATALOG_PUBLIC_KEY_B64).is_ok()
            }
            _ => false,
        };
        let cached_cat: Option<Catalog> = cached_raw
            .as_ref()
            .filter(|_| cache_signature_ok)
            .and_then(|raw| serde_json::from_str::<Catalog>(raw).ok());
        let should_write = match &cached_cat {
            None => true,
            Some(c) => {
                c.generated_at < bundled_cat.generated_at
                    || (c.generated_at == bundled_cat.generated_at && c.version != bundled_cat.version)
            }
        };
        if should_write {
            ocsm_core::atomic_write_string(&cache_catalog, BUNDLED_CATALOG)
                .map_err(|e| e.to_string())?;
            ocsm_core::atomic_write_string(&cache_sig, BUNDLED_SIGNATURE.trim())
                .map_err(|e| e.to_string())?;
        }
        // MCP catalog: verify bundled signature and prefer a newer valid cache.
        verify_signature(
            BUNDLED_MCP_CATALOG.as_bytes(),
            BUNDLED_MCP_SIGNATURE,
            CATALOG_PUBLIC_KEY_B64,
        )
        .map_err(|e| format!("встроенный каталог MCP повреждён: {e}"))?;
        let bundled_mcp: ocsm_opencode::McpCatalog = serde_json::from_str(BUNDLED_MCP_CATALOG)
            .map_err(|e| format!("встроенный каталог MCP некорректен: {e}"))?;
        let mcp_cache_path = data_dir.join("cache").join("mcp-catalog.json");
        let mcp_sig_path = data_dir.join("cache").join("mcp-catalog.json.sig");
        let cached_mcp = fs::read_to_string(&mcp_cache_path).ok().zip(fs::read_to_string(&mcp_sig_path).ok());
        let cached_mcp = cached_mcp.and_then(|(raw, sig)| {
            if verify_signature(raw.as_bytes(), sig.trim(), CATALOG_PUBLIC_KEY_B64).is_err() {
                return None;
            }
            serde_json::from_str::<ocsm_opencode::McpCatalog>(&raw).ok()
        });
        let write_mcp_bundle = match &cached_mcp {
            None => true,
            Some(c) => c.generated_at < bundled_mcp.generated_at,
        };
        if write_mcp_bundle {
            ocsm_core::atomic_write_string(&mcp_cache_path, BUNDLED_MCP_CATALOG)
                .map_err(|e| e.to_string())?;
            ocsm_core::atomic_write_string(&mcp_sig_path, BUNDLED_MCP_SIGNATURE.trim())
                .map_err(|e| e.to_string())?;
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_read(std::time::Duration::from_secs(90))
            .timeout_connect(std::time::Duration::from_secs(20))
            .build();
        Ok(Backend { data_dir, agent })
    }

    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    fn load_settings(&self) -> Settings {
        let mut s: Settings = fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        if s.catalog_base_url.trim().is_empty() && !DEFAULT_CATALOG_BASE_URL.is_empty() {
            s.catalog_base_url = DEFAULT_CATALOG_BASE_URL.to_string();
        }
        if s.repo.trim().is_empty() && !DEFAULT_REPO.is_empty() {
            s.repo = DEFAULT_REPO.to_string();
        }
        s
    }

    fn save_settings_file(&self, s: &Settings) -> Result<(), String> {
        let data = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
        ocsm_core::atomic_write(&self.settings_path(), &data)
            .map_err(|e| format!("не удалось сохранить настройки: {e}"))
    }

    fn load_main_catalog(&self) -> Result<Catalog, String> {
        let cache = self.data_dir.join("cache").join("catalog.json");
        let cache_sig = self.data_dir.join("cache").join("catalog.json.sig");
        let from_cache = fs::read_to_string(&cache)
            .ok()
            .zip(fs::read_to_string(&cache_sig).ok())
            .filter(|(raw, sig)| {
                verify_signature(raw.as_bytes(), sig.trim(), CATALOG_PUBLIC_KEY_B64).is_ok()
            });
        let (raw, sig) = match from_cache {
            Some((raw, sig)) => (raw, sig),
            None => (BUNDLED_CATALOG.to_string(), BUNDLED_SIGNATURE.trim().to_string()),
        };
        verify_signature(raw.as_bytes(), sig.trim(), CATALOG_PUBLIC_KEY_B64)?;
        let cat: Catalog = serde_json::from_str(&raw)
            .map_err(|e| format!("не удалось прочитать каталог: {e}"))?;
        cat.validate_basic()?;
        Ok(cat)
    }

    fn load_mcp_catalog(&self) -> Result<ocsm_opencode::McpCatalog, String> {
        let cache = self.data_dir.join("cache").join("mcp-catalog.json");
        let sig = self.data_dir.join("cache").join("mcp-catalog.json.sig");
        if let Some((raw, signature)) = fs::read_to_string(&cache).ok().zip(fs::read_to_string(&sig).ok()) {
            if verify_signature(raw.as_bytes(), signature.trim(), CATALOG_PUBLIC_KEY_B64).is_ok() {
                if let Ok(cat) = serde_json::from_str::<ocsm_opencode::McpCatalog>(&raw) {
                    if !cat.generated_at.is_empty() {
                        return Ok(cat);
                    }
                }
            }
        }
        verify_signature(
            BUNDLED_MCP_CATALOG.as_bytes(),
            BUNDLED_MCP_SIGNATURE,
            CATALOG_PUBLIC_KEY_B64,
        )?;
        serde_json::from_str(BUNDLED_MCP_CATALOG).map_err(|e| e.to_string())
    }

    fn refresh_mcp_catalog_sync(&self) -> Result<ocsm_opencode::McpCatalog, String> {
        let settings = self.load_settings();
        let base = settings.catalog_base_url.trim().trim_end_matches('/').to_string();
        if base.is_empty() {
            return Err("URL каталога не настроен. Укажите его в настройках приложения.".into());
        }
        let ts = unix_secs();
        let raw = fetch_bytes(&self.agent, &format!("{base}/mcp-catalog.json?ts={ts}"), 2 * 1024 * 1024)?;
        let raw_str = String::from_utf8(raw.clone()).map_err(|_| "каталог MCP не в UTF-8".to_string())?;
        let sig = fetch_text(&self.agent, &format!("{base}/mcp-catalog.json.sig?ts={ts}"), 4096)?;
        verify_signature(&raw, &sig, CATALOG_PUBLIC_KEY_B64)?;
        let catalog: ocsm_opencode::McpCatalog =
            serde_json::from_str(&raw_str).map_err(|e| format!("некорректный JSON каталога MCP: {e}"))?;
        if catalog.generated_at.trim().is_empty() || catalog.servers.is_empty() {
            return Err("каталог MCP пуст или не содержит даты сборки".into());
        }
        if let Ok(existing) = self.load_mcp_catalog() {
            if !existing.generated_at.is_empty() && catalog.generated_at < existing.generated_at {
                return Err(format!(
                    "на сервере старая версия каталога MCP ({} < {}); попробуйте позже",
                    catalog.generated_at, existing.generated_at
                ));
            }
        }
        let cache = self.data_dir.join("cache");
        fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        ocsm_core::atomic_write(&cache.join("mcp-catalog.json"), &raw)
            .map_err(|e| format!("не удалось сохранить каталог MCP: {e}"))?;
        ocsm_core::atomic_write_string(&cache.join("mcp-catalog.json.sig"), sig.trim())
            .map_err(|e| e.to_string())?;
        self.add_activity(
            "catalog",
            &format!("Каталог MCP обновлён: {} серверов", catalog.servers.len()),
            None,
        );
        Ok(catalog)
    }

    fn custom_state_path(&self) -> PathBuf {
        self.data_dir.join("custom_sources.json")
    }

    fn load_custom(&self) -> CustomState {
        fs::read_to_string(self.custom_state_path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save_custom(&self, state: &CustomState) -> Result<(), String> {
        let data = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
        ocsm_core::atomic_write(&self.custom_state_path(), &data)
            .map_err(|e| format!("не удалось сохранить источники: {e}"))
    }

    fn merged_catalog(&self) -> Result<(Catalog, Vec<CustomSourceMeta>), String> {
        let mut cat = self.load_main_catalog()?;
        let custom = self.load_custom();
        let mut metas = Vec::new();
        for rec in &custom.sources {
            for s in &rec.skills {
                let mut copy = s.clone();
                copy.source.source_id = format!("custom:{}", rec.repo);
                copy.trust = TrustLevel::Community;
                copy.source.trust = TrustLevel::Community;
                copy.primary = false;
                cat.skills.push(copy);
            }
            cat.sources.push(CatalogSource {
                id: format!("custom:{}", rec.repo),
                repo: rec.repo.clone(),
                commit: rec.commit.clone(),
                license: rec.license.clone(),
                trust: TrustLevel::Community,
                url: format!("https://github.com/{}", rec.repo),
                skill_count: rec.skills.len(),
                stars: rec
                    .skills
                    .iter()
                    .find_map(|s| s.source.stars),
            });
            metas.push(CustomSourceMeta {
                repo: rec.repo.clone(),
                git_ref: rec.git_ref.clone(),
                commit: rec.commit.clone(),
                license: rec.license.clone(),
                updated_at: rec.updated_at.clone(),
                skill_count: rec.skills.len(),
            });
        }
        // Guarantee exactly one primary variant per ID after merging custom sources.
        let mut by_id: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, s) in cat.skills.iter().enumerate() {
            by_id.entry(s.id.clone()).or_default().push(idx);
        }
        for (_id, idxs) in by_id {
            let primary_idx = idxs
                .iter()
                .copied()
                .filter(|&i| cat.skills[i].primary)
                .min_by_key(|&i| (cat.skills[i].trust.rank(), i))
                .or_else(|| idxs.iter().copied().min_by_key(|&i| (cat.skills[i].trust.rank(), i)));
            for i in idxs {
                cat.skills[i].primary = Some(i) == primary_idx;
            }
        }
        cat.skills.sort_by(|a, b| {
            let ra = ocsm_core::categories()
                .iter()
                .position(|c| c.id == a.category)
                .unwrap_or(usize::MAX);
            let rb = ocsm_core::categories()
                .iter()
                .position(|c| c.id == b.category)
                .unwrap_or(usize::MAX);
            ra.cmp(&rb)
                .then(a.id.cmp(&b.id))
                .then((!a.primary).cmp(&(!b.primary)))
                .then(a.trust.rank().cmp(&b.trust.rank()))
        });
        cat.stats = recompute_stats(&cat);
        Ok((cat, metas))
    }

    fn find_entry(&self, id: &str, source_id: &str, commit: &str) -> Result<SkillEntry, String> {
        let (cat, _) = self.merged_catalog()?;
        cat.skills
            .into_iter()
            .find(|s| s.id == id && s.source.source_id == source_id && s.source.commit == commit)
            .ok_or_else(|| "навык не найден в актуальном каталоге (обновите каталог)".to_string())
    }

    fn target_info(&self, scope: &str, project_path: Option<&str>) -> Result<(PathBuf, Option<PathBuf>, Vec<PathBuf>), String> {
        let home = home_dir();
        let xdg = std::env::var("XDG_CONFIG_HOME").ok();
        let occ = std::env::var("OPENCODE_CONFIG_DIR").ok();
        let config_dir = resolve_global_config_dir(&home, xdg.as_deref(), occ.as_deref());
        let global_root = global_skills_dir(&config_dir);
        let mut global_roots = global_skill_roots(&home, &config_dir);
        let program_data = std::env::var_os("ProgramData").map(PathBuf::from);
        global_roots.extend(system_skill_roots(program_data.as_deref()));
        if scope == "project" {
            let pp = project_path
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "не выбрана папка проекта".to_string())?;
            let project = PathBuf::from(pp);
            if !project.is_dir() {
                return Err(format!("папка проекта не найдена: {}", project.display()));
            }
            let proots = project_skill_roots(&project);
            let target = proots[0].clone();
            let mut conflict_roots: Vec<PathBuf> = proots.into_iter().skip(1).collect();
            conflict_roots.extend(global_roots);
            Ok((target, Some(project), conflict_roots))
        } else {
            let mut conflict_roots = global_roots;
            if !conflict_roots.is_empty() {
                conflict_roots.remove(0);
            }
            Ok((global_root, None, conflict_roots))
        }
    }

    fn backup_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    fn backup_data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn state_path(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    fn load_activity(&self) -> Vec<ActivityEntry> {
        fs::read_to_string(self.data_dir.join("activity.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn add_activity(&self, kind: &str, message: &str, skill_id: Option<&str>) {
        let mut list = self.load_activity();
        list.push(ActivityEntry {
            time: now_iso(),
            kind: kind.to_string(),
            message: message.to_string(),
            skill_id: skill_id.map(|s| s.to_string()),
        });
        let len = list.len();
        if len > 200 {
            list.drain(0..len - 200);
        }
        if let Ok(data) = serde_json::to_vec_pretty(&list) {
            let _ = ocsm_core::atomic_write(&self.data_dir.join("activity.json"), &data);
        }
    }

    // -----------------------------------------------------------------------
    // Backups
    // -----------------------------------------------------------------------

    fn backup_sidecar_path(&self, backup: &Path) -> PathBuf {
        let name = backup
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.backup_dir().join(format!("{name}.json"))
    }

    fn write_backup_sidecar(&self, backup: &Path, meta: &BackupSidecar) {
        if let Ok(data) = serde_json::to_vec_pretty(meta) {
            let _ = ocsm_core::atomic_write(&self.backup_sidecar_path(backup), &data);
        }
    }

    fn read_backup_sidecar(&self, backup: &Path) -> Option<BackupSidecar> {
        fs::read_to_string(self.backup_sidecar_path(backup))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
    }

    fn list_backups_sync(&self) -> Vec<BackupView> {
        let root = self.backup_dir();
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&root) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let sidecar = self.read_backup_sidecar(&path);
            let Some(id) = sidecar
                .as_ref()
                .map(|m| m.id.clone())
                .or_else(|| backup_name_id(&name))
            else {
                continue;
            };
            if !ocsm_core::util::is_valid_skill_id(&id) {
                continue;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .map(system_time_iso)
                .unwrap_or_else(now_iso);
            let mut size_bytes: u64 = 0;
            let mut file_count = 0usize;
            let mut files: Vec<BackupFileView> = Vec::new();
            for f in walkdir::WalkDir::new(&path).follow_links(false).into_iter().flatten() {
                if f.file_type().is_file() {
                    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
                    file_count += 1;
                    size_bytes = size_bytes.saturating_add(size);
                    if let Ok(rel) = f.path().strip_prefix(&path) {
                        files.push(BackupFileView {
                            path: rel.to_string_lossy().replace('\\', "/"),
                            size,
                        });
                    }
                }
            }
            files.sort_by(|a, b| a.path.cmp(&b.path));
            // A short, safe preview of SKILL.md lets the user inspect what will be restored.
            let preview = read_backup_preview(&path);
            let (created_at, reason, scope, project_path, source) = match sidecar {
                Some(m) => (
                    if m.created_at.trim().is_empty() { modified } else { m.created_at },
                    m.reason,
                    m.scope,
                    m.project_path,
                    m.source,
                ),
                None => (modified, "backup".to_string(), None, None, None),
            };
            out.push(BackupView {
                name,
                id,
                created_at,
                reason,
                scope,
                project_path,
                source,
                size_bytes,
                file_count,
                files,
                preview,
            });
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.name.cmp(&a.name)));
        out
    }

    fn validate_backup_name(name: &str) -> Result<(), String> {
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || name.contains('\0')
        {
            return Err("некорректное имя резервной копии".to_string());
        }
        Ok(())
    }

    fn backup_id(&self, backup: &Path, name: &str) -> Result<String, String> {
        if let Some(meta) = self.read_backup_sidecar(backup) {
            if ocsm_core::util::is_valid_skill_id(&meta.id) {
                return Ok(meta.id);
            }
        }
        backup_name_id(name).ok_or_else(|| {
            "не удалось определить ID навыка по имени резервной копии".to_string()
        })
    }

    /// Restore a backup into an explicit skills root. The backup itself is kept.
    fn restore_backup_into(
        &self,
        name: &str,
        root: &Path,
        scope: &str,
        project: Option<&Path>,
    ) -> Result<RestoreBackupOutcome, String> {
        Self::validate_backup_name(name)?;
        let backup = self.backup_dir().join(name);
        let meta = fs::symlink_metadata(&backup)
            .map_err(|_| format!("резервная копия не найдена: {name}"))?;
        if !meta.is_dir() {
            return Err(format!("резервная копия не является папкой: {name}"));
        }
        let id = self.backup_id(&backup, name)?;
        let restored_record = self
            .read_backup_sidecar(&backup)
            .and_then(|meta| meta.installed);
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let target = root.join(&id);
        let target_key = state_key(&target);
        let existing_record = load_state(&self.state_path())
            .ok()
            .and_then(|state| state.installs.get(&target_key).cloned());
        let mut replaced_backup: Option<String> = None;

        if target.exists() {
            fs::create_dir_all(self.backup_dir()).map_err(|e| e.to_string())?;
            let mut dest = self.backup_dir().join(format!("{id}-{}", unix_nanos()));
            let mut n = 1;
            while dest.exists() {
                dest = self.backup_dir().join(format!("{id}-{}-{n}", unix_nanos()));
                n += 1;
            }
            ocsm_core::move_path(&target, &dest).map_err(|e| {
                format!(
                    "не удалось сохранить существующий навык перед восстановлением: {e}"
                )
            })?;
            let dest_name = dest
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            self.write_backup_sidecar(
                &dest,
                &BackupSidecar {
                    id: id.clone(),
                    created_at: now_iso(),
                    reason: "restore-replace".into(),
                    scope: Some(scope.to_string()),
                    project_path: project.map(|p| p.to_string_lossy().to_string()),
                    source: existing_record.as_ref().map(|r| r.source.repo.clone()),
                    installed: existing_record,
                },
            );
            replaced_backup = Some(dest_name);
        }

        if let Err(e) = copy_dir_contents(&backup, &target) {
            let _ = fs::remove_dir_all(&target);
            if let Some(rep) = &replaced_backup {
                let rep_path = self.backup_dir().join(rep);
                let _ = ocsm_core::move_path(&rep_path, &target);
                let _ = fs::remove_file(self.backup_sidecar_path(&rep_path));
            }
            return Err(format!("не удалось восстановить резервную копию: {e}"));
        }

        // Keep the install registry in sync with the restored files.
        if let Ok(mut state) = load_state(&self.state_path()) {
            if let Some(mut rec) = restored_record {
                rec.target_dir = target.to_string_lossy().to_string();
                rec.scope = scope.to_string();
                rec.project_path = project.map(|p| p.to_string_lossy().to_string());
                state.installs.insert(target_key, rec);
            } else {
                // Unknown origin (backup created outside the app or by an older
                // version): do not keep a stale install record for this folder.
                state.installs.remove(&target_key);
            }
            ocsm_core::save_state(&self.state_path(), &state).map_err(|e| {
                format!("резервная копия восстановлена, но не удалось обновить реестр установок: {e}")
            })?;
        }

        self.add_activity(
            "restore",
            &format!(
                "Навык {id} восстановлен из резервной копии ({})",
                if scope == "project" { "проект" } else { "глобально" }
            ),
            Some(&id),
        );
        Ok(RestoreBackupOutcome {
            id,
            target_dir: target.to_string_lossy().to_string(),
            replaced_backup,
        })
    }

    fn restore_backup_sync(
        &self,
        name: &str,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<RestoreBackupOutcome, String> {
        let (root, project, _conflicts) = self.target_info(scope, project_path)?;
        self.restore_backup_into(name, &root, scope, project.as_deref())
    }

    fn delete_backup_sync(&self, name: &str) -> Result<(), String> {
        Self::validate_backup_name(name)?;
        let backup = self.backup_dir().join(name);
        if !backup.is_dir() {
            return Err(format!("резервная копия не найдена: {name}"));
        }
        fs::remove_dir_all(&backup).map_err(|e| format!("не удалось удалить копию: {e}"))?;
        let _ = fs::remove_file(self.backup_sidecar_path(&backup));
        self.add_activity("backup", &format!("Удалена резервная копия {name}"), None);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Commands implementation (sync)
    // -----------------------------------------------------------------------

    fn app_info(&self) -> AppInfo {
        let opencode = detect_opencode_info();
        let config_dir = PathBuf::from(&opencode.config_dir);
        let skills_dir = PathBuf::from(&opencode.skills_dir);
        AppInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: self.data_dir.to_string_lossy().to_string(),
            opencode,
            paths: PathsInfo {
                data_dir: self.data_dir.to_string_lossy().to_string(),
                global_config_dir: config_dir.to_string_lossy().to_string(),
                global_skills_dir: skills_dir.to_string_lossy().to_string(),
                backup_dir: self.backup_dir().to_string_lossy().to_string(),
                cache_dir: self.data_dir.join("cache").to_string_lossy().to_string(),
            },
        }
    }

    fn catalog_payload(&self) -> Result<CatalogPayload, String> {
        let (catalog, custom_sources) = self.merged_catalog()?;
        Ok(CatalogPayload {
            catalog,
            custom_sources,
        })
    }

    fn installed_views(&self) -> Result<Vec<InstalledView>, String> {
        let state = load_state(&self.state_path()).map_err(|e| e.to_string())?;
        let (cat, _) = self.merged_catalog()?;
        let mut out = Vec::new();
        for inst in state.installs.values() {
            let target = PathBuf::from(&inst.target_dir);
            let report = check_installed_modifications(&target, inst);
            let primary = cat.primary_for(&inst.id);
            let update_available = primary
                .map(|p| p.manifest_hash != inst.manifest_hash)
                .unwrap_or(false);
            out.push(InstalledView {
                installed: inst.clone(),
                exists: target.exists(),
                modified: report.modified,
                modification: report,
                update_available,
                primary_hash: primary.map(|p| p.manifest_hash.clone()),
            });
        }
        out.sort_by(|a, b| a.installed.id.cmp(&b.installed.id));
        Ok(out)
    }

    fn plan_install_sync(
        &self,
        id: &str,
        source_id: &str,
        commit: &str,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<InstallPlan, String> {
        let entry = self.find_entry(id, source_id, commit)?;
        let (root, _project, conflict_roots) = self.target_info(scope, project_path)?;
        let target = root.join(&entry.id);
        let state = load_state(&self.state_path()).map_err(|e| e.to_string())?;
        let key = state_key(&target);
        let owned = state.installs.contains_key(&key);
        let target_exists = target.exists();
        let modification = if let Some(inst) = state.installs.get(&key) {
            if target_exists {
                check_installed_modifications(&target, inst)
            } else {
                ModificationReport::default()
            }
        } else {
            ModificationReport::default()
        };
        let conflicts: Vec<String> = find_conflicts(&entry.id, &conflict_roots)
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        let warnings: Vec<ScanFinding> = entry
            .scan
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .cloned()
            .collect();
        let requires_confirmation = target_exists
            || !conflicts.is_empty()
            || !warnings.is_empty()
            || entry.trust == TrustLevel::Community
            || modification.modified;
        Ok(InstallPlan {
            id: entry.id.clone(),
            display_name: entry.display_name.clone(),
            source_id: entry.source.source_id.clone(),
            commit: entry.source.commit.clone(),
            scope: scope.to_string(),
            target_dir: target.to_string_lossy().to_string(),
            target_exists,
            owned,
            modified: modification.modified,
            modification,
            conflicts,
            warnings,
            requires_confirmation,
            trust: entry.trust,
        })
    }

    fn install_skill_sync(
        &self,
        id: &str,
        source_id: &str,
        commit: &str,
        scope: &str,
        project_path: Option<&str>,
        accept_warnings: bool,
        allow_external: bool,
        allow_modified: bool,
    ) -> Result<InstallOutcome, String> {
        let entry = self.find_entry(id, source_id, commit)?;
        if entry.files.len() > MAX_FILES_DOWNLOAD {
            return Err(format!("слишком много файлов в навыке: {}", entry.files.len()));
        }
        let (root, project, conflict_roots) = self.target_info(scope, project_path)?;
        let conflicts: Vec<String> = find_conflicts(&entry.id, &conflict_roots)
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        if !conflicts.is_empty() && !allow_external {
            return Err(format!(
                "КОНФЛИКТ_ID: навык '{}' уже существует в другом месте: {}",
                entry.id,
                conflicts.join("; ")
            ));
        }

        let staging = self
            .data_dir
            .join("staging")
            .join(format!("{}-{}", entry.id, unix_nanos()));
        fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

        let download_result = (|| -> Result<(), String> {
            for f in &entry.files {
                let url = ocsm_core::prompt::raw_file_url(&entry, &f.path);
                let bytes = fetch_bytes(&self.agent, &url, MAX_FILE_DOWNLOAD)?;
                if bytes.len() as u64 != f.size {
                    return Err(format!(
                        "размер файла {} не совпадает: ожидалось {}, получено {}",
                        f.path,
                        f.size,
                        bytes.len()
                    ));
                }
                if !sha256_hex(&bytes).eq_ignore_ascii_case(&f.sha256) {
                    return Err(format!("SHA-256 файла {} не совпадает", f.path));
                }
                let dst = ocsm_core::util::safe_join(&staging, &f.path)?;
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&dst, bytes).map_err(|e| e.to_string())?;
            }
            Ok(())
        })();

        if let Err(e) = download_result {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }

        let previous_record = load_state(&self.state_path())
            .ok()
            .and_then(|state| state.installs.get(&state_key(&root.join(&entry.id))).cloned());
        let options = InstallOptions {
            accept_warnings,
            allow_external,
            allow_modified,
            backup_dir: self.backup_dir(),
            scope: scope.to_string(),
            project_path: project.clone(),
            now: now_iso(),
        };
        let result = core_install(
            &entry,
            &staging,
            &root,
            &self.state_path(),
            &options,
        );
        let _ = fs::remove_dir_all(&staging);
        match result {
            Ok(res) => {
                if let Some(b) = &res.backup_dir {
                    self.write_backup_sidecar(
                        b,
                        &BackupSidecar {
                            id: entry.id.clone(),
                            created_at: now_iso(),
                            reason: "install".into(),
                            scope: Some(scope.to_string()),
                            project_path: project.as_ref().map(|p| p.to_string_lossy().to_string()),
                            source: Some(entry.source.repo.clone()),
                            installed: previous_record,
                        },
                    );
                }
                self.add_activity(
                    "install",
                    &format!(
                        "Установлен навык {} ({})",
                        entry.id,
                        if scope == "project" { "проект" } else { "глобально" }
                    ),
                    Some(&entry.id),
                );
                Ok(InstallOutcome {
                    installed: res.installed,
                    backup_dir: res.backup_dir.map(|p| p.to_string_lossy().to_string()),
                    target_dir: res.target_dir.to_string_lossy().to_string(),
                    warnings_accepted: accept_warnings,
                })
            }
            Err(e) => Err(e.to_string()),
        }
    }

    fn uninstall_skill_sync(
        &self,
        id: &str,
        scope: &str,
        project_path: Option<&str>,
        force: bool,
    ) -> Result<RemoveOutcome, String> {
        let (root, _project, _conflicts) = self.target_info(scope, project_path)?;
        let previous_record = load_state(&self.state_path())
            .ok()
            .and_then(|state| state.installs.get(&state_key(&root.join(id))).cloned());
        match uninstall_skill(&root, id, &self.state_path(), force, &self.backup_dir()) {
            Ok(res) => {
                if let Some(b) = &res.backup_dir {
                    self.write_backup_sidecar(
                        b,
                        &BackupSidecar {
                            id: id.to_string(),
                            created_at: now_iso(),
                            reason: "uninstall".into(),
                            scope: Some(scope.to_string()),
                            project_path: project_path.map(|p| p.to_string()),
                            source: previous_record.as_ref().map(|r| r.source.repo.clone()),
                            installed: previous_record,
                        },
                    );
                }
                if res.removed {
                    self.add_activity("uninstall", &format!("Удалён навык {id} (резервная копия сохранена)"), Some(id));
                }
                Ok(RemoveOutcome {
                    removed: res.removed,
                    backup_dir: res.backup_dir.map(|p| p.to_string_lossy().to_string()),
                })
            }
            Err(e) => Err(e.to_string()),
        }
    }

    fn refresh_catalog_sync(&self) -> Result<RefreshOutcome, String> {
        let mut settings = self.load_settings();
        let base = settings.catalog_base_url.trim().trim_end_matches('/').to_string();
        if base.is_empty() {
            return Err("URL каталога не настроен. Укажите его в настройках приложения.".to_string());
        }
        let ts = unix_secs();
        let latest_url = format!("{base}/latest.json?ts={ts}");
        let latest_text = fetch_text(&self.agent, &latest_url, 1024 * 1024)?;
        let latest: LatestFile = serde_json::from_str(&latest_text)
            .map_err(|e| format!("некорректный latest.json: {e}"))?;
        if latest.catalog.contains("..") || latest.catalog.contains('/') || latest.signature.contains("..") || latest.signature.contains('/') {
            return Err("некорректные имена файлов в latest.json".to_string());
        }
        let catalog_url = format!("{base}/{}?ts={ts}", latest.catalog);
        let catalog_bytes = fetch_bytes(&self.agent, &catalog_url, 64 * 1024 * 1024)?;
        if catalog_bytes.len() as u64 != latest.size {
            return Err(format!(
                "размер каталога не совпадает: ожидалось {}, получено {}",
                latest.size,
                catalog_bytes.len()
            ));
        }
        let actual_sha = sha256_hex(&catalog_bytes);
        if !actual_sha.eq_ignore_ascii_case(&latest.sha256) {
            return Err("SHA-256 каталога не совпадает с latest.json".to_string());
        }
        let sig_url = format!("{base}/{}?ts={ts}", latest.signature);
        let sig_text = fetch_text(&self.agent, &sig_url, 4096)?;
        verify_signature(&catalog_bytes, &sig_text, CATALOG_PUBLIC_KEY_B64)?;
        let catalog: Catalog = serde_json::from_slice(&catalog_bytes)
            .map_err(|e| format!("некорректный JSON каталога: {e}"))?;
        catalog.validate_basic()?;
        if catalog.version.trim().is_empty() {
            return Err("каталог без версии".to_string());
        }
        if catalog.version != latest.version {
            return Err(format!(
                "версия каталога ({}) не совпадает с latest.json ({})",
                catalog.version, latest.version
            ));
        }
        // Never downgrade a newer local/bundled catalog to a stale CDN copy.
        if let Ok(existing) = self.load_main_catalog() {
            if !existing.generated_at.is_empty() && catalog.generated_at < existing.generated_at {
                return Err(format!(
                    "на сервере пока старая версия каталога ({} < {}); попробуйте обновить позже",
                    catalog.generated_at, existing.generated_at
                ));
            }
        }
        let cache = self.data_dir.join("cache");
        fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        ocsm_core::atomic_write(&cache.join("catalog.json"), &catalog_bytes)
            .map_err(|e| format!("не удалось сохранить каталог: {e}"))?;
        ocsm_core::atomic_write_string(&cache.join("catalog.json.sig"), sig_text.trim())
            .map_err(|e| e.to_string())?;
        settings.last_catalog_check = Some(now_iso());
        self.save_settings_file(&settings)?;
        self.add_activity(
            "catalog",
            &format!(
                "Каталог обновлён до версии {}: {} навыков",
                catalog.version, catalog.stats.entries
            ),
            None,
        );
        Ok(RefreshOutcome {
            version: catalog.version,
            entries: catalog.stats.entries,
            unique_ids: catalog.stats.unique_ids,
            verified: catalog.stats.verified,
            scanned: catalog.stats.scanned,
            community: catalog.stats.community,
            signature_verified: true,
        })
    }

    fn add_custom_source_sync(&self, repo: &str, git_ref: &str) -> Result<CustomSourceOutcome, String> {
        let repo_norm = ocsm_indexer::normalize_repo(repo).map_err(|e| e.to_string())?;
        let git_ref_clean = if git_ref.trim().is_empty() { "HEAD" } else { git_ref.trim() };
        let cache_dir = self.data_dir.join("custom-cache");
        fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
        let res = ocsm_indexer::index_github_source(&repo_norm, git_ref_clean, &cache_dir)
            .map_err(|e| format!("{e:#}"))?;
        let mut state = self.load_custom();
        let record = CustomSourceRecord {
            repo: res.repo.clone(),
            git_ref: git_ref_clean.to_string(),
            commit: res.commit.clone(),
            license: res.license.clone(),
            updated_at: now_iso(),
            skills: res.skills.clone(),
        };
        if let Some(pos) = state.sources.iter().position(|s| s.repo == res.repo) {
            state.sources[pos] = record;
        } else {
            state.sources.push(record);
        }
        self.save_custom(&state)?;
        self.add_activity(
            "source",
            &format!("Добавлен источник {}: {} навыков", res.repo, res.skills.len()),
            None,
        );
        Ok(CustomSourceOutcome {
            repo: res.repo,
            commit: res.commit,
            added: res.skills.len(),
            rejected: res.rejected,
        })
    }

    fn remove_custom_source_sync(&self, repo: &str) -> Result<(), String> {
        let repo_norm = ocsm_indexer::normalize_repo(repo).map_err(|e| e.to_string())?;
        let mut state = self.load_custom();
        let before = state.sources.len();
        state.sources.retain(|s| s.repo != repo_norm);
        if state.sources.len() == before {
            return Err(format!("источник {repo_norm} не найден"));
        }
        self.save_custom(&state)?;
        self.add_activity("source", &format!("Удалён источник {repo_norm}"), None);
        Ok(())
    }

    fn refresh_custom_sources_sync(&self) -> Result<Vec<CustomSourceOutcome>, String> {
        let mut state = self.load_custom();
        let cache_dir = self.data_dir.join("custom-cache");
        fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
        let mut outcomes = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for rec in &mut state.sources {
            match ocsm_indexer::index_github_source(&rec.repo, &rec.git_ref, &cache_dir) {
                Ok(res) => {
                    rec.commit = res.commit.clone();
                    rec.license = res.license.clone();
                    rec.updated_at = now_iso();
                    rec.skills = res.skills.clone();
                    outcomes.push(CustomSourceOutcome {
                        repo: res.repo,
                        commit: res.commit,
                        added: res.skills.len(),
                        rejected: res.rejected,
                    });
                }
                Err(e) => errors.push(format!("{}: {e:#}", rec.repo)),
            }
        }
        self.save_custom(&state)?;
        if !errors.is_empty() {
            self.add_activity(
                "source",
                &format!("Не удалось обновить источники: {}", errors.join("; ")),
                None,
            );
        }
        if outcomes.is_empty() && !errors.is_empty() {
            return Err(errors.join("; "));
        }
        Ok(outcomes)
    }

    fn export_prompt_sync(
        &self,
        ids: &[String],
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<PromptBundle, String> {
        if ids.is_empty() {
            return Err("не выбрано ни одного навыка".to_string());
        }
        let (cat, _) = self.merged_catalog()?;
        let mut entries = Vec::new();
        let mut missing = Vec::new();
        for id in ids {
            match cat.primary_for(id) {
                Some(e) => entries.push(e.clone()),
                None => missing.push(id.clone()),
            }
        }
        if !missing.is_empty() {
            return Err(format!("навыки не найдены в каталоге: {}", missing.join(", ")));
        }
        Ok(build_prompt_bundle(&entries, scope, project_path, &now_iso()))
    }

    fn check_app_update_sync(&self) -> Result<AppUpdateInfo, String> {
        let settings = self.load_settings();
        let repo = settings.repo.trim().trim_end_matches('/').to_string();
        if repo.is_empty() {
            return Ok(AppUpdateInfo {
                available: false,
                current: env!("CARGO_PKG_VERSION").to_string(),
                latest: None,
                url: None,
            });
        }
        let url = format!("https://api.github.com/repos/{repo}/releases/latest");
        let resp = self
            .agent
            .get(&url)
            .set("User-Agent", "ocsm-manager/0.1")
            .set("Accept", "application/vnd.github+json")
            .call();
        let resp = match resp {
            Ok(r) => r,
            Err(ureq::Error::Status(404, _)) => {
                return Ok(AppUpdateInfo {
                    available: false,
                    current: env!("CARGO_PKG_VERSION").to_string(),
                    latest: None,
                    url: None,
                })
            }
            Err(e) => return Err(format!("не удалось проверить обновления: {e}")),
        };
        let mut text = String::new();
        resp.into_reader()
            .take(1024 * 1024)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let latest = v
            .get("tag_name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim_start_matches('v')
            .to_string();
        let html = v.get("html_url").and_then(|x| x.as_str()).map(|s| s.to_string());
        let current = env!("CARGO_PKG_VERSION").to_string();
        let available = !latest.is_empty() && semver_greater(&latest, &current);
        Ok(AppUpdateInfo {
            available,
            current,
            latest: if latest.is_empty() { None } else { Some(latest) },
            url: html,
        })
    }

    fn import_installed_to_library_sync(
        &self,
        id: &str,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<ocsm_opencode::LibraryItem, String> {
        let (root, _project, _conflicts) = self.target_info(scope, project_path)?;
        let target = root.join(id);
        if !target.is_dir() {
            return Err(format!("установленный навык «{id}» не найден в {}", root.display()));
        }
        let state = load_state(&self.state_path()).ok();
        let label = state
            .as_ref()
            .and_then(|s| s.installs.get(&state_key(&target)))
            .map(|inst| format!("Установлен: {}", inst.source.repo))
            .unwrap_or_else(|| "Установленный навык".to_string());
        ocsm_opencode::import_library_dir(&self.data_dir, &target, Some(id), Some(&label))
    }

    fn install_library_skill_sync(
        &self,
        id: &str,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<InstallOutcome, String> {
        let item = ocsm_opencode::get_library_item(&self.data_dir, id)?;
        let bundle_dir = ocsm_opencode::library_skill_dir(&self.data_dir, id)?;
        let files: Vec<ocsm_core::FileEntry> = item
            .files
            .iter()
            .map(|f| ocsm_core::FileEntry {
                path: f.path.clone(),
                size: f.size,
                sha256: f.sha256.clone(),
            })
            .collect();
        let manifest_hash = ocsm_core::installer::manifest_hash(&files);
        let category = if item.category.trim().is_empty() { "dev".to_string() } else { item.category.clone() };
        let entry = SkillEntry {
            id: item.id.clone(),
            display_name: item.display_name.clone(),
            description: item.description.clone(),
            summary_ru: None,
            category,
            tags: item.tags.clone(),
            trust: TrustLevel::Scanned,
            primary: true,
            source: SourceRef {
                source_id: "library".into(),
                repo: "Локальная библиотека".into(),
                commit: "local".into(),
                path: String::new(),
                license: item.license.clone(),
                trust: TrustLevel::Scanned,
                url: String::new(),
                stars: None,
            },
            files,
            manifest_hash,
            scan: ScanReport::default(),
            deps: Default::default(),
            total_size: item.total_size,
            context_chars: item.description.chars().count(),
            license: Some(item.license.clone()),
        };
        let (root, project, conflict_roots) = self.target_info(scope, project_path)?;
        let _ = conflict_roots;
        let previous_record = load_state(&self.state_path())
            .ok()
            .and_then(|state| state.installs.get(&state_key(&root.join(&entry.id))).cloned());
        let options = InstallOptions {
            accept_warnings: true,
            allow_external: false,
            allow_modified: false,
            backup_dir: self.backup_dir(),
            scope: scope.to_string(),
            project_path: project.clone(),
            now: now_iso(),
        };
        let res = core_install(&entry, &bundle_dir, &root, &self.state_path(), &options)
            .map_err(|e| e.to_string())?;
        if let Some(b) = &res.backup_dir {
            self.write_backup_sidecar(
                b,
                &BackupSidecar {
                    id: entry.id.clone(),
                    created_at: now_iso(),
                    reason: "install".into(),
                    scope: Some(scope.to_string()),
                    project_path: project.as_ref().map(|p| p.to_string_lossy().to_string()),
                    source: Some("Локальная библиотека".into()),
                    installed: previous_record,
                },
            );
        }
        self.add_activity(
            "install",
            &format!(
                "Установлен навык {} из библиотеки ({})",
                entry.id,
                if scope == "project" { "проект" } else { "глобально" }
            ),
            Some(&entry.id),
        );
        Ok(InstallOutcome {
            installed: res.installed,
            backup_dir: res.backup_dir.map(|p| p.to_string_lossy().to_string()),
            target_dir: res.target_dir.to_string_lossy().to_string(),
            warnings_accepted: true,
        })
    }

    fn install_opencode_bridge_sync(
        &self,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<InstallOutcome, String> {
        let skill_md = include_str!("bridge/SKILL.md");
        let script = include_str!("bridge/ocsm.ps1");
        let staging = self
            .data_dir
            .join("staging")
            .join(format!("opencode-skills-manager-{}", unix_nanos()));
        fs::create_dir_all(staging.join("scripts")).map_err(|e| e.to_string())?;
        fs::write(staging.join("SKILL.md"), skill_md).map_err(|e| e.to_string())?;
        fs::write(staging.join("scripts").join("ocsm.ps1"), script).map_err(|e| e.to_string())?;
        let files = vec![
            ocsm_core::FileEntry {
                path: "SKILL.md".into(),
                size: skill_md.len() as u64,
                sha256: sha256_hex(skill_md.as_bytes()),
            },
            ocsm_core::FileEntry {
                path: "scripts/ocsm.ps1".into(),
                size: script.len() as u64,
                sha256: sha256_hex(script.as_bytes()),
            },
        ];
        let manifest_hash = ocsm_core::installer::manifest_hash(&files);
        let entry = SkillEntry {
            id: "opencode-skills-manager".into(),
            display_name: "OpenCode Skills Manager".into(),
            description: "Lets OpenCode search the OpenCode Skills Manager catalog and install needed skills globally or into the current project using pinned commits and SHA-256 verification.".into(),
            summary_ru: Some("Помощник OpenCode Skills Manager: ищет навыки в каталоге и устанавливает нужные глобально или в проект с проверкой SHA-256.".into()),
            category: "meta".into(),
            tags: vec!["opencode".into(), "skills".into(), "manager".into(), "builtin".into()],
            trust: TrustLevel::Verified,
            primary: true,
            source: SourceRef {
                source_id: "builtin".into(),
                repo: "dengi4254-stack/opencode-skills-manager".into(),
                commit: "builtin".into(),
                path: String::new(),
                license: "MIT".into(),
                trust: TrustLevel::Verified,
                url: "https://github.com/dengi4254-stack/opencode-skills-manager".into(),
                stars: None,
            },
            files,
            manifest_hash,
            scan: ScanReport::default(),
            deps: Default::default(),
            total_size: (skill_md.len() + script.len()) as u64,
            context_chars: 120,
            license: Some("MIT".into()),
        };
        let (root, project, _conflicts) = self.target_info(scope, project_path)?;
        let previous_record = load_state(&self.state_path())
            .ok()
            .and_then(|state| state.installs.get(&state_key(&root.join(&entry.id))).cloned());
        let options = InstallOptions {
            accept_warnings: true,
            allow_external: false,
            allow_modified: true,
            backup_dir: self.backup_dir(),
            scope: scope.to_string(),
            project_path: project.clone(),
            now: now_iso(),
        };
        let result = core_install(&entry, &staging, &root, &self.state_path(), &options);
        let _ = fs::remove_dir_all(&staging);
        let res = result.map_err(|e| e.to_string())?;
        if let Some(b) = &res.backup_dir {
            self.write_backup_sidecar(
                b,
                &BackupSidecar {
                    id: entry.id.clone(),
                    created_at: now_iso(),
                    reason: "install".into(),
                    scope: Some(scope.to_string()),
                    project_path: project.as_ref().map(|p| p.to_string_lossy().to_string()),
                    source: Some("OpenCode Skills Manager".into()),
                    installed: previous_record,
                },
            );
        }
        self.add_activity(
            "install",
            &format!(
                "Установлен помощник OpenCode ({})",
                if scope == "project" { "проект" } else { "глобально" }
            ),
            Some(&entry.id),
        );
        Ok(InstallOutcome {
            installed: res.installed,
            backup_dir: res.backup_dir.map(|p| p.to_string_lossy().to_string()),
            target_dir: res.target_dir.to_string_lossy().to_string(),
            warnings_accepted: true,
        })
    }

    fn rollback_profile_run_sync(&self, run_id: &str) -> Result<ocsm_opencode::ProfileRun, String> {
        let run = ocsm_opencode::get_profile_run(&self.data_dir, run_id)?;
        if run.rolled_back {
            return Err("этот запуск профиля уже откатан".into());
        }
        for bid in run.input.file_backups.iter().rev() {
            ocsm_opencode::restore_file_backup(&self.data_dir, bid)
                .map_err(|e| format!("откат файла (копия {bid}): {e}"))?;
        }
        for u in run.input.updated_skills.iter().rev() {
            let (root, project, _conflicts) = self.target_info(&u.scope, u.project_path.as_deref())?;
            self.restore_backup_into(&u.backup_name, &root, &u.scope, project.as_deref())
                .map_err(|e| format!("откат навыка {}: {e}", u.id))?;
        }
        for inst in run.input.installed_skills.iter().rev() {
            self.uninstall_skill_sync(&inst.id, &inst.scope, inst.project_path.as_deref(), true)
                .map_err(|e| format!("удаление установленного навыка {}: {e}", inst.id))?;
        }
        let out = ocsm_opencode::mark_profile_run_rolled_back(&self.data_dir, run_id)?;
        self.add_activity(
            "restore",
            &format!("Профиль «{}» откатан", out.input.profile_name),
            None,
        );
        Ok(out)
    }
}

fn recompute_stats(cat: &Catalog) -> CatalogStats {
    let unique = cat
        .skills
        .iter()
        .map(|s| s.id.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    CatalogStats {
        entries: cat.skills.len(),
        unique_ids: unique,
        verified: cat.skills.iter().filter(|s| s.trust == TrustLevel::Verified).count(),
        scanned: cat.skills.iter().filter(|s| s.trust == TrustLevel::Scanned).count(),
        community: cat.skills.iter().filter(|s| s.trust == TrustLevel::Community).count(),
        ..cat.stats.clone()
    }
}

fn semver_greater(candidate: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .take(3)
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let a = parse(candidate);
    let b = parse(current);
    for i in 0..3 {
        let x = *a.get(i).unwrap_or(&0);
        let y = *b.get(i).unwrap_or(&0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn probe_opencode_version(path: &Path) -> Option<String> {
    let file_name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let output = if cfg!(windows) && (file_name.ends_with(".cmd") || file_name.ends_with(".bat")) {
        Command::new("cmd")
            .args(["/C", &format!("\"{}\" --version", path.display())])
            .output()
            .ok()?
    } else {
        Command::new(path).arg("--version").output().ok()?
    };
    if !output.status.success() {
        // Desktop distribution ships opencode-cli.version next to the binary.
        if let Some(parent) = path.parent() {
            if let Ok(v) = fs::read_to_string(parent.join("opencode-cli.version")) {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(format!("opencode v{v}"));
                }
            }
        }
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.to_string())
}

fn detect_opencode_info() -> OpenCodeInfo {
    let home = home_dir();
    let xdg = std::env::var("XDG_CONFIG_HOME").ok();
    let occ = std::env::var("OPENCODE_CONFIG_DIR").ok();
    let config_dir = resolve_global_config_dir(&home, xdg.as_deref(), occ.as_deref());
    let skills_dir = global_skills_dir(&config_dir);

    let mut cli_path: Option<PathBuf> = None;
    let mut source = "none".to_string();
    let where_out = if cfg!(windows) {
        Command::new("where").arg("opencode").output()
    } else {
        Command::new("which").arg("opencode").output()
    };
    if let Ok(out) = where_out {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.exists() {
                    cli_path = Some(p);
                    source = "path".into();
                }
            }
        }
    }
    if cli_path.is_none() {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        for cand in opencode_cli_candidates(&home, local.as_deref()) {
            if cand.exists() {
                source = "desktop".into();
                cli_path = Some(cand);
                break;
            }
        }
    }
    let version = cli_path.as_ref().and_then(|p| probe_opencode_version(p));
    let config_exists = config_dir.join("opencode.json").exists()
        || config_dir.join("opencode.jsonc").exists();
    OpenCodeInfo {
        detected: cli_path.is_some() || config_dir.exists(),
        version,
        cli_path: cli_path.map(|p| p.to_string_lossy().to_string()),
        config_dir: config_dir.to_string_lossy().to_string(),
        skills_dir: skills_dir.to_string_lossy().to_string(),
        config_exists,
        skills_dir_exists: skills_dir.exists(),
        source,
    }
}

fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_app_info(backend: State<'_, Backend>) -> Result<AppInfo, String> {
    Ok(backend.app_info())
}

#[tauri::command]
fn get_catalog(backend: State<'_, Backend>) -> Result<CatalogPayload, String> {
    backend.catalog_payload()
}

#[tauri::command]
fn get_installed(backend: State<'_, Backend>) -> Result<Vec<InstalledView>, String> {
    backend.installed_views()
}

#[tauri::command]
fn get_settings(backend: State<'_, Backend>) -> Result<Settings, String> {
    Ok(backend.load_settings())
}

#[tauri::command(rename_all = "snake_case")]
fn save_settings(backend: State<'_, Backend>, settings: Settings) -> Result<Settings, String> {
    let mut current = backend.load_settings();
    current.catalog_base_url = settings.catalog_base_url.trim().to_string();
    current.repo = settings.repo.trim().to_string();
    current.auto_refresh_catalog = settings.auto_refresh_catalog;
    current.show_community = settings.show_community;
    backend.save_settings_file(&current)?;
    Ok(current)
}

#[tauri::command]
fn get_activity(backend: State<'_, Backend>) -> Result<Vec<ActivityEntry>, String> {
    Ok(backend.load_activity())
}

#[tauri::command(rename_all = "snake_case")]
fn plan_install(
    backend: State<'_, Backend>,
    id: String,
    source_id: String,
    commit: String,
    scope: String,
    project_path: Option<String>,
) -> Result<InstallPlan, String> {
    backend.plan_install_sync(&id, &source_id, &commit, &scope, project_path.as_deref())
}

#[tauri::command(rename_all = "snake_case")]
async fn install_skill(
    backend: State<'_, Backend>,
    id: String,
    source_id: String,
    commit: String,
    scope: String,
    project_path: Option<String>,
    accept_warnings: bool,
    allow_external: bool,
    allow_modified: bool,
) -> Result<InstallOutcome, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        b.install_skill_sync(
            &id,
            &source_id,
            &commit,
            &scope,
            project_path.as_deref(),
            accept_warnings,
            allow_external,
            allow_modified,
        )
    })
    .await
    .map_err(|e| format!("внутренняя ошибка установки: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn uninstall_skill_cmd(
    backend: State<'_, Backend>,
    id: String,
    scope: String,
    project_path: Option<String>,
    force: bool,
) -> Result<RemoveOutcome, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        b.uninstall_skill_sync(&id, &scope, project_path.as_deref(), force)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка удаления: {e}"))?
}

#[tauri::command]
async fn refresh_catalog(backend: State<'_, Backend>) -> Result<RefreshOutcome, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.refresh_catalog_sync())
        .await
        .map_err(|e| format!("внутренняя ошибка обновления каталога: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn add_custom_source(
    backend: State<'_, Backend>,
    repo: String,
    git_ref: Option<String>,
) -> Result<CustomSourceOutcome, String> {
    let b = backend.inner().clone();
    let git_ref = git_ref.unwrap_or_else(|| "HEAD".into());
    tauri::async_runtime::spawn_blocking(move || b.add_custom_source_sync(&repo, &git_ref))
        .await
        .map_err(|e| format!("внутренняя ошибка индексации: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn remove_custom_source(backend: State<'_, Backend>, repo: String) -> Result<(), String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.remove_custom_source_sync(&repo))
        .await
        .map_err(|e| format!("внутренняя ошибка: {e}"))?
}

#[tauri::command]
async fn refresh_custom_sources(backend: State<'_, Backend>) -> Result<Vec<CustomSourceOutcome>, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.refresh_custom_sources_sync())
        .await
        .map_err(|e| format!("внутренняя ошибка: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
fn build_prompt(
    backend: State<'_, Backend>,
    ids: Vec<String>,
    scope: String,
    project_path: Option<String>,
) -> Result<PromptBundle, String> {
    backend.export_prompt_sync(&ids, &scope, project_path.as_deref())
}

#[tauri::command(rename_all = "snake_case")]
fn write_text_file(path: String, content: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("не удалось создать папку: {e}"))?;
    }
    fs::write(&p, content).map_err(|e| format!("не удалось записать {}: {e}", p.display()))
}

#[tauri::command]
async fn check_app_update(backend: State<'_, Backend>) -> Result<AppUpdateInfo, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.check_app_update_sync())
        .await
        .map_err(|e| format!("внутренняя ошибка: {e}"))?
}

#[tauri::command]
fn list_backups(backend: State<'_, Backend>) -> Result<Vec<BackupView>, String> {
    Ok(backend.list_backups_sync())
}

#[tauri::command(rename_all = "snake_case")]
async fn restore_backup(
    backend: State<'_, Backend>,
    name: String,
    scope: String,
    project_path: Option<String>,
) -> Result<RestoreBackupOutcome, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        b.restore_backup_sync(&name, &scope, project_path.as_deref())
    })
    .await
    .map_err(|e| format!("внутренняя ошибка восстановления: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn delete_backup(backend: State<'_, Backend>, name: String) -> Result<(), String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.delete_backup_sync(&name))
        .await
        .map_err(|e| format!("внутренняя ошибка удаления копии: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn get_opencode_inventory(
    project_path: Option<String>,
) -> Result<ocsm_opencode::InventoryReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = project_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(std::path::Path::new);
        ocsm_opencode::build_inventory(path)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка инвентаризации: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn read_managed_file(
    path: String,
    project_path: Option<String>,
    kind: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::read_managed_file(&path, project_path.as_deref(), &kind)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка чтения файла: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn save_agent_file(
    backend: State<'_, Backend>,
    project_path: Option<String>,
    scope: String,
    existing_path: Option<String>,
    id: Option<String>,
    content: String,
) -> Result<ocsm_opencode::SavedFileOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::save_agent_file(
            &data_dir,
            project_path.as_deref(),
            &scope,
            existing_path.as_deref(),
            id.as_deref(),
            &content,
        )
    })
    .await
    .map_err(|e| format!("внутренняя ошибка сохранения агента: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn save_rule_file(
    backend: State<'_, Backend>,
    project_path: Option<String>,
    scope: String,
    content: String,
) -> Result<ocsm_opencode::SavedFileOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::save_rule_file(&data_dir, project_path.as_deref(), &scope, &content)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка сохранения правил: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn delete_managed_file(
    backend: State<'_, Backend>,
    path: String,
    project_path: Option<String>,
    kind: String,
) -> Result<ocsm_opencode::FileBackupInfo, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::delete_managed_file(&data_dir, &path, &kind, project_path.as_deref())
    })
    .await
    .map_err(|e| format!("внутренняя ошибка удаления файла: {e}"))?
}

#[tauri::command]
fn list_file_backups(backend: State<'_, Backend>) -> Result<Vec<ocsm_opencode::FileBackupInfo>, String> {
    Ok(ocsm_opencode::list_file_backups(&backend.backup_data_dir()))
}

#[tauri::command(rename_all = "snake_case")]
async fn restore_file_backup(
    backend: State<'_, Backend>,
    id: String,
) -> Result<ocsm_opencode::RestoreFileOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || ocsm_opencode::restore_file_backup(&data_dir, &id))
        .await
        .map_err(|e| format!("внутренняя ошибка восстановления файла: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn delete_file_backup(backend: State<'_, Backend>, id: String) -> Result<(), String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || ocsm_opencode::delete_file_backup(&data_dir, &id))
        .await
        .map_err(|e| format!("внутренняя ошибка удаления копии: {e}"))?
}

#[tauri::command]
fn get_mcp_catalog(backend: State<'_, Backend>) -> Result<ocsm_opencode::McpCatalog, String> {
    backend.load_mcp_catalog()
}

#[tauri::command]
async fn refresh_mcp_catalog(backend: State<'_, Backend>) -> Result<ocsm_opencode::McpCatalog, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.refresh_mcp_catalog_sync())
        .await
        .map_err(|e| format!("внутренняя ошибка обновления каталога MCP: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn read_mcp_server(
    project_path: Option<String>,
    scope: String,
    name: String,
) -> Result<ocsm_opencode::McpServerInput, String> {
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::read_mcp_server(project_path.as_deref(), &scope, &name)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка чтения MCP: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn save_mcp_server(
    backend: State<'_, Backend>,
    project_path: Option<String>,
    scope: String,
    original_name: Option<String>,
    input: ocsm_opencode::McpServerInput,
) -> Result<ocsm_opencode::SavedFileOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::save_mcp_server(
            &data_dir,
            project_path.as_deref(),
            &scope,
            original_name.as_deref(),
            &input,
        )
    })
    .await
    .map_err(|e| format!("внутренняя ошибка сохранения MCP: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn delete_mcp_server(
    backend: State<'_, Backend>,
    project_path: Option<String>,
    scope: String,
    name: String,
) -> Result<ocsm_opencode::SavedFileOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::delete_mcp_server(&data_dir, project_path.as_deref(), &scope, &name)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка удаления MCP: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn set_mcp_disabled(
    backend: State<'_, Backend>,
    project_path: Option<String>,
    scope: String,
    name: String,
    disabled: bool,
) -> Result<ocsm_opencode::SavedFileOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::set_mcp_disabled(&data_dir, project_path.as_deref(), &scope, &name, disabled)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка изменения MCP: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn run_mcp_diagnostics(project_path: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::run_mcp_diagnostics(project_path.as_deref())
    })
    .await
    .map_err(|e| format!("внутренняя ошибка диагностики MCP: {e}"))?
}

#[tauri::command]
async fn check_environment() -> Result<Vec<ocsm_opencode::ToolStatus>, String> {
    tauri::async_runtime::spawn_blocking(ocsm_opencode::check_environment)
        .await
        .map_err(|e| format!("внутренняя ошибка проверки окружения: {e}"))
}

#[tauri::command(rename_all = "snake_case")]
fn list_profiles(backend: State<'_, Backend>) -> Result<Vec<ocsm_opencode::Profile>, String> {
    ocsm_opencode::list_profiles(&backend.data_dir)
}

#[tauri::command(rename_all = "snake_case")]
fn save_profile(
    backend: State<'_, Backend>,
    profile: ocsm_opencode::Profile,
) -> Result<ocsm_opencode::Profile, String> {
    ocsm_opencode::save_profile(&backend.data_dir, profile)
}

#[tauri::command(rename_all = "snake_case")]
fn delete_profile(backend: State<'_, Backend>, id: String) -> Result<(), String> {
    ocsm_opencode::delete_profile(&backend.data_dir, &id)
}

#[tauri::command(rename_all = "snake_case")]
fn duplicate_profile(
    backend: State<'_, Backend>,
    id: String,
) -> Result<ocsm_opencode::Profile, String> {
    ocsm_opencode::duplicate_profile(&backend.data_dir, &id)
}

#[tauri::command(rename_all = "snake_case")]
fn export_profiles(backend: State<'_, Backend>) -> Result<String, String> {
    ocsm_opencode::export_profiles(&backend.data_dir)
}

#[tauri::command(rename_all = "snake_case")]
fn import_profiles(backend: State<'_, Backend>, json: String) -> Result<usize, String> {
    ocsm_opencode::import_profiles(&backend.data_dir, &json)
}

#[tauri::command(rename_all = "snake_case")]
fn list_profile_runs(backend: State<'_, Backend>) -> Result<Vec<ocsm_opencode::ProfileRun>, String> {
    ocsm_opencode::list_profile_runs(&backend.data_dir)
}

#[tauri::command(rename_all = "snake_case")]
fn record_profile_run(
    backend: State<'_, Backend>,
    run: ocsm_opencode::ProfileRunInput,
) -> Result<ocsm_opencode::ProfileRun, String> {
    ocsm_opencode::record_profile_run(&backend.data_dir, run)
}

#[tauri::command(rename_all = "snake_case")]
async fn rollback_profile_run(
    backend: State<'_, Backend>,
    id: String,
) -> Result<ocsm_opencode::ProfileRun, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || b.rollback_profile_run_sync(&id))
        .await
        .map_err(|e| format!("внутренняя ошибка отката профиля: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn install_opencode_bridge(
    backend: State<'_, Backend>,
    scope: String,
    project_path: Option<String>,
) -> Result<InstallOutcome, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        b.install_opencode_bridge_sync(&scope, project_path.as_deref())
    })
    .await
    .map_err(|e| format!("внутренняя ошибка установки помощника OpenCode: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
fn list_library(backend: State<'_, Backend>) -> Result<Vec<ocsm_opencode::LibraryItem>, String> {
    Ok(ocsm_opencode::list_library(&backend.data_dir))
}

#[tauri::command(rename_all = "snake_case")]
async fn import_library_folder(
    backend: State<'_, Backend>,
    path: String,
) -> Result<ocsm_opencode::LibraryItem, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ocsm_opencode::import_library_dir(&data_dir, std::path::Path::new(&path), None, None)
    })
    .await
    .map_err(|e| format!("внутренняя ошибка импорта в библиотеку: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn import_installed_to_library(
    backend: State<'_, Backend>,
    id: String,
    scope: String,
    project_path: Option<String>,
) -> Result<ocsm_opencode::LibraryItem, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        b.import_installed_to_library_sync(&id, &scope, project_path.as_deref())
    })
    .await
    .map_err(|e| format!("внутренняя ошибка импорта установленного навыка: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
fn update_library_meta(
    backend: State<'_, Backend>,
    id: String,
    tags: Vec<String>,
    notes: String,
) -> Result<ocsm_opencode::LibraryItem, String> {
    ocsm_opencode::update_library_meta(&backend.data_dir, &id, tags, notes)
}

#[tauri::command(rename_all = "snake_case")]
fn delete_library_item(backend: State<'_, Backend>, id: String) -> Result<(), String> {
    ocsm_opencode::delete_library_item(&backend.data_dir, &id)
}

#[tauri::command(rename_all = "snake_case")]
async fn install_library_skill(
    backend: State<'_, Backend>,
    id: String,
    scope: String,
    project_path: Option<String>,
) -> Result<InstallOutcome, String> {
    let b = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        b.install_library_skill_sync(&id, &scope, project_path.as_deref())
    })
    .await
    .map_err(|e| format!("внутренняя ошибка установки из библиотеки: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn export_library(backend: State<'_, Backend>) -> Result<String, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || ocsm_opencode::export_library_bundle(&data_dir))
        .await
        .map_err(|e| format!("внутренняя ошибка экспорта библиотеки: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn import_library_bundle(
    backend: State<'_, Backend>,
    json: String,
) -> Result<ocsm_opencode::LibraryImportOutcome, String> {
    let data_dir = backend.inner().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || ocsm_opencode::import_library_bundle(&data_dir, &json))
        .await
        .map_err(|e| format!("внутренняя ошибка импорта библиотеки: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
fn read_text_file(path: String) -> Result<String, String> {
    let meta = fs::metadata(&path).map_err(|e| format!("не удалось открыть файл: {e}"))?;
    if meta.len() > 200 * 1024 * 1024 {
        return Err("файл больше 200 МБ".into());
    }
    fs::read_to_string(&path).map_err(|e| format!("не удалось прочитать файл: {e}"))
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("папка не найдена: {}", p.display()));
    }
    #[cfg(windows)]
    {
        Command::new("explorer")
            .arg(&p)
            .spawn()
            .map_err(|e| format!("не удалось открыть проводник: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(&p).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(&p).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Windows UAC elevation
// ---------------------------------------------------------------------------

#[cfg(all(windows, not(debug_assertions)))]
mod elevation {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[link(name = "shell32")]
    extern "system" {
        fn IsUserAnAdmin() -> i32;
        fn ShellExecuteW(
            hwnd: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> *mut c_void;
    }

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Request administrator rights as soon as the release app starts.
    /// `--elevated` prevents a relaunch loop, `--no-elevate` / OCSM_NO_ELEVATE=1
    /// allow explicitly running without UAC (useful for tests and automation).
    pub fn request_elevation_on_start() {
        if unsafe { IsUserAnAdmin() } != 0 {
            return;
        }
        if std::env::args().any(|a| a == "--elevated" || a == "--no-elevate") {
            return;
        }
        if std::env::var("OCSM_NO_ELEVATE").map(|v| v == "1").unwrap_or(false) {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let operation = wide(OsStr::new("runas"));
        let file = wide(exe.as_os_str());
        let params = wide(OsStr::new("--elevated"));
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                ptr::null(),
                1,
            )
        };
        // ShellExecuteW returns a value > 32 on success. If the user declined UAC,
        // continue in normal user mode instead of failing to start.
        if result as isize > 32 {
            std::process::exit(0);
        }
    }
}

// ---------------------------------------------------------------------------
// App entry
// ---------------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(all(windows, not(debug_assertions)))]
    elevation::request_elevation_on_start();
    let backend = Backend::new().expect("не удалось инициализировать хранилище приложения");
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(backend)
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_catalog,
            get_installed,
            get_settings,
            save_settings,
            get_activity,
            plan_install,
            install_skill,
            uninstall_skill_cmd,
            refresh_catalog,
            add_custom_source,
            remove_custom_source,
            refresh_custom_sources,
            build_prompt,
            write_text_file,
            check_app_update,
            list_backups,
            restore_backup,
            delete_backup,
            get_opencode_inventory,
            read_managed_file,
            save_agent_file,
            save_rule_file,
            delete_managed_file,
            list_file_backups,
            restore_file_backup,
            delete_file_backup,
            get_mcp_catalog,
            refresh_mcp_catalog,
            read_mcp_server,
            save_mcp_server,
            delete_mcp_server,
            set_mcp_disabled,
            run_mcp_diagnostics,
            list_profiles,
            save_profile,
            delete_profile,
            duplicate_profile,
            export_profiles,
            import_profiles,
            list_profile_runs,
            record_profile_run,
            rollback_profile_run,
            install_opencode_bridge,
            list_library,
            import_library_folder,
            import_installed_to_library,
            update_library_meta,
            delete_library_item,
            install_library_skill,
            export_library,
            import_library_bundle,
            read_text_file,
            check_environment,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("ошибка запуска OpenCode Skills Manager");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_signature_is_valid() {
        verify_signature(
            BUNDLED_CATALOG.as_bytes(),
            BUNDLED_SIGNATURE,
            CATALOG_PUBLIC_KEY_B64,
        )
        .expect("bundled catalog signature must verify");
    }

    #[test]
    fn tampered_catalog_is_rejected() {
        let mut data = BUNDLED_CATALOG.as_bytes().to_vec();
        data.push(b' ');
        assert!(verify_signature(&data, BUNDLED_SIGNATURE, CATALOG_PUBLIC_KEY_B64).is_err());
    }

    #[test]
    fn semver_compare() {
        assert!(semver_greater("0.2.0", "0.1.0"));
        assert!(semver_greater("1.0.0", "0.9.9"));
        assert!(!semver_greater("0.1.0", "0.1.0"));
        assert!(!semver_greater("0.1.0", "0.2.0"));
    }

    #[test]
    fn backup_names_are_parsed_without_eating_numeric_id_parts() {
        assert_eq!(
            backup_name_id("brainstorming-1234567890123456789").as_deref(),
            Some("brainstorming")
        );
        assert_eq!(
            backup_name_id("1c-1-1234567890123456789").as_deref(),
            Some("1c-1")
        );
        assert_eq!(
            backup_name_id("1c-1-1234567890123456789-1").as_deref(),
            Some("1c-1")
        );
        assert_eq!(backup_name_id("no-timestamp"), None);
        assert_eq!(backup_name_id("../evil-1234567890123456789"), None);
    }

    #[test]
    fn backup_manager_lists_restores_and_deletes() {
        use tempfile::tempdir;
        let tmp = tempdir().unwrap();
        let backend = Backend::new_at(tmp.path().join("appdata")).unwrap();
        let name = "demo-skill-1234567890123456789";
        let backup = backend.backup_dir().join(name);
        fs::create_dir_all(backup.join("references")).unwrap();
        fs::write(backup.join("SKILL.md"), "---\nname: Demo\ndescription: Demo\n---\nrestored body\n").unwrap();
        fs::write(backup.join("references").join("guide.md"), "guide").unwrap();
        let record: InstalledSkill = serde_json::from_value(serde_json::json!({
            "id": "demo-skill",
            "display_name": "Demo",
            "description": "Demo",
            "category": "dev",
            "trust": "verified",
            "scope": "global",
            "target_dir": "C:/old/skills/demo-skill",
            "source": {
                "source_id": "demo",
                "repo": "owner/repo",
                "commit": "0123456789abcdef0123456789abcdef01234567",
                "path": "skills/demo-skill",
                "license": "MIT",
                "trust": "verified",
                "url": "https://github.com/owner/repo/tree/0123456/skills/demo-skill"
            },
            "manifest_hash": "abc",
            "files": [],
            "installed_at": "2027-01-01T00:00:00Z",
            "license": "MIT"
        }))
        .unwrap();
        backend.write_backup_sidecar(
            &backup,
            &BackupSidecar {
                id: "demo-skill".into(),
                created_at: "2027-01-01T00:00:00Z".into(),
                reason: "uninstall".into(),
                scope: Some("global".into()),
                project_path: None,
                source: Some("owner/repo".into()),
                installed: Some(record),
            },
        );

        let listed = backend.list_backups_sync();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "demo-skill");
        assert_eq!(listed[0].reason, "uninstall");
        assert_eq!(listed[0].file_count, 2);
        assert_eq!(listed[0].files.len(), 2);
        assert!(listed[0]
            .preview
            .as_deref()
            .unwrap_or_default()
            .contains("restored body"));

        let root = tmp.path().join("skills");
        let out = backend
            .restore_backup_into(name, &root, "global", None)
            .unwrap();
        assert_eq!(out.id, "demo-skill");
        assert_eq!(
            fs::read_to_string(root.join("demo-skill").join("SKILL.md")).unwrap(),
            "---\nname: Demo\ndescription: Demo\n---\nrestored body\n"
        );
        assert!(backup.exists(), "backup must be kept after restore");
        // Restoring also restores the app's install record for the skill.
        let state = load_state(&backend.state_path()).unwrap();
        let restored_record = state.installs.get(&state_key(&root.join("demo-skill"))).unwrap();
        assert_eq!(restored_record.id, "demo-skill");
        assert_eq!(restored_record.scope, "global");
        assert_eq!(restored_record.target_dir, root.join("demo-skill").to_string_lossy());

        // Restoring over an existing skill backs up the current version first.
        fs::write(root.join("demo-skill").join("SKILL.md"), "current version").unwrap();
        let out2 = backend
            .restore_backup_into(name, &root, "global", None)
            .unwrap();
        assert!(out2.replaced_backup.is_some());
        assert_eq!(backend.list_backups_sync().len(), 2);
        assert!(fs::read_to_string(root.join("demo-skill").join("SKILL.md"))
            .unwrap()
            .contains("restored body"));

        backend.delete_backup_sync(name).unwrap();
        assert_eq!(backend.list_backups_sync().len(), 1);
        assert!(backend.delete_backup_sync("../escape").is_err());
        assert!(backend
            .restore_backup_into("../escape", &root, "global", None)
            .is_err());
    }

    #[test]
    fn tampered_cache_falls_back_to_signed_bundled_catalog() {
        use tempfile::tempdir;
        let tmp = tempdir().unwrap();
        let backend = Backend::new_at(tmp.path().to_path_buf()).unwrap();
        let cache = tmp.path().join("cache").join("catalog.json");
        let sig = tmp.path().join("cache").join("catalog.json.sig");
        let cached = fs::read_to_string(&cache).unwrap();
        let cached_sig = fs::read_to_string(&sig).unwrap();
        assert!(verify_signature(cached.as_bytes(), cached_sig.trim(), CATALOG_PUBLIC_KEY_B64).is_ok());
        let good = backend.load_main_catalog().unwrap();
        assert!(good.stats.entries > 1000);

        // Tampered catalog must not be loaded.
        fs::write(&cache, "{\"tampered\":true}").unwrap();
        let fallback = backend.load_main_catalog().unwrap();
        assert_eq!(fallback.generated_at, good.generated_at);
        assert!(fallback.stats.entries > 1000);

        // Correct catalog bytes with a wrong signature must not be trusted either.
        fs::write(&cache, BUNDLED_CATALOG).unwrap();
        fs::write(&sig, "AAAA").unwrap();
        let fallback2 = backend.load_main_catalog().unwrap();
        assert!(fallback2.stats.entries > 1000);
    }

    /// Real network smoke test: downloads a small skill from the bundled catalog,
    /// installs it into an isolated OpenCode config, verifies files and removes it.
    /// Run with: cargo test --lib e2e_real_install -- --ignored --test-threads=1
    #[test]
    #[ignore = "network access required"]
    fn e2e_real_install() {
        use tempfile::tempdir;
        let tmp = tempdir().unwrap();
        let data = tmp.path().join("data");
        let cfg = tmp.path().join("opencode-config");
        let home = tmp.path().join("home");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&cfg).unwrap();
        fs::create_dir_all(&home).unwrap();

        let keys = [
            "OCSM_DATA_DIR",
            "OPENCODE_CONFIG_DIR",
            "USERPROFILE",
            "HOME",
            "XDG_CONFIG_HOME",
        ];
        let old: Vec<(&str, Option<std::ffi::OsString>)> =
            keys.iter().map(|k| (*k, std::env::var_os(k))).collect();
        std::env::set_var("OCSM_DATA_DIR", &data);
        std::env::set_var("OPENCODE_CONFIG_DIR", &cfg);
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("HOME", &home);
        std::env::remove_var("XDG_CONFIG_HOME");

        let result = (|| -> Result<(), String> {
            let backend = Backend::new()?;
            let (cat, _) = backend.merged_catalog()?;
            let entry = cat
                .primary_for("brainstorming")
                .cloned()
                .ok_or_else(|| "brainstorming not found in bundled catalog".to_string())?;
            let plan = backend.plan_install_sync(
                &entry.id,
                &entry.source.source_id,
                &entry.source.commit,
                "global",
                None,
            )?;
            if plan.source_id.is_empty() || !plan.target_dir.ends_with("brainstorming") {
                return Err(format!("unexpected plan: {:?}", plan.target_dir));
            }
            let out = backend.install_skill_sync(
                &entry.id,
                &entry.source.source_id,
                &entry.source.commit,
                "global",
                None,
                true,
                false,
                false,
            )?;
            let target = PathBuf::from(&out.target_dir);
            if !target.join("SKILL.md").exists() {
                return Err("SKILL.md was not installed".into());
            }
            for f in &out.installed.files {
                if !target.join(&f.path).exists() {
                    return Err(format!("missing installed file {}", f.path));
                }
            }
            let views = backend.installed_views()?;
            if views.len() != 1 || views[0].modified {
                return Err(format!("unexpected installed views: {}", views.len()));
            }
            let plan2 = backend.plan_install_sync(
                &entry.id,
                &entry.source.source_id,
                &entry.source.commit,
                "global",
                None,
            )?;
            if !(plan2.target_exists && plan2.owned) {
                return Err("second plan should detect an owned installed skill".into());
            }
            let rem = backend.uninstall_skill_sync("brainstorming", "global", None, false)?;
            if !rem.removed || target.exists() {
                return Err("uninstall did not remove the skill".into());
            }
            let activity = backend.load_activity();
            if activity.len() < 2 {
                return Err("activity log was not written".into());
            }
            Ok(())
        })();

        for (k, v) in old {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
        result.unwrap();
    }

    /// Real network smoke test: refresh the signed catalog from the public repository.
    #[test]
    #[ignore = "network access required"]
    fn e2e_refresh_catalog() {
        use tempfile::tempdir;
        let tmp = tempdir().unwrap();
        let data = tmp.path().join("data");
        fs::create_dir_all(&data).unwrap();
        let old_data = std::env::var_os("OCSM_DATA_DIR");
        std::env::set_var("OCSM_DATA_DIR", &data);
        let result = (|| -> Result<(), String> {
            let backend = Backend::new()?;
            match backend.refresh_catalog_sync() {
                Ok(out) => {
                    if !out.signature_verified || out.entries == 0 || out.unique_ids == 0 {
                        return Err(format!("unexpected refresh result: {:?}", out));
                    }
                    let cached = fs::read_to_string(data.join("cache").join("catalog.json"))
                        .map_err(|e| format!("cache file missing: {e}"))?;
                    let cat: Catalog = serde_json::from_str(&cached).map_err(|e| e.to_string())?;
                    if cat.version != out.version {
                        return Err("cached catalog version mismatch".into());
                    }
                    let settings = backend.load_settings();
                    if settings.last_catalog_check.is_none() {
                        return Err("last_catalog_check was not updated".into());
                    }
                    Ok(())
                }
                // A stale CDN copy must never replace the newer bundled catalog; this is a valid outcome.
                Err(e) if e.contains("старая версия каталога") => {
                    let cat = backend.load_main_catalog()?;
                    if cat.stats.entries == 0 {
                        return Err("local catalog is empty after refusing stale remote".into());
                    }
                    Ok(())
                }
                Err(e) => Err(e),
            }
        })();
        match old_data {
            Some(v) => std::env::set_var("OCSM_DATA_DIR", v),
            None => std::env::remove_var("OCSM_DATA_DIR"),
        }
        result.unwrap();
    }
}
