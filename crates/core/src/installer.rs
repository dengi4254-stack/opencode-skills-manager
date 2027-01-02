use crate::model::{FileEntry, ScanStatus, Severity, SkillEntry, SourceRef, TrustLevel};
use crate::scanner::scan_skill_dir;
use crate::util::{
    atomic_write, is_valid_skill_id, move_path, normalize_rel_string, safe_join, sha256_file,
    sha256_hex,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const STATE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum InstallError {
    #[error("некорректный ID навыка: {0}")]
    InvalidId(String),
    #[error("некорректный путь: {0}")]
    InvalidPath(String),
    #[error("в манифесте навыка {0} нет SKILL.md")]
    MissingSkillMd(String),
    #[error("файл отсутствует в загруженном пакете: {0}")]
    MissingFile(String),
    #[error("несовпадение размера файла {path}: ожидалось {expected}, получено {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    #[error("несовпадение SHA-256 файла {path}")]
    HashMismatch { path: String },
    #[error("сканер безопасности заблокировал установку: {0}")]
    Blocked(String),
    #[error("сканер нашёл {0} предупреждений, требуется подтверждение пользователя")]
    WarningsNotAccepted(usize),
    #[error("конфликт: навык с тем же ID уже установлен внешним способом: {0}")]
    ExternalConflict(PathBuf),
    #[error("навык изменялся пользователем: {0}")]
    Modified(PathBuf),
    #[error("ошибка файловой системы: {0}")]
    Io(String),
    #[error("ошибка состояния: {0}")]
    State(String),
}

impl From<std::io::Error> for InstallError {
    fn from(value: std::io::Error) -> Self {
        InstallError::Io(value.to_string())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InstalledSkill {
    pub id: String,
    pub display_name: String,
    pub description: String,
    #[serde(default)]
    pub summary_ru: Option<String>,
    pub category: String,
    pub trust: TrustLevel,
    /// "global" or "project"
    pub scope: String,
    #[serde(default)]
    pub project_path: Option<String>,
    pub target_dir: String,
    pub source: SourceRef,
    pub manifest_hash: String,
    pub files: Vec<FileEntry>,
    pub installed_at: String,
    #[serde(default)]
    pub license: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InstallState {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub installs: BTreeMap<String, InstalledSkill>,
}

fn default_schema() -> u32 {
    STATE_SCHEMA_VERSION
}

impl Default for InstallState {
    fn default() -> Self {
        InstallState {
            schema_version: STATE_SCHEMA_VERSION,
            installs: BTreeMap::new(),
        }
    }
}

pub fn state_key(target_dir: &Path) -> String {
    target_dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

pub fn load_state(path: &Path) -> Result<InstallState, InstallError> {
    if !path.exists() {
        return Ok(InstallState::default());
    }
    let raw = fs::read_to_string(path).map_err(|e| InstallError::State(e.to_string()))?;
    if raw.trim().is_empty() {
        return Ok(InstallState::default());
    }
    let state: InstallState =
        serde_json::from_str(&raw).map_err(|e| InstallError::State(format!("JSON: {e}")))?;
    if state.schema_version != STATE_SCHEMA_VERSION {
        return Err(InstallError::State(format!(
            "неподдерживаемая версия состояния: {}",
            state.schema_version
        )));
    }
    Ok(state)
}

pub fn save_state(path: &Path, state: &InstallState) -> Result<(), InstallError> {
    let data = serde_json::to_vec_pretty(state).map_err(|e| InstallError::State(e.to_string()))?;
    atomic_write(path, &data)?;
    Ok(())
}

fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[derive(Clone, Debug)]
pub struct InstallOptions {
    pub accept_warnings: bool,
    pub allow_external: bool,
    pub allow_modified: bool,
    pub backup_dir: PathBuf,
    pub scope: String,
    pub project_path: Option<PathBuf>,
    pub now: String,
}

impl InstallOptions {
    pub fn new(backup_dir: PathBuf, scope: &str, now: &str) -> Self {
        InstallOptions {
            accept_warnings: true,
            allow_external: false,
            allow_modified: false,
            backup_dir,
            scope: scope.to_string(),
            project_path: None,
            now: now.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct InstallResult {
    pub target_dir: PathBuf,
    pub backup_dir: Option<PathBuf>,
    pub state_key: String,
    pub installed: InstalledSkill,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ModificationReport {
    pub modified: bool,
    pub missing: Vec<String>,
    pub changed: Vec<String>,
    pub extra: Vec<String>,
}

/// Check whether files on disk differ from the installed manifest.
pub fn check_installed_modifications(
    target_dir: &Path,
    installed: &InstalledSkill,
) -> ModificationReport {
    let mut report = ModificationReport::default();
    if !target_dir.exists() {
        report.modified = true;
        report.missing = installed.files.iter().map(|f| f.path.clone()).collect();
        return report;
    }
    let expected: BTreeMap<&str, &FileEntry> = installed
        .files
        .iter()
        .map(|f| (f.path.as_str(), f))
        .collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for entry in walkdir::WalkDir::new(target_dir)
        .follow_links(false)
        .min_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() && !entry.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if matches!(name.as_ref(), ".DS_Store" | "Thumbs.db" | "desktop.ini") {
            continue;
        }
        let rel = match entry.path().strip_prefix(target_dir).ok().and_then(|p| normalize_rel_string(&p.to_string_lossy()).ok()) {
            Some(r) => r,
            None => continue,
        };
        seen.insert(rel.clone());
        match expected.get(rel.as_str()) {
            None => report.extra.push(rel),
            Some(exp) => {
                let modified = entry.file_type().is_symlink()
                    || entry
                        .metadata()
                        .map(|m| m.len() != exp.size)
                        .unwrap_or(true)
                    || sha256_file(entry.path()).map(|h| h != exp.sha256).unwrap_or(true);
                if modified {
                    report.changed.push(rel);
                }
            }
        }
    }
    for f in &installed.files {
        if !seen.contains(&f.path) {
            report.missing.push(f.path.clone());
        }
    }
    report.missing.sort();
    report.changed.sort();
    report.extra.sort();
    report.modified = !(report.missing.is_empty() && report.changed.is_empty() && report.extra.is_empty());
    report
}

/// Check candidate skill locations for existing skills with the same ID.
/// OpenCode V2 accepts both `<root>/<id>/SKILL.md` and a flat `<root>/<id>.md`.
pub fn find_conflicts(id: &str, roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let dir = root.join(id);
        if dir.exists() {
            out.push(dir);
        }
        let flat = root.join(format!("{id}.md"));
        if flat.exists() {
            out.push(flat);
        }
    }
    out
}

fn backup_existing(target: &Path, backup_dir: &Path, id: &str) -> Result<PathBuf, InstallError> {
    fs::create_dir_all(backup_dir)?;
    let mut dest = backup_dir.join(format!("{id}-{}", unix_nanos()));
    let mut n = 1;
    while dest.exists() {
        dest = backup_dir.join(format!("{id}-{}-{n}", unix_nanos()));
        n += 1;
    }
    move_path(target, &dest).map_err(|e| {
        InstallError::Io(format!(
            "не удалось переместить существующий навык в резервную копию {}: {e}",
            dest.display()
        ))
    })?;
    Ok(dest)
}

/// Install or update a skill from a local bundle directory (downloaded and unpacked by the app).
/// The bundle is verified against the catalog manifest; nothing is executed.
pub fn install_skill(
    entry: &SkillEntry,
    bundle_dir: &Path,
    target_root: &Path,
    state_path: &Path,
    options: &InstallOptions,
) -> Result<InstallResult, InstallError> {
    if !is_valid_skill_id(&entry.id) {
        return Err(InstallError::InvalidId(entry.id.clone()));
    }
    if entry.files.is_empty() || !entry.files.iter().any(|f| f.path == "SKILL.md") {
        return Err(InstallError::MissingSkillMd(entry.id.clone()));
    }

    // Validate manifest paths and uniqueness.
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for f in &entry.files {
        let norm = normalize_rel_string(&f.path).map_err(InstallError::InvalidPath)?;
        if norm != f.path || !seen.insert(norm) {
            return Err(InstallError::InvalidPath(format!(
                "дублирующийся или ненормализованный путь: {}",
                f.path
            )));
        }
    }

    fs::create_dir_all(target_root)?;
    let target = target_root.join(&entry.id);
    let key = state_key(&target);
    let mut state = load_state(state_path)?;

    let existed = target.exists();
    if existed {
        match state.installs.get(&key) {
            None => {
                if !options.allow_external {
                    return Err(InstallError::ExternalConflict(target));
                }
            }
            Some(installed) => {
                let report = check_installed_modifications(&target, installed);
                if report.modified && !options.allow_modified {
                    return Err(InstallError::Modified(target));
                }
            }
        }
    }

    // Verify bundle contents before touching the target.
    let mut resolved: Vec<(String, u64, String)> = Vec::new();
    for f in &entry.files {
        let src = safe_join(bundle_dir, &f.path).map_err(InstallError::InvalidPath)?;
        let meta = fs::symlink_metadata(&src)
            .map_err(|_| InstallError::MissingFile(f.path.clone()))?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err(InstallError::InvalidPath(format!(
                "ожидался обычный файл: {}",
                f.path
            )));
        }
        if meta.len() != f.size {
            return Err(InstallError::SizeMismatch {
                path: f.path.clone(),
                expected: f.size,
                actual: meta.len(),
            });
        }
        let actual = sha256_file(&src)?;
        if !actual.eq_ignore_ascii_case(&f.sha256) {
            return Err(InstallError::HashMismatch {
                path: f.path.clone(),
            });
        }
        resolved.push((f.path.clone(), f.size, f.sha256.clone()));
    }

    let staging = target_root.join(format!(".ocsm-staging-{}-{}", entry.id, unix_nanos()));
    let cleanup = |p: &Path| {
        let _ = fs::remove_dir_all(p);
    };

    // Populate staging only from verified files (never copy extra bundle contents).
    for (rel, _, _) in &resolved {
        let src = safe_join(bundle_dir, rel).map_err(InstallError::InvalidPath)?;
        let dst = safe_join(&staging, rel).map_err(InstallError::InvalidPath)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&src, &dst)?;
    }

    // Re-scan the staged copy so install-time content is what gets verified.
    let staged_files: Vec<FileEntry> = resolved
        .iter()
        .map(|(path, size, sha)| FileEntry {
            path: path.clone(),
            size: *size,
            sha256: sha.clone(),
        })
        .collect();
    let staged_scan = scan_skill_dir(&staging, &staged_files);
    if staged_scan.status == ScanStatus::Blocked {
        cleanup(&staging);
        let codes = staged_scan
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Critical)
            .map(|f| f.code.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(InstallError::Blocked(codes));
    }
    let warnings = staged_scan
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .count();
    if warnings > 0 && !options.accept_warnings {
        cleanup(&staging);
        return Err(InstallError::WarningsNotAccepted(warnings));
    }

    let mut backup_path: Option<PathBuf> = None;
    if existed {
        match backup_existing(&target, &options.backup_dir, &entry.id) {
            Ok(b) => backup_path = Some(b),
            Err(e) => {
                cleanup(&staging);
                return Err(e);
            }
        }
    }

    if let Err(e) = move_path(&staging, &target) {
        cleanup(&staging);
        if let Some(b) = &backup_path {
            let _ = move_path(b, &target);
        }
        return Err(InstallError::Io(format!(
            "не удалось заменить каталог навыка: {e}"
        )));
    }

    let installed = InstalledSkill {
        id: entry.id.clone(),
        display_name: entry.display_name.clone(),
        description: entry.description.clone(),
        summary_ru: entry.summary_ru.clone(),
        category: entry.category.clone(),
        trust: entry.trust,
        scope: options.scope.clone(),
        project_path: options.project_path.as_ref().map(|p| p.to_string_lossy().to_string()),
        target_dir: target.to_string_lossy().to_string(),
        source: entry.source.clone(),
        manifest_hash: entry.manifest_hash.clone(),
        files: entry.files.clone(),
        installed_at: options.now.clone(),
        license: entry.license.clone(),
    };
    state.installs.insert(key.clone(), installed.clone());
    if let Err(e) = save_state(state_path, &state) {
        // Roll back the file operation.
        let _ = move_path(&target, &staging);
        cleanup(&staging);
        if let Some(b) = &backup_path {
            let _ = move_path(b, &target);
        }
        return Err(e);
    }

    Ok(InstallResult {
        target_dir: target,
        backup_dir: backup_path,
        state_key: key,
        installed,
    })
}

#[derive(Clone, Debug)]
pub struct RemoveResult {
    pub removed: bool,
    pub backup_dir: Option<PathBuf>,
}

/// Remove an installed skill safely. By default only skills tracked by the app are removed.
pub fn uninstall_skill(
    target_root: &Path,
    id: &str,
    state_path: &Path,
    force: bool,
    backup_dir: &Path,
) -> Result<RemoveResult, InstallError> {
    if !is_valid_skill_id(id) {
        return Err(InstallError::InvalidId(id.to_string()));
    }
    let target = target_root.join(id);
    let key = state_key(&target);
    let mut state = load_state(state_path)?;
    let installed = state.installs.get(&key).cloned();
    if !target.exists() {
        state.installs.remove(&key);
        save_state(state_path, &state)?;
        return Ok(RemoveResult {
            removed: false,
            backup_dir: None,
        });
    }
    match installed {
        Some(ref inst) => {
            let report = check_installed_modifications(&target, inst);
            if report.modified && !force {
                return Err(InstallError::Modified(target));
            }
        }
        None => {
            if !force {
                return Err(InstallError::ExternalConflict(target));
            }
        }
    }
    let backup = backup_existing(&target, backup_dir, id)?;
    state.installs.remove(&key);
    save_state(state_path, &state)?;
    Ok(RemoveResult {
        removed: true,
        backup_dir: Some(backup),
    })
}

// Helper used by tests and by the app to compute a manifest hash for ad-hoc files.
pub fn manifest_hash(files: &[FileEntry]) -> String {
    let mut hasher = sha2::Sha256::new();
    use sha2::Digest;
    let mut sorted = files.to_vec();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    for f in &sorted {
        hasher.update(f.path.as_bytes());
        hasher.update([0]);
        hasher.update(f.sha256.as_bytes());
        hasher.update(b"\n");
    }
    hex::encode(hasher.finalize())
}

pub fn file_entry_from_path(path: &Path, rel: &str) -> std::io::Result<FileEntry> {
    let bytes = fs::read(path)?;
    Ok(FileEntry {
        path: rel.to_string(),
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ScanReport, TrustLevel};
    use tempfile::tempdir;

    fn make_bundle(root: &Path, body: &str, extra_script: bool) -> SkillEntry {
        let dir = root.join("bundle");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), body).unwrap();
        let mut files = vec![FileEntry {
            path: "SKILL.md".into(),
            size: fs::metadata(dir.join("SKILL.md")).unwrap().len(),
            sha256: sha256_file(&dir.join("SKILL.md")).unwrap(),
        }];
        if extra_script {
            fs::create_dir_all(dir.join("scripts")).unwrap();
            fs::write(dir.join("scripts/run.py"), "print('hi')\n").unwrap();
            files.push(FileEntry {
                path: "scripts/run.py".into(),
                size: fs::metadata(dir.join("scripts/run.py")).unwrap().len(),
                sha256: sha256_file(&dir.join("scripts/run.py")).unwrap(),
            });
        }
        let hash = manifest_hash(&files);
        SkillEntry {
            id: "demo-skill".into(),
            display_name: "Demo Skill".into(),
            description: "Demo description".into(),
            summary_ru: None,
            category: "dev".into(),
            tags: vec![],
            trust: TrustLevel::Verified,
            primary: true,
            source: SourceRef {
                source_id: "fixture".into(),
                repo: "owner/repo".into(),
                commit: "deadbeef".into(),
                path: "skills/demo-skill".into(),
                license: "MIT".into(),
                trust: TrustLevel::Verified,
                url: "https://github.com/owner/repo".into(),
                stars: None,
            },
            files,
            manifest_hash: hash,
            scan: ScanReport::default(),
            deps: Default::default(),
            total_size: 0,
            context_chars: 10,
            license: Some("MIT".into()),
        }
    }

    fn opts(root: &Path) -> InstallOptions {
        let mut o = InstallOptions::new(root.join("backups"), "global", "2027-01-01T00:00:00Z");
        o.accept_warnings = true;
        o
    }

    #[test]
    fn install_then_update_backup_and_uninstall() {
        let t = tempdir().unwrap();
        let bundle_root = t.path().join("dl");
        let target_root = t.path().join("opencode/skills");
        let state_path = t.path().join("state.json");
        let entry = make_bundle(&bundle_root, "---\nname: Demo\ndescription: Demo\n---\nSafe body\n", false);

        let res = install_skill(&entry, &bundle_root.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap();
        assert!(target_root.join("demo-skill/SKILL.md").exists());
        assert!(res.backup_dir.is_none());
        let st = load_state(&state_path).unwrap();
        assert_eq!(st.installs.len(), 1);

        // Update with changed content and a script (warning accepted).
        let bundle2 = t.path().join("dl2");
        let entry2 = make_bundle(&bundle2, "---\nname: Demo\ndescription: Demo v2\n---\nSafe body v2\n", true);
        let res2 = install_skill(&entry2, &bundle2.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap();
        assert!(res2.backup_dir.is_some());
        assert!(fs::read_to_string(target_root.join("demo-skill/SKILL.md")).unwrap().contains("v2"));
        let backups = fs::read_dir(t.path().join("backups")).unwrap().count();
        assert_eq!(backups, 1);

        // Uninstall moves to backup and clears state.
        let rem = uninstall_skill(&target_root, "demo-skill", &state_path, false, &t.path().join("backups")).unwrap();
        assert!(rem.removed);
        assert!(!target_root.join("demo-skill").exists());
        assert!(load_state(&state_path).unwrap().installs.is_empty());
    }

    #[test]
    fn rejects_hash_mismatch_and_external_conflict() {
        let t = tempdir().unwrap();
        let bundle_root = t.path().join("dl");
        let target_root = t.path().join("skills");
        let state_path = t.path().join("state.json");
        let mut entry = make_bundle(&bundle_root, "---\nname: Demo\ndescription: Demo\n---\nbody\n", false);
        entry.files[0].sha256 = "0".repeat(64);
        let err = install_skill(&entry, &bundle_root.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap_err();
        assert!(matches!(err, InstallError::HashMismatch { .. }));

        let mut good = make_bundle(&bundle_root, "---\nname: Demo\ndescription: Demo\n---\nbody\n", false);
        good.id = "external-skill".into();
        let external = target_root.join("external-skill");
        fs::create_dir_all(&external).unwrap();
        fs::write(external.join("SKILL.md"), "keep me").unwrap();
        let err = install_skill(&good, &bundle_root.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap_err();
        assert!(matches!(err, InstallError::ExternalConflict(_)));
        assert_eq!(fs::read_to_string(external.join("SKILL.md")).unwrap(), "keep me");
    }

    #[test]
    fn detects_modified_and_blocks_overwrite() {
        let t = tempdir().unwrap();
        let bundle_root = t.path().join("dl");
        let target_root = t.path().join("skills");
        let state_path = t.path().join("state.json");
        let entry = make_bundle(&bundle_root, "---\nname: Demo\ndescription: Demo\n---\nbody\n", false);
        install_skill(&entry, &bundle_root.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap();
        fs::write(target_root.join("demo-skill/SKILL.md"), "my edits").unwrap();
        let err = install_skill(&entry, &bundle_root.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap_err();
        assert!(matches!(err, InstallError::Modified(_)));
        let err = uninstall_skill(&target_root, "demo-skill", &state_path, false, &t.path().join("backups")).unwrap_err();
        assert!(matches!(err, InstallError::Modified(_)));
    }

    #[test]
    fn modifies_only_target() {
        let t = tempdir().unwrap();
        let bundle_root = t.path().join("dl");
        let target_root = t.path().join("skills");
        let state_path = t.path().join("state.json");
        let entry = make_bundle(&bundle_root, "---\nname: Demo\ndescription: Demo\n---\nbody\n", false);
        let other = target_root.join("keep-me");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("SKILL.md"), "other").unwrap();
        install_skill(&entry, &bundle_root.join("bundle"), &target_root, &state_path, &opts(t.path())).unwrap();
        uninstall_skill(&target_root, "demo-skill", &state_path, false, &t.path().join("backups")).unwrap();
        assert!(other.join("SKILL.md").exists());
    }

    #[test]
    fn find_conflicts_detects_directories_and_flat_markdown() {
        let t = tempdir().unwrap();
        let root = t.path();
        fs::create_dir_all(root.join("dir-skill")).unwrap();
        fs::write(root.join("flat-skill.md"), "---\nname: Flat\ndescription: Flat\n---\nbody").unwrap();
        let conflicts = find_conflicts("flat-skill", &[root.to_path_buf()]);
        assert_eq!(conflicts, vec![root.join("flat-skill.md")]);
        let conflicts = find_conflicts("dir-skill", &[root.to_path_buf()]);
        assert_eq!(conflicts, vec![root.join("dir-skill")]);
    }
}
