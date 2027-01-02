//! Controlled editing of file-based OpenCode agents and AGENTS.md rules,
//! with backups, atomic writes and restore.

use crate::inventory::build_inventory;
use ocsm_core::paths::resolve_global_config_dir;
use ocsm_core::util::atomic_write_string;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileBackupInfo {
    pub id: String,
    pub kind: String,
    pub action: String,
    pub target_path: String,
    pub scope: String,
    #[serde(default)]
    pub project_path: Option<String>,
    pub created_at: String,
    pub existed: bool,
    #[serde(default)]
    pub size_before: Option<u64>,
    #[serde(default)]
    pub size_after: Option<u64>,
    pub has_previous: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RestoreFileOutcome {
    pub target_path: String,
    pub backup_id: Option<String>,
    pub removed: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedFileOutcome {
    pub path: String,
    pub backup_id: String,
    pub created: bool,
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Users/Default"))
}

fn config_dir() -> PathBuf {
    let home = home_dir();
    let xdg = std::env::var("XDG_CONFIG_HOME").ok();
    let occ = std::env::var("OPENCODE_CONFIG_DIR").ok();
    resolve_global_config_dir(&home, xdg.as_deref(), occ.as_deref())
}

pub(crate) fn now_iso() -> String {
    chrono_like_now()
}

pub(crate) fn chrono_like_now() -> String {
    // RFC3339 UTC without adding a dependency: SystemTime -> date via simple formatter is
    // unnecessary here because backup ids/timestamps are display-only; reuse UTC seconds
    // and let the UI format it. ISO string keeps sorting deterministic.
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm).
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if mo <= 2 { y + 1 } else { y };
    format!("{year:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn normalize_input_path(raw: &str) -> PathBuf {
    if raw == "~" {
        home_dir()
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        home_dir().join(rest)
    } else {
        PathBuf::from(raw)
    }
}

fn canonical_or_absolute(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    })
}

fn project_root(project_path: Option<&str>) -> Result<Option<PathBuf>, String> {
    match project_path.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(p) => {
            let path = PathBuf::from(p);
            if !path.is_dir() {
                return Err(format!("папка проекта не найдена: {}", path.display()));
            }
            Ok(Some(fs::canonicalize(&path).unwrap_or(path)))
        }
    }
}

fn agent_roots(project: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = vec![config_dir().join("agents")];
    if let Some(p) = project {
        roots.push(p.join(".opencode").join("agents"));
    }
    roots
}

fn rule_paths(project: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = vec![config_dir().join("AGENTS.md")];
    if let Some(p) = project {
        paths.push(p.join("AGENTS.md"));
    }
    paths
}

fn validate_agent_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 64 {
        return Err("ID агента должен быть от 1 до 64 символов".into());
    }
    if id.starts_with('/') || id.ends_with('/') || id.contains('\\') || id.contains("..") {
        return Err("некорректный ID агента".into());
    }
    for seg in id.split('/') {
        if seg.is_empty() || seg.len() > 48 {
            return Err("некорректный ID агента".into());
        }
        let mut chars = seg.chars();
        let Some(first) = chars.next() else { return Err("некорректный ID агента".into()) };
        if !(first.is_ascii_alphanumeric() || first == '_') {
            return Err("ID агента: сегменты должны начинаться с латинской буквы, цифры или _".into());
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Err("ID агента: допустимы латинские буквы, цифры, _ и -".into());
        }
    }
    Ok(())
}

fn split_frontmatter(raw: &str) -> Result<(String, String), String> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut lines = raw.lines();
    let first = lines.next().unwrap_or("");
    if first.trim() != "---" {
        return Err("нужен YAML frontmatter в начале файла (--- ... ---)".into());
    }
    let mut yaml = String::new();
    let mut body_lines: Vec<&str> = Vec::new();
    let mut closed = false;
    for line in raw.lines().skip(1) {
        if !closed {
            if line.trim() == "---" || line.trim() == "..." {
                closed = true;
            } else {
                yaml.push_str(line);
                yaml.push('\n');
            }
        } else {
            body_lines.push(line);
        }
    }
    if !closed {
        return Err("frontmatter не закрыт строкой ---".into());
    }
    Ok((yaml, body_lines.join("\n")))
}

