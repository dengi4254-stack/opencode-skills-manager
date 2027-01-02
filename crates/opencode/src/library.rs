//! Offline local library of validated skill packages.

use crate::manage::now_iso;
use base64::Engine;
use ocsm_core::frontmatter::parse_skill_md;
use ocsm_core::model::FileEntry;
use ocsm_core::scanner::scan_skill_dir;
use ocsm_core::util::{copy_tree, is_valid_skill_id, normalize_rel_path, safe_join, sha256_file};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const MAX_FILES: usize = 300;
const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: String,
    pub display_name: String,
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub license: String,
    pub imported_at: String,
    #[serde(default)]
    pub updated_at: String,
    pub files: Vec<LibraryFile>,
    pub total_size: u64,
    pub scan_status: String,
    pub scan_warnings: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportOutcome {
    pub imported: usize,
    pub skipped: usize,
}

fn library_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("library")
}

fn item_dir(data_dir: &Path, id: &str) -> PathBuf {
    library_dir(data_dir).join(id)
}

fn validate_id(id: &str) -> Result<(), String> {
    if !is_valid_skill_id(id) {
        return Err(format!("некорректный ID навыка: «{id}» (нужен lowercase-kebab-case)"));
    }
    Ok(())
}

fn collect_files(skill_dir: &Path) -> Result<Vec<FileEntry>, String> {
    let mut entries = Vec::new();
    let mut total = 0u64;
    for entry in WalkDir::new(skill_dir).follow_links(false).min_depth(1) {
        let entry = entry.map_err(|e| format!("ошибка обхода папки: {e}"))?;
        if entry.file_type().is_symlink() {
            return Err("папка содержит символическую ссылку — импорт отклонён".into());
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let rel_path = entry.path().strip_prefix(skill_dir).map_err(|e| e.to_string())?;
        let rel = normalize_rel_path(rel_path)?;
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!("файл {rel} больше {} МБ", MAX_FILE_BYTES / 1024 / 1024));
        }
        total = total.saturating_add(meta.len());
        if total > MAX_TOTAL_BYTES {
            return Err(format!("навык больше {} МБ", MAX_TOTAL_BYTES / 1024 / 1024));
        }
        entries.push(FileEntry {
            path: rel,
            size: meta.len(),
            sha256: sha256_file(entry.path()).map_err(|e| e.to_string())?,
        });
        if entries.len() > MAX_FILES {
            return Err(format!("в навыке больше {MAX_FILES} файлов"));
        }
    }
    if !entries.iter().any(|f| f.path == "SKILL.md") {
        return Err("в папке нет SKILL.md".into());
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

fn files_to_library(files: &[FileEntry]) -> Vec<LibraryFile> {
    files
        .iter()
        .map(|f| LibraryFile {
            path: f.path.clone(),
            size: f.size,
            sha256: f.sha256.clone(),
        })
        .collect()
}

fn parse_skill_dir(skill_dir: &Path) -> Result<(String, String, String, String, String, Vec<FileEntry>, Vec<String>), String> {
    let files = collect_files(skill_dir)?;
    let raw = fs::read_to_string(skill_dir.join("SKILL.md")).map_err(|e| format!("не удалось прочитать SKILL.md: {e}"))?;
    let parsed = parse_skill_md(&raw).map_err(|e| e.to_string())?;
    let desc = parsed.description.unwrap_or_default().trim().to_string();
    if desc.is_empty() {
        return Err("в SKILL.md отсутствует description".into());
    }
    let display_name = parsed.name.unwrap_or_default().trim().to_string();
    let license = parsed.license.unwrap_or_else(|| "unknown".into());
    let scan = scan_skill_dir(skill_dir, &files);
    if scan.status == ocsm_core::model::ScanStatus::Blocked {
        return Err("сканер безопасности заблокировал навык".into());
    }
    let warnings = scan.findings.iter().filter(|f| f.severity == ocsm_core::model::Severity::Warning).count();
    Ok((display_name, desc, license, scan.status.as_str().to_string(), String::new(), files, vec![warnings.to_string()]))
}

fn write_meta(dir: &Path, item: &LibraryItem) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(item).map_err(|e| e.to_string())?;
    ocsm_core::util::atomic_write(&dir.join("meta.json"), &data).map_err(|e| e.to_string())
}

