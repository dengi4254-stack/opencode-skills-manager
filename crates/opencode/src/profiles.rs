//! User profiles (bundles of Skills, file-based Agents, AGENTS.md and MCP)
//! with application history for rollback.

use crate::manage::now_iso;
use crate::mcp::McpServerInput;
use ocsm_core::util::atomic_write;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProfileAgent {
    pub id: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMcp {
    pub name: String,
    pub input: McpServerInput,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_scope")]
    pub target_scope: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub agents: Vec<ProfileAgent>,
    #[serde(default)]
    pub agents_md: Option<String>,
    #[serde(default)]
    pub mcp: Vec<ProfileMcp>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn default_scope() -> String {
    "global".into()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SkillInstallRef {
    pub id: String,
    pub scope: String,
    #[serde(default)]
    pub project_path: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedSkillRef {
    pub id: String,
    pub scope: String,
    #[serde(default)]
    pub project_path: Option<String>,
    pub backup_name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRunInput {
    pub profile_id: String,
    pub profile_name: String,
    #[serde(default)]
    pub file_backups: Vec<String>,
    #[serde(default)]
    pub installed_skills: Vec<SkillInstallRef>,
    #[serde(default)]
    pub updated_skills: Vec<UpdatedSkillRef>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRun {
    pub id: String,
    #[serde(flatten)]
    pub input: ProfileRunInput,
    pub applied_at: String,
    #[serde(default)]
    pub rolled_back: bool,
    #[serde(default)]
    pub rolled_back_at: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct ProfileStore {
    #[serde(default = "default_schema")]
    schema_version: u32,
    #[serde(default)]
    profiles: Vec<Profile>,
    #[serde(default)]
    history: Vec<ProfileRun>,
}

fn default_schema() -> u32 {
    1
}

impl Default for ProfileStore {
    fn default() -> Self {
        ProfileStore {
            schema_version: 1,
            profiles: Vec::new(),
            history: Vec::new(),
        }
    }
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("profiles.json")
}

fn load_store(data_dir: &Path) -> Result<ProfileStore, String> {
    let path = store_path(data_dir);
    if !path.exists() {
        return Ok(ProfileStore::default());
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let store: ProfileStore = serde_json::from_str(&raw).map_err(|e| format!("повреждён profiles.json: {e}"))?;
    if store.schema_version != 1 {
        return Err(format!("неподдерживаемая версия profiles.json: {}", store.schema_version));
    }
    Ok(store)
}

fn save_store(data_dir: &Path, store: &ProfileStore) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    atomic_write(&store_path(data_dir), &data).map_err(|e| format!("не удалось сохранить профили: {e}"))
}

fn new_id(prefix: &str) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{prefix}-{nanos}")
}

pub fn list_profiles(data_dir: &Path) -> Result<Vec<Profile>, String> {
    let mut profiles = load_store(data_dir)?.profiles;
    profiles.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.name.cmp(&b.name)));
    Ok(profiles)
}

pub fn save_profile(data_dir: &Path, mut profile: Profile) -> Result<Profile, String> {
    let name = profile.name.trim().to_string();
    if name.is_empty() {
        return Err("укажите название профиля".into());
    }
    if profile.target_scope != "global" && profile.target_scope != "project" {
        return Err("область профиля должна быть global или project".into());
    }
    profile.name = name.chars().take(120).collect();
    profile.description = profile.description.trim().chars().take(2000).collect();
    profile.skills.retain(|s| !s.trim().is_empty());
    profile.skills.sort();
    profile.skills.dedup();
    profile.agents.sort_by(|a, b| a.id.cmp(&b.id));
    profile.agents.dedup_by(|a, b| a.id == b.id);
    profile.mcp.sort_by(|a, b| a.name.cmp(&b.name));
    profile.mcp.dedup_by(|a, b| a.name == b.name);
    let mut store = load_store(data_dir)?;
    let now = now_iso();
    if profile.id.trim().is_empty() {
        profile.id = new_id("profile");
        profile.created_at = now.clone();
        profile.updated_at = now;
        store.profiles.push(profile.clone());
    } else {
        let existing = store
            .profiles
            .iter_mut()
            .find(|p| p.id == profile.id)
            .ok_or_else(|| "профиль не найден".to_string())?;
        profile.created_at = if existing.created_at.is_empty() { now.clone() } else { existing.created_at.clone() };
        profile.updated_at = now;
        *existing = profile.clone();
    }
    save_store(data_dir, &store)?;
    Ok(profile)
}

pub fn delete_profile(data_dir: &Path, id: &str) -> Result<(), String> {
    let mut store = load_store(data_dir)?;
    let before = store.profiles.len();
    store.profiles.retain(|p| p.id != id);
    if store.profiles.len() == before {
        return Err("профиль не найден".into());
    }
    save_store(data_dir, &store)
}

pub fn duplicate_profile(data_dir: &Path, id: &str) -> Result<Profile, String> {
    let store = load_store(data_dir)?;
    let source = store
        .profiles
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "профиль не найден".to_string())?
        .clone();
    let mut copy = source;
    copy.id = String::new();
    copy.name = format!("{} (копия)", copy.name);
    copy.created_at = String::new();
    copy.updated_at = String::new();
    drop(store);
    save_profile(data_dir, copy)
}

pub fn export_profiles(data_dir: &Path) -> Result<String, String> {
    let store = load_store(data_dir)?;
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Bundle {
        schema_version: u32,
        exported_at: String,
        profiles: Vec<Profile>,
    }
    serde_json::to_string_pretty(&Bundle {
        schema_version: 1,
        exported_at: now_iso(),
        profiles: store.profiles,
    })
    .map_err(|e| e.to_string())
}

pub fn import_profiles(data_dir: &Path, json: &str) -> Result<usize, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Bundle {
        #[serde(default)]
        profiles: Vec<Profile>,
    }
    let bundle: Bundle = serde_json::from_str(json).map_err(|e| format!("некорректный файл профилей: {e}"))?;
    if bundle.profiles.len() > 200 {
        return Err("слишком много профилей в файле (максимум 200)".into());
    }
    let mut store = load_store(data_dir)?;
    let mut imported = 0usize;
    for mut p in bundle.profiles {
        let base_name = if p.name.trim().is_empty() { "Импортированный профиль".to_string() } else { p.name.trim().to_string() };
        if store.profiles.iter().any(|x| x.id == p.id && !p.id.is_empty()) || store.profiles.iter().any(|x| x.name == base_name) {
            p.id = String::new();
            p.name = format!("{base_name} (импорт)");
        }
        if p.target_scope != "project" {
            p.target_scope = "global".into();
        }
        if p.id.trim().is_empty() {
            p.id = new_id("profile");
        }
        p.created_at = now_iso();
        p.updated_at = p.created_at.clone();
        store.profiles.push(p);
        imported += 1;
    }
    save_store(data_dir, &store)?;
    Ok(imported)
}

pub fn list_profile_runs(data_dir: &Path) -> Result<Vec<ProfileRun>, String> {
    let mut runs = load_store(data_dir)?.history;
    runs.sort_by(|a, b| b.applied_at.cmp(&a.applied_at).then(b.id.cmp(&a.id)));
    runs.truncate(100);
    Ok(runs)
}

pub fn record_profile_run(data_dir: &Path, input: ProfileRunInput) -> Result<ProfileRun, String> {
    let mut store = load_store(data_dir)?;
    let run = ProfileRun {
        id: new_id("run"),
        input,
        applied_at: now_iso(),
        rolled_back: false,
        rolled_back_at: None,
    };
    store.history.push(run.clone());
    if store.history.len() > 100 {
        let excess = store.history.len() - 100;
        store.history.drain(0..excess);
    }
    save_store(data_dir, &store)?;
    Ok(run)
}

pub fn get_profile_run(data_dir: &Path, id: &str) -> Result<ProfileRun, String> {
    load_store(data_dir)?
        .history
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| "запись применения профиля не найдена".into())
}

pub fn mark_profile_run_rolled_back(data_dir: &Path, id: &str) -> Result<ProfileRun, String> {
    let mut store = load_store(data_dir)?;
    let run = store
        .history
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or_else(|| "запись применения профиля не найдена".to_string())?;
    if run.rolled_back {
        return Err("этот запуск профиля уже откатан".into());
    }
    run.rolled_back = true;
    run.rolled_back_at = Some(now_iso());
    let out = run.clone();
    save_store(data_dir, &store)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_crud_copy_export_import_and_history() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("appdata");
        let p = Profile {
            id: String::new(),
            name: "1С разработка".into(),
            description: "Профиль для 1С".into(),
            target_scope: "project".into(),
            skills: vec!["1c-cf-init".into(), "1c-bsl-validate".into()],
            agents: vec![ProfileAgent { id: "reviewer".into(), content: "---\ndescription: x\nmode: subagent\n---\nbody".into() }],
            agents_md: Some("# Правила\n".into()),
            mcp: vec![ProfileMcp { name: "context7".into(), input: McpServerInput { name: "context7".into(), kind: "remote".into(), codemode: true, oauth: true, url: Some("https://mcp.context7.com/mcp".into()), ..Default::default() } }],
            created_at: String::new(),
            updated_at: String::new(),
        };
        let saved = save_profile(&data, p).unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(list_profiles(&data).unwrap().len(), 1);
        let copy = duplicate_profile(&data, &saved.id).unwrap();
        assert!(copy.name.contains("копия"));
        assert_eq!(list_profiles(&data).unwrap().len(), 2);
        let exported = export_profiles(&data).unwrap();
        let data2 = d.path().join("appdata2");
        assert_eq!(import_profiles(&data2, &exported).unwrap(), 2);
        assert_eq!(import_profiles(&data2, &exported).unwrap(), 2); // renamed duplicates are allowed
        let run = record_profile_run(
            &data,
            ProfileRunInput {
                profile_id: saved.id.clone(),
                profile_name: saved.name.clone(),
                file_backups: vec!["b1".into()],
                installed_skills: vec![SkillInstallRef { id: "1c-cf-init".into(), scope: "project".into(), project_path: Some("D:/p".into()) }],
                updated_skills: vec![UpdatedSkillRef { id: "x".into(), scope: "global".into(), project_path: None, backup_name: "x-123".into() }],
            },
        )
        .unwrap();
        assert_eq!(list_profile_runs(&data).unwrap().len(), 1);
        let rolled = mark_profile_run_rolled_back(&data, &run.id).unwrap();
        assert!(rolled.rolled_back);
        assert!(mark_profile_run_rolled_back(&data, &run.id).is_err());
        delete_profile(&data, &copy.id).unwrap();
        assert_eq!(list_profiles(&data).unwrap().len(), 1);
    }
}