/// Validate a Markdown agent before writing. Mirrors OpenCode V2 agent fields.
pub fn validate_agent_source(content: &str) -> Result<(), String> {
    if content.len() > 2 * 1024 * 1024 {
        return Err("файл агента больше 2 МБ".into());
    }
    let (yaml, body) = split_frontmatter(content)?;
    let value: serde_yaml::Value = serde_yaml::from_str(&yaml)
        .map_err(|e| format!("некорректный YAML frontmatter: {e}"))?;
    let map = value
        .as_mapping()
        .ok_or_else(|| "frontmatter должен быть YAML-объектом".to_string())?;
    let desc = map
        .get(serde_yaml::Value::String("description".into()))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if desc.is_empty() {
        return Err("укажите description агента: по нему модель выбирает субагента".into());
    }
    if body.trim().is_empty() {
        return Err("добавьте инструкции агента в теле Markdown (system prompt)".into());
    }
    if let Some(mode) = map.get(serde_yaml::Value::String("mode".into())).and_then(|v| v.as_str()) {
        if !matches!(mode, "primary" | "subagent" | "all") {
            return Err("mode должен быть primary, subagent или all".into());
        }
    }
    if let Some(model) = map.get(serde_yaml::Value::String("model".into())) {
        match model {
            serde_yaml::Value::String(s) if !s.trim().is_empty() => {
                if !s.contains('/') {
                    return Err("model должен быть в формате provider/model (например, opencode/gpt-5#high)".into());
                }
            }
            serde_yaml::Value::Mapping(_) => {}
            _ => return Err("model должен быть строкой provider/model или объектом".into()),
        }
    }
    for key in ["disabled", "hidden"] {
        if let Some(v) = map.get(serde_yaml::Value::String(key.into())) {
            if !v.is_bool() {
                return Err(format!("{key} должен быть true/false"));
            }
        }
    }
    if let Some(perms) = map.get(serde_yaml::Value::String("permissions".into())) {
        let Some(seq) = perms.as_sequence() else {
            return Err("permissions должен быть списком правил".into());
        };
        for (i, rule) in seq.iter().enumerate() {
            let Some(obj) = rule.as_mapping() else {
                return Err(format!("permissions[{i}] должен быть объектом"));
            };
            for field in ["action", "resource", "effect"] {
                if obj
                    .get(serde_yaml::Value::String(field.into()))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true)
                {
                    return Err(format!("permissions[{i}]: укажите {field}"));
                }
            }
            let effect = obj
                .get(serde_yaml::Value::String("effect".into()))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !matches!(effect, "allow" | "ask" | "deny") {
                return Err(format!("permissions[{i}]: effect должен быть allow, ask или deny"));
            }
        }
    }
    Ok(())
}

fn ensure_allowed_existing(path: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    if !path.is_file() {
        return Err("файл не найден".into());
    }
    let canonical = fs::canonicalize(path).map_err(|e| format!("не удалось открыть файл: {e}"))?;
    let allowed = roots.iter().any(|root| {
        fs::canonicalize(root)
            .map(|r| canonical.starts_with(&r))
            .unwrap_or(false)
    });
    if !allowed {
        return Err("файл находится вне разрешённых каталогов OpenCode".into());
    }
    if canonical.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("md")) != Some(true) {
        return Err("разрешены только Markdown-файлы".into());
    }
    Ok(canonical)
}

fn ensure_allowed_rule_file(path: &Path, project: Option<&Path>) -> Result<PathBuf, String> {
    if !path.is_file() {
        return Err("файл не найден".into());
    }
    let canonical = fs::canonicalize(path).map_err(|e| format!("не удалось открыть файл: {e}"))?;
    let allowed = rule_paths(project)
        .into_iter()
        .filter_map(|p| fs::canonicalize(p).ok())
        .any(|p| p == canonical);
    if !allowed {
        return Err("разрешено редактировать только AGENTS.md в глобальной папке OpenCode или в корне проекта".into());
    }
    Ok(canonical)
}