/// Import a local directory containing SKILL.md into the offline library.
/// `id_override` is used when importing an installed skill (its directory name is the ID).
pub fn import_library_dir(
    data_dir: &Path,
    source_dir: &Path,
    id_override: Option<&str>,
    source_label: Option<&str>,
) -> Result<LibraryItem, String> {
    if !source_dir.is_dir() {
        return Err("папка навыка не найдена".into());
    }
    let id_raw = id_override
        .map(String::from)
        .or_else(|| source_dir.file_name().and_then(|n| n.to_str()).map(String::from))
        .ok_or_else(|| "не удалось определить ID навыка".to_string())?;
    validate_id(&id_raw)?;
    let dir = item_dir(data_dir, &id_raw);
    if dir.exists() {
        return Err(format!("навык «{id_raw}» уже есть в библиотеке"));
    }
    let skill_src = source_dir;
    let parsed = parse_skill_dir(skill_src);
    let (name, desc, license, scan_status, _, files, warns) = parsed?;
    let warnings: usize = warns.first().and_then(|s| s.parse().ok()).unwrap_or(0);
    let display_name = if name.trim().is_empty() { id_raw.clone() } else { name.trim().to_string() };
    let (category, _) = ocsm_core::classify_category(&id_raw, &display_name, &desc, None, "");
    let skill_dst = dir.join("skill");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Err(e) = copy_tree(skill_src, &skill_dst) {
        let _ = fs::remove_dir_all(&dir);
        return Err(format!("не удалось скопировать навык: {e}"));
    }
    let total_size = files.iter().map(|f| f.size).sum();
    let now = now_iso();
    let item = LibraryItem {
        id: id_raw,
        display_name,
        description: desc,
        category: category.to_string(),
        tags: vec!["библиотека".into()],
        notes: String::new(),
        source: source_label.unwrap_or("Локальная папка").to_string(),
        license,
        imported_at: now.clone(),
        updated_at: now,
        files: files_to_library(&files),
        total_size,
        scan_status,
        scan_warnings: warnings,
    };
    write_meta(&dir, &item)?;
    Ok(item)
}

pub fn list_library(data_dir: &Path) -> Vec<LibraryItem> {
    let root = library_dir(data_dir);
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else { return out };
    for entry in entries.flatten() {
        let path = entry.path().join("meta.json");
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(item) = serde_json::from_str::<LibraryItem>(&raw) {
                out.push(item);
            }
        }
    }
    out.sort_by(|a, b| b.imported_at.cmp(&a.imported_at).then(a.id.cmp(&b.id)));
    out
}

pub fn get_library_item(data_dir: &Path, id: &str) -> Result<LibraryItem, String> {
    validate_id(id)?;
    let path = item_dir(data_dir, id).join("meta.json");
    let raw = fs::read_to_string(path).map_err(|_| format!("навык «{id}» не найден в библиотеке"))?;
    serde_json::from_str(&raw).map_err(|e| format!("повреждены метаданные библиотеки: {e}"))
}

pub fn library_skill_dir(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    validate_id(id)?;
    let dir = item_dir(data_dir, id).join("skill");
    if !dir.is_dir() {
        return Err(format!("файлы навыка «{id}» не найдены в библиотеке"));
    }
    Ok(dir)
}

pub fn update_library_meta(
    data_dir: &Path,
    id: &str,
    tags: Vec<String>,
    notes: String,
) -> Result<LibraryItem, String> {
    let mut item = get_library_item(data_dir, id)?;
    let mut clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_lowercase().chars().take(40).collect::<String>())
        .filter(|t| !t.is_empty())
        .collect();
    clean_tags.sort();
    clean_tags.dedup();
    clean_tags.truncate(20);
    item.tags = clean_tags;
    item.notes = notes.trim().chars().take(4000).collect();
    item.updated_at = now_iso();
    write_meta(&item_dir(data_dir, id), &item)?;
    Ok(item)
}

