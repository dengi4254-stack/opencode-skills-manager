use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum TrustLevel {
    Verified,
    Scanned,
    Community,
}

impl TrustLevel {
    pub fn rank(self) -> u8 {
        match self {
            TrustLevel::Verified => 0,
            TrustLevel::Scanned => 1,
            TrustLevel::Community => 2,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TrustLevel::Verified => "verified",
            TrustLevel::Scanned => "scanned",
            TrustLevel::Community => "community",
        }
    }
}

impl Default for TrustLevel {
    fn default() -> Self {
        TrustLevel::Community
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Clean,
    Warn,
    Blocked,
}

impl ScanStatus {
    pub fn is_blocked(self) -> bool {
        matches!(self, ScanStatus::Blocked)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            ScanStatus::Clean => "clean",
            ScanStatus::Warn => "warn",
            ScanStatus::Blocked => "blocked",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Critical,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SourceRef {
    pub source_id: String,
    pub repo: String,
    pub commit: String,
    /// Skill directory relative to the repository root ("" for a root skill).
    pub path: String,
    pub license: String,
    pub trust: TrustLevel,
    /// Canonical GitHub URL of the source directory.
    #[serde(default)]
    pub url: String,
    /// GitHub stars of the source repository at catalog build time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stars: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ScanFinding {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ScanReport {
    pub status: ScanStatus,
    #[serde(default)]
    pub findings: Vec<ScanFinding>,
}

impl Default for ScanReport {
    fn default() -> Self {
        ScanReport {
            status: ScanStatus::Clean,
            findings: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Dependencies {
    #[serde(default)]
    pub runtimes: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub os: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SkillEntry {
    /// OpenCode skill ID (directory name).
    pub id: String,
    pub display_name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_ru: Option<String>,
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub trust: TrustLevel,
    /// Recommended variant for this ID.
    #[serde(default)]
    pub primary: bool,
    pub source: SourceRef,
    pub files: Vec<FileEntry>,
    /// Hash over the sorted file list (id excluded, path+sha256).
    pub manifest_hash: String,
    pub scan: ScanReport,
    #[serde(default)]
    pub deps: Dependencies,
    pub total_size: u64,
    pub context_chars: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

impl SkillEntry {
    pub fn license_or_unknown(&self) -> &str {
        match self.license.as_deref() {
            Some(l) if !l.trim().is_empty() => l,
            _ => &self.source.license,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CatalogSource {
    pub id: String,
    pub repo: String,
    pub commit: String,
    #[serde(default)]
    pub license: String,
    pub trust: TrustLevel,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub skill_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stars: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogStats {
    pub entries: usize,
    pub unique_ids: usize,
    pub verified: usize,
    pub scanned: usize,
    pub community: usize,
    pub blocked_excluded: usize,
    pub invalid_excluded: usize,
    pub duplicate_variants: usize,
    pub with_scripts: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Catalog {
    pub schema_version: u32,
    pub version: String,
    pub generated_at: String,
    #[serde(default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub stats: CatalogStats,
    #[serde(default)]
    pub sources: Vec<CatalogSource>,
    pub skills: Vec<SkillEntry>,
}

impl Catalog {
    pub fn variants_for<'a>(&'a self, id: &str) -> Vec<&'a SkillEntry> {
        self.skills.iter().filter(|s| s.id == id).collect()
    }

    pub fn primary_for<'a>(&'a self, id: &str) -> Option<&'a SkillEntry> {
        self.skills
            .iter()
            .filter(|s| s.id == id)
            .min_by_key(|s| (!s.primary, s.trust.rank()))
    }

    /// Basic structural validation used by the app before trusting a downloaded catalog.
    pub fn validate_basic(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "неподдерживаемая версия схемы каталога: {}",
                self.schema_version
            ));
        }
        let mut seen_ids: BTreeMap<&str, usize> = BTreeMap::new();
        for s in &self.skills {
            if !crate::util::is_valid_skill_id(&s.id) {
                return Err(format!("некорректный id навыка: {}", s.id));
            }
            if s.description.trim().is_empty() {
                return Err(format!("пустое описание навыка: {}", s.id));
            }
            if s.files.is_empty() {
                return Err(format!("нет файлов у навыка: {}", s.id));
            }
            for f in &s.files {
                crate::util::normalize_rel_string(&f.path)
                    .map_err(|e| format!("некорректный путь в {}: {e}", s.id))?;
            }
            *seen_ids.entry(s.id.as_str()).or_default() += 1;
        }
        for (id, count) in seen_ids {
            if count > 1
                && self
                    .skills
                    .iter()
                    .filter(|s| s.id == id)
                    .filter(|s| s.primary)
                    .count()
                    != 1
            {
                return Err(format!(
                    "для навыка {id} должен быть ровно один основной вариант"
                ));
            }
        }
        Ok(())
    }
}