/// Read an agent or AGENTS.md file after checking it belongs to allowed OpenCode paths.
pub fn read_managed_file(path: &str, project_path: Option<&str>, kind: &str) -> Result<String, String> {
    let raw = normalize_input_path(path);
    let project = project_root(project_path)?;
    let resolved = match kind {
        "agent" => ensure_allowed_existing(&raw, &agent_roots(project.as_deref()))?,
        "rule" => ensure_allowed_rule_file(&raw, project.as_deref())?,
        _ => return Err("неизвестный тип файла".into()),
    };
    let meta = fs::metadata(&resolved).map_err(|e| e.to_string())?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err("файл больше 2 МБ".into());
    }
    fs::read_to_string(&resolved).map_err(|e| format!("не удалось прочитать файл: {e}"))
}

fn backups_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("file_backups")
}

fn validate_backup_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 120 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("некорректный ID резервной копии".into());
    }
    Ok(())
}

pub(crate) fn create_file_backup(
    data_dir: &Path,
    kind: &str,
    action: &str,
    target: &Path,
    scope: &str,
    project: Option<&Path>,
    previous: Option<&str>,
    size_after: Option<u64>,
) -> Result<FileBackupInfo, String> {
    let dir = backups_dir(data_dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let id = format!("{}-{}-{}", unix_nanos(), kind, action.replace(' ', "-"));
    let backup = dir.join(&id);
    fs::create_dir_all(&backup).map_err(|e| e.to_string())?;
    let info = FileBackupInfo {
        id: id.clone(),
        kind: kind.to_string(),
        action: action.to_string(),
        target_path: target.to_string_lossy().to_string(),
        scope: scope.to_string(),
        project_path: project.map(|p| p.to_string_lossy().to_string()),
        created_at: now_iso(),
        existed: previous.is_some(),
        size_before: previous.map(|p| p.len() as u64),
        size_after,
        has_previous: previous.is_some(),
    };
    let meta = serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?;
    atomic_write_string(&backup.join("meta.json"), &String::from_utf8_lossy(&meta)).map_err(|e| e.to_string())?;
    if let Some(prev) = previous {
        atomic_write_string(&backup.join("previous.txt"), prev).map_err(|e| e.to_string())?;
    }
    Ok(info)
}

fn resolve_scope_target(scope: &str, project: Option<&Path>) -> Result<PathBuf, String> {
    match scope {
        "global" => Ok(config_dir().join("agents")),
        "project" => {
            let p = project.ok_or_else(|| "для проектного агента выберите папку проекта".to_string())?;
            Ok(p.join(".opencode").join("agents"))
        }
        _ => Err("область должна быть global или project".into()),
    }
}

/// Create or update a file-based agent in agents/ (global or project).
/// For existing files pass `existing_path`; for new agents pass `id`.
pub fn save_agent_file(
    data_dir: &Path,
    project_path: Option<&str>,
    scope: &str,
    existing_path: Option<&str>,
    id: Option<&str>,
    content: &str,
) -> Result<SavedFileOutcome, String> {
    validate_agent_source(content)?;
    let project = project_root(project_path)?;
    let (target, scope_norm) = if let Some(raw) = existing_path.map(str::trim).filter(|s| !s.is_empty()) {
        let raw_path = normalize_input_path(raw);
        let roots = agent_roots(project.as_deref());
        let resolved = ensure_allowed_existing(&raw_path, &roots)?;
        let is_project = project
            .as_ref()
            .map(|p| fs::canonicalize(p.join(".opencode").join("agents")).map(|r| resolved.starts_with(r)).unwrap_or(false))
            .unwrap_or(false);
        (resolved, if is_project { "project".to_string() } else { "global".to_string() })
    } else {
        let agent_id = id.unwrap_or("").trim();
        validate_agent_id(agent_id)?;
        let root = resolve_scope_target(scope, project.as_deref())?;
        fs::create_dir_all(&root).map_err(|e| format!("не удалось создать {}: {e}", root.display()))?;
        let target = if agent_id.contains('/') {
            let mut p = root.clone();
            for seg in agent_id.split('/') {
                p.push(seg);
            }
            p.set_extension("md");
            p
        } else {
            root.join(format!("{agent_id}.md"))
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if target.exists() {
            return Err(format!("агент с ID «{agent_id}» уже существует: {}", target.display()));
        }
        (target, scope.to_string())
    };
    let previous = if target.is_file() {
        Some(fs::read_to_string(&target).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let created = previous.is_none();
    let action = if created { "create" } else { "update" };
    let backup = create_file_backup(
        data_dir,
        "agent",
        action,
        &target,
        &scope_norm,
        project.as_deref(),
        previous.as_deref(),
        Some(content.len() as u64),
    )?;
    if let Err(e) = atomic_write_string(&target, content) {
        let _ = fs::remove_dir_all(backups_dir(data_dir).join(&backup.id));
        return Err(format!("не удалось сохранить агента: {e}"));
    }
    Ok(SavedFileOutcome {
        path: target.to_string_lossy().to_string(),
        backup_id: backup.id,
        created,
    })
}

/// Create or update global/project AGENTS.md.
pub fn save_rule_file(
    data_dir: &Path,
    project_path: Option<&str>,
    scope: &str,
    content: &str,
) -> Result<SavedFileOutcome, String> {
    if content.len() > 2 * 1024 * 1024 {
        return Err("файл правил больше 2 МБ".into());
    }
    if content.trim().is_empty() {
        return Err("файл правил пустой — используйте удаление".into());
    }
    let project = project_root(project_path)?;
    let target = match scope {
        "global" => config_dir().join("AGENTS.md"),
        "project" => {
            let p = project.as_ref().ok_or_else(|| "для проектных правил выберите папку проекта".to_string())?;
            p.join("AGENTS.md")
        }
        _ => return Err("область должна быть global или project".into()),
    };
    let previous = if target.is_file() {
        Some(fs::read_to_string(&target).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let created = previous.is_none();
    let action = if created { "create" } else { "update" };
    let backup = create_file_backup(
        data_dir,
        "rule",
        action,
        &target,
        scope,
        project.as_deref(),
        previous.as_deref(),
        Some(content.len() as u64),
    )?;
    if let Err(e) = atomic_write_string(&target, content) {
        let _ = fs::remove_dir_all(backups_dir(data_dir).join(&backup.id));
        return Err(format!("не удалось сохранить AGENTS.md: {e}"));
    }
    Ok(SavedFileOutcome {
        path: target.to_string_lossy().to_string(),
        backup_id: backup.id,
        created,
    })
}

pub fn delete_managed_file(
    data_dir: &Path,
    path: &str,
    kind: &str,
    project_path: Option<&str>,
) -> Result<FileBackupInfo, String> {
    let raw = normalize_input_path(path);
    let project = project_root(project_path)?;
    let resolved = match kind {
        "agent" => ensure_allowed_existing(&raw, &agent_roots(project.as_deref()))?,
        "rule" => ensure_allowed_rule_file(&raw, project.as_deref())?,
        _ => return Err("неизвестный тип файла".into()),
    };
    let previous = fs::read_to_string(&resolved).map_err(|e| e.to_string())?;
    let scope = if let Some(p) = &project {
        if resolved.starts_with(fs::canonicalize(p).unwrap_or_else(|_| p.clone())) { "project" } else { "global" }
    } else { "global" };
    let info = create_file_backup(
        data_dir,
        kind,
        "delete",
        &resolved,
        scope,
        project.as_deref(),
        Some(&previous),
        None,
    )?;
    fs::remove_file(&resolved).map_err(|e| format!("не удалось удалить файл: {e}"))?;
    Ok(info)
}

pub fn list_file_backups(data_dir: &Path) -> Vec<FileBackupInfo> {
    let dir = backups_dir(data_dir);
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(path.join("meta.json")) else { continue };
        if let Ok(mut info) = serde_json::from_str::<FileBackupInfo>(&raw) {
            info.has_previous = path.join("previous.txt").is_file();
            out.push(info);
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

fn verify_backup_target(info: &FileBackupInfo) -> Result<PathBuf, String> {
    let target = PathBuf::from(&info.target_path);
    let project = project_root(info.project_path.as_deref())?;
    match info.kind.as_str() {
        "agent" => {
            let roots = agent_roots(project.as_deref());
            let parent = target.parent().ok_or_else(|| "некорректный путь копии".to_string())?;
            let parent_c = canonical_or_absolute(parent);
            let allowed = roots.iter().any(|r| canonical_or_absolute(r) == parent_c || parent_c.starts_with(canonical_or_absolute(r)));
            if !allowed {
                return Err("цель резервной копии вне разрешённых каталогов агентов".into());
            }
            Ok(target)
        }
        "rule" => {
            let allowed = rule_paths(project.as_deref())
                .into_iter()
                .any(|p| canonical_or_absolute(&p) == canonical_or_absolute(&target));
            if !allowed {
                return Err("цель резервной копии не является разрешённым AGENTS.md".into());
            }
            Ok(target)
        }
        "config" => {
            let mut allowed = Vec::new();
            let cfg = config_dir();
            allowed.push(cfg.join("opencode.json"));
            allowed.push(cfg.join("opencode.jsonc"));
            if let Some(p) = project.as_deref() {
                allowed.push(p.join("opencode.json"));
                allowed.push(p.join("opencode.jsonc"));
                allowed.push(p.join(".opencode").join("opencode.json"));
                allowed.push(p.join(".opencode").join("opencode.jsonc"));
            }
            if !allowed
                .iter()
                .any(|p| canonical_or_absolute(p) == canonical_or_absolute(&target))
            {
                return Err("цель резервной копии не является разрешённым opencode.json(c)".into());
            }
            Ok(target)
        }
        _ => Err("неизвестный тип резервной копии".into()),
    }
}

pub fn restore_file_backup(data_dir: &Path, id: &str) -> Result<RestoreFileOutcome, String> {
    validate_backup_id(id)?;
    let dir = backups_dir(data_dir).join(id);
    let raw = fs::read_to_string(dir.join("meta.json")).map_err(|_| "резервная копия не найдена".to_string())?;
    let info: FileBackupInfo = serde_json::from_str(&raw).map_err(|e| format!("повреждённые метаданные копии: {e}"))?;
    let target = verify_backup_target(&info)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let current = if target.is_file() {
        Some(fs::read_to_string(&target).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let kind = info.kind.clone();
    let project = project_root(info.project_path.as_deref())?;
    let new_backup = create_file_backup(
        data_dir,
        &kind,
        "restore-replace",
        &target,
        &info.scope,
        project.as_deref(),
        current.as_deref(),
        None,
    )?;
    let mut removed = false;
    if info.existed {
        let prev = fs::read_to_string(dir.join("previous.txt"))
            .map_err(|_| "в копии отсутствует сохранённое содержимое".to_string())?;
        if let Err(e) = atomic_write_string(&target, &prev) {
            return Err(format!("не удалось восстановить файл: {e}"));
        }
    } else if target.exists() {
        if let Err(e) = fs::remove_file(&target) {
            return Err(format!("не удалось удалить созданный файл при откате: {e}"));
        }
        removed = true;
    }
    Ok(RestoreFileOutcome {
        target_path: target.to_string_lossy().to_string(),
        backup_id: Some(new_backup.id),
        removed,
    })
}

pub fn delete_file_backup(data_dir: &Path, id: &str) -> Result<(), String> {
    validate_backup_id(id)?;
    let dir = backups_dir(data_dir).join(id);
    if !dir.is_dir() {
        return Err("резервная копия не найдена".into());
    }
    fs::remove_dir_all(&dir).map_err(|e| format!("не удалось удалить копию: {e}"))
}

/// Aggregate inventory companion: list editable agents with their source path and kind.
pub fn editable_agent_paths(project_path: Option<&str>) -> Result<Vec<(String, String, String)>, String> {
    let project = project_root(project_path)?;
    let report = build_inventory(project.as_deref())?;
    let roots = agent_roots(project.as_deref());
    let mut out = Vec::new();
    for a in report.agents {
        if a.origin == "file" && a.scope != "system" {
            let p = PathBuf::from(&a.path);
            if roots.iter().any(|r| canonical_or_absolute(&p).starts_with(canonical_or_absolute(r))) {
                out.push((a.id, a.scope, a.path));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_agent() -> &'static str {
        "---\ndescription: Reviews code\nmode: subagent\npermissions:\n  - action: edit\n    resource: \"*\"\n    effect: deny\n---\nReview carefully and report findings."
    }

    #[test]
    fn validates_agent_source() {
        assert!(validate_agent_source(sample_agent()).is_ok());
        assert!(validate_agent_source("no frontmatter").is_err());
        assert!(validate_agent_source("---\nmode: bad\ndescription: x\n---\nbody").is_err());
        assert!(validate_agent_source("---\ndescription: x\nmode: subagent\n---\n").is_err());
        assert!(validate_agent_source("---\ndescription: x\nmode: subagent\npermissions:\n  - action: edit\n    resource: '*'\n    effect: allow\n---\nbody").is_ok());
        assert!(validate_agent_source("---\ndescription: x\nmode: subagent\npermissions:\n  - action: edit\n---\nbody").is_err());
    }

    #[test]
    fn project_agent_and_rule_crud_with_backups() {
        let d = tempfile::tempdir().unwrap();
        let project = d.path().join("project");
        fs::create_dir_all(&project).unwrap();
        let project_str = project.to_string_lossy().to_string();
        let data = d.path().join("appdata");

        // Agent: create, read, update, restore update, delete, restore creation.
        let saved = save_agent_file(&data, Some(&project_str), "project", None, Some("team/reviewer"), sample_agent()).unwrap();
        assert!(saved.created);
        assert!(project.join(".opencode/agents/team/reviewer.md").is_file());
        let content = read_managed_file(&saved.path, Some(&project_str), "agent").unwrap();
        assert!(content.contains("Review carefully"));
        let updated = sample_agent().replace("Review carefully", "Review very carefully");
        let saved2 = save_agent_file(&data, Some(&project_str), "project", Some(&saved.path), None, &updated).unwrap();
        assert!(!saved2.created);
        assert!(read_managed_file(&saved.path, Some(&project_str), "agent").unwrap().contains("very carefully"));
        let restored = restore_file_backup(&data, &saved2.backup_id).unwrap();
        assert!(restored.backup_id.is_some());
        assert!(read_managed_file(&saved.path, Some(&project_str), "agent").unwrap().contains("Review carefully"));
        // Create conflict is rejected.
        assert!(save_agent_file(&data, Some(&project_str), "project", None, Some("team/reviewer"), sample_agent()).is_err());
        delete_managed_file(&data, &saved.path, "agent", Some(&project_str)).unwrap();
        assert!(!Path::new(&saved.path).exists());

        // Rule: create, read, update, restore.
        let rule = save_rule_file(&data, Some(&project_str), "project", "# Rules\nUse tests.\n").unwrap();
        assert!(rule.created);
        assert_eq!(read_managed_file(&rule.path, Some(&project_str), "rule").unwrap(), "# Rules\nUse tests.\n");
        let rule2 = save_rule_file(&data, Some(&project_str), "project", "# Rules\nUse more tests.\n").unwrap();
        assert!(!rule2.created);
        restore_file_backup(&data, &rule2.backup_id).unwrap();
        assert_eq!(read_managed_file(&rule.path, Some(&project_str), "rule").unwrap(), "# Rules\nUse tests.\n");
        assert!(!list_file_backups(&data).is_empty());
        delete_file_backup(&data, &rule2.backup_id).unwrap();
    }

    #[test]
    fn backup_restore_roundtrip_for_rule() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("appdata");
        let target = d.path().join("AGENTS.md");
        fs::write(&target, "old rule\n").unwrap();
        let prev = fs::read_to_string(&target).unwrap();
        let info = create_file_backup(&data, "rule", "update", &target, "global", None, Some(&prev), Some(6)).unwrap();
        atomic_write_string(&target, "new rule\n").unwrap();
        let listed = list_file_backups(&data);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, info.id);
        assert!(listed[0].has_previous);
        delete_file_backup(&data, &info.id).unwrap();
        assert!(list_file_backups(&data).is_empty());
    }
}
