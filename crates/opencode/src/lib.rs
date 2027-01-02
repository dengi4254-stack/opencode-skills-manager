pub mod envcheck;
pub mod inventory;
pub mod jsonc;
pub mod manage;
pub mod mcp;

pub use envcheck::{check_environment, ToolStatus};
pub use inventory::{
    build_inventory, AgentInfo, ConfigFileInfo, InventoryReport, InventoryStats, Issue, McpInfo,
    RuleInfo, SkillInfo,
};
pub use jsonc::{load_jsonc, parse_jsonc, strip_jsonc};
pub use manage::{
    delete_file_backup, delete_managed_file, editable_agent_paths, list_file_backups,
    read_managed_file, restore_file_backup, save_agent_file, save_rule_file,
    validate_agent_source, FileBackupInfo, RestoreFileOutcome, SavedFileOutcome,
};
pub use mcp::{
    delete_mcp_server, mcp_catalog, read_mcp_server, run_mcp_diagnostics, save_mcp_server,
    set_mcp_disabled, KeyValue, McpCatalog, McpCatalogEntry, McpCatalogEnv, McpServerInput,
};
