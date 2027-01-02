pub mod categories;
pub mod deps;
pub mod discover;
pub mod frontmatter;
pub mod installer;
pub mod model;
pub mod paths;
pub mod prompt;
pub mod scanner;
pub mod util;

pub use categories::{categories, classify_category, CategoryDef};
pub use discover::{discover_skills, DiscoveryOptions, DiscoveryOutcome};
pub use frontmatter::{parse_skill_md, ParsedSkillMd};
pub use installer::{
    check_installed_modifications, find_conflicts, install_skill, load_state, save_state,
    uninstall_skill, InstallError, InstallOptions, InstallResult, InstallState, InstalledSkill,
    ModificationReport, RemoveResult,
};
pub use model::{
    Catalog, CatalogSource, CatalogStats, Dependencies, FileEntry, ScanFinding, ScanReport,
    ScanStatus, Severity, SkillEntry, SourceRef, TrustLevel,
};
pub use scanner::{scan_skill_dir, ScanSummary};
pub use util::{
    atomic_write, atomic_write_string, copy_tree, is_valid_skill_id, move_path, safe_join,
    sanitize_id, sha256_hex,
};