pub fn delete_library_item(data_dir: &Path, id: &str) -> Result<(), String> {
    validate_id(id)?;
    let dir = item_dir(data_dir, id);
    if !dir.is_dir() {
        return Err("навык не найден в библиотеке".into());
    }
    fs::remove_dir_all(dir).map_err(|e| format!("не удалось удалить из библиотеки: {e}"))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleFile {
    path: String,
    data: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleItem {
    meta: LibraryItem,
    files: Vec<BundleFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LibraryBundle {
    schema_version: u32,
    exported_at: String,
    items: Vec<BundleItem>,
}

/// Serialize the whole library (metadata + files) into one portable JSON bundle.
pub fn export_library_bundle(data_dir: &Path) -> Result<String, String> {
    let items = list_library(data_dir);
    let mut out = Vec::new();
    let b64 = base64::engine::general_purpose::STANDARD;
    for meta in items {
        let skill_dir = library_skill_dir(data_dir, &meta.id)?;
        let mut files = Vec::new();
        for f in &meta.files {
            let p = safe_join(&skill_dir, &f.path)?;
            let bytes = fs::read(&p).map_err(|e| format!("не удалось прочитать {}: {e}", f.path))?;
            files.push(BundleFile { path: f.path.clone(), data: b64.encode(bytes) });
        }
        out.push(BundleItem { meta, files });
    }
    let bundle = LibraryBundle {
        schema_version: 1,
        exported_at: now_iso(),
        items: out,
    };
    serde_json::to_string(&bundle).map_err(|e| e.to_string())
}

pub fn import_library_bundle(data_dir: &Path, json: &str) -> Result<LibraryImportOutcome, String> {
    if json.len() > 200 * 1024 * 1024 {
        return Err("файл библиотеки слишком большой".into());
    }
    let bundle: LibraryBundle = serde_json::from_str(json).map_err(|e| format!("некорректный файл библиотеки: {e}"))?;
    if bundle.schema_version != 1 {
        return Err("неподдерживаемая версия файла библиотеки".into());
    }
    if bundle.items.len() > 500 {
        return Err("слишком много навыков в файле библиотеки".into());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for bundle_item in bundle.items {
        let id = bundle_item.meta.id.clone();
        if validate_id(&id).is_err() || item_dir(data_dir, &id).exists() {
            skipped += 1;
            continue;
        }
        let dir = item_dir(data_dir, &id);
        let skill_dir = dir.join("skill");
        fs::create_dir_all(&skill_dir).map_err(|e| e.to_string())?;
        let mut write_ok = true;
        for f in &bundle_item.files {
            let rel = match normalize_rel_path(Path::new(&f.path)) {
                Ok(r) => r,
                Err(_) => {
                    write_ok = false;
                    break;
                }
            };
            let bytes = match b64.decode(&f.data) {
                Ok(b) if b.len() as u64 <= MAX_FILE_BYTES => b,
                _ => {
                    write_ok = false;
                    break;
                }
            };
            let dest = match safe_join(&skill_dir, &rel) {
                Ok(p) => p,
                Err(_) => {
                    write_ok = false;
                    break;
                }
            };
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::write(&dest, &bytes).is_err() {
                write_ok = false;
                break;
            }
        }
        if !write_ok {
            let _ = fs::remove_dir_all(&dir);
            skipped += 1;
            continue;
        }
        match parse_skill_dir(&skill_dir) {
            Ok((_, _, _, scan_status, _, files, warns)) => {
                let warnings = warns.first().and_then(|s| s.parse().ok()).unwrap_or(0);
                let mut meta = bundle_item.meta;
                meta.id = id.clone();
                meta.files = files_to_library(&files);
                meta.total_size = meta.files.iter().map(|f| f.size).sum();
                meta.scan_status = scan_status;
                meta.scan_warnings = warnings;
                meta.updated_at = now_iso();
                if meta.imported_at.trim().is_empty() {
                    meta.imported_at = meta.updated_at.clone();
                }
                write_meta(&dir, &meta)?;
                imported += 1;
            }
            Err(_) => {
                let _ = fs::remove_dir_all(&dir);
                skipped += 1;
            }
        }
    }
    Ok(LibraryImportOutcome { imported, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_skill(dir: &Path, id: &str) {
        let skill = dir.join(id);
        fs::create_dir_all(skill.join("references")).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: Demo Skill\ndescription: Helps with demo tasks\nlicense: MIT\n---\n\nUse the guide.",
        )
        .unwrap();
        fs::write(skill.join("references").join("guide.md"), "guide body").unwrap();
    }

    #[test]
    fn import_list_meta_export_import_and_delete() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("appdata");
        let src = d.path().join("src");
        make_skill(&src, "demo-skill");
        let item = import_library_dir(&data, &src.join("demo-skill"), None, Some("Тест")).unwrap();
        assert_eq!(item.id, "demo-skill");
        assert_eq!(item.files.len(), 2);
        assert_eq!(list_library(&data).len(), 1);
        let updated = update_library_meta(&data, "demo-skill", vec!["Demo".into(), " demo ".into()], "заметка".into()).unwrap();
        assert_eq!(updated.tags, vec!["demo"]);
        assert_eq!(updated.notes, "заметка");
        let bundle = export_library_bundle(&data).unwrap();
        let data2 = d.path().join("appdata2");
        let res = import_library_bundle(&data2, &bundle).unwrap();
        assert_eq!(res.imported, 1);
        assert_eq!(list_library(&data2)[0].id, "demo-skill");
        assert_eq!(list_library(&data2)[0].notes, "заметка");
        let res2 = import_library_bundle(&data2, &bundle).unwrap();
        assert_eq!(res2.skipped, 1);
        delete_library_item(&data, "demo-skill").unwrap();
        assert!(list_library(&data).is_empty());
    }

    #[test]
    fn rejects_missing_skill_md_and_symlink_unsafe_names() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("appdata");
        let empty = d.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(import_library_dir(&data, &empty, Some("empty-skill"), None).is_err());
        let bad = d.path().join("Bad_Name");
        make_skill(&bad, "");
        // id override bypasses folder name, so validate the explicit id instead.
        assert!(import_library_dir(&data, &bad, Some("Bad_Name"), None).is_err());
    }
}
