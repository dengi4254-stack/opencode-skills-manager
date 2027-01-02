import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  ActivityEntry,
  AppInfo,
  AppUpdateInfo,
  BackupView,
  CatalogPayload,
  CustomSourceOutcome,
  FileBackupInfo,
  InstallOutcome,
  InstallPlan,
  InstalledView,
  InventoryReport,
  LibraryImportOutcome,
  LibraryItem,
  McpCatalog,
  McpServerInput,
  Profile,
  ProfileRun,
  ProfileRunInput,
  PromptBundle,
  RefreshOutcome,
  RemoveOutcome,
  RestoreBackupOutcome,
  RestoreFileOutcome,
  SavedFileOutcome,
  Settings,
  ToolStatus,
} from "./types";

export const isTauriApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriApp) {
    return invoke<T>(cmd, args);
  }
  const mock = await import("./mock");
  return mock.mockInvoke<T>(cmd, args);
}

export const api = {
  getAppInfo: () => call<AppInfo>("get_app_info"),
  getCatalog: () => call<CatalogPayload>("get_catalog"),
  getInstalled: () => call<InstalledView[]>("get_installed"),
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<Settings>("save_settings", { settings }),
  getActivity: () => call<ActivityEntry[]>("get_activity"),
  planInstall: (args: { id: string; source_id: string; commit: string; scope: string; project_path?: string | null }) =>
    call<InstallPlan>("plan_install", args),
  installSkill: (args: {
    id: string;
    source_id: string;
    commit: string;
    scope: string;
    project_path?: string | null;
    accept_warnings: boolean;
    allow_external: boolean;
    allow_modified: boolean;
  }) => call<InstallOutcome>("install_skill", args),
  uninstallSkill: (args: { id: string; scope: string; project_path?: string | null; force: boolean }) =>
    call<RemoveOutcome>("uninstall_skill_cmd", args),
  refreshCatalog: () => call<RefreshOutcome>("refresh_catalog"),
  addCustomSource: (repo: string, gitRef?: string) =>
    call<CustomSourceOutcome>("add_custom_source", { repo, git_ref: gitRef || null }),
  removeCustomSource: (repo: string) => call<void>("remove_custom_source", { repo }),
  refreshCustomSources: () => call<CustomSourceOutcome[]>("refresh_custom_sources"),
  buildPrompt: (ids: string[], scope: string, projectPath?: string | null) =>
    call<PromptBundle>("build_prompt", { ids, scope, project_path: projectPath || null }),
  writeTextFile: (path: string, content: string) => call<void>("write_text_file", { path, content }),
  checkAppUpdate: () => call<AppUpdateInfo>("check_app_update"),
  listBackups: () => call<BackupView[]>("list_backups"),
  restoreBackup: (name: string, scope: string, projectPath?: string | null) =>
    call<RestoreBackupOutcome>("restore_backup", { name, scope, project_path: projectPath || null }),
  deleteBackup: (name: string) => call<void>("delete_backup", { name }),
  getOpencodeInventory: (projectPath?: string | null) =>
    call<InventoryReport>("get_opencode_inventory", { project_path: projectPath || null }),
  checkEnvironment: () => call<ToolStatus[]>("check_environment"),
  readManagedFile: (path: string, projectPath: string | null, kind: string) =>
    call<string>("read_managed_file", { path, project_path: projectPath, kind }),
  saveAgentFile: (args: {
    project_path: string | null;
    scope: string;
    existing_path: string | null;
    id: string | null;
    content: string;
  }) => call<SavedFileOutcome>("save_agent_file", args),
  saveRuleFile: (args: { project_path: string | null; scope: string; content: string }) =>
    call<SavedFileOutcome>("save_rule_file", args),
  deleteManagedFile: (path: string, projectPath: string | null, kind: string) =>
    call<FileBackupInfo>("delete_managed_file", { path, project_path: projectPath, kind }),
  listFileBackups: () => call<FileBackupInfo[]>("list_file_backups"),
  restoreFileBackup: (id: string) => call<RestoreFileOutcome>("restore_file_backup", { id }),
  deleteFileBackup: (id: string) => call<void>("delete_file_backup", { id }),
  getMcpCatalog: () => call<McpCatalog>("get_mcp_catalog"),
  refreshMcpCatalog: () => call<McpCatalog>("refresh_mcp_catalog"),
  readMcpServer: (projectPath: string | null, scope: string, name: string) =>
    call<McpServerInput>("read_mcp_server", { project_path: projectPath, scope, name }),
  saveMcpServer: (args: {
    project_path: string | null;
    scope: string;
    original_name: string | null;
    input: McpServerInput;
  }) => call<SavedFileOutcome>("save_mcp_server", args),
  deleteMcpServer: (projectPath: string | null, scope: string, name: string) =>
    call<SavedFileOutcome>("delete_mcp_server", { project_path: projectPath, scope, name }),
  setMcpDisabled: (projectPath: string | null, scope: string, name: string, disabled: boolean) =>
    call<SavedFileOutcome>("set_mcp_disabled", { project_path: projectPath, scope, name, disabled }),
  runMcpDiagnostics: (projectPath: string | null) =>
    call<string>("run_mcp_diagnostics", { project_path: projectPath }),
  listProfiles: () => call<Profile[]>("list_profiles"),
  saveProfile: (profile: Profile) => call<Profile>("save_profile", { profile }),
  deleteProfile: (id: string) => call<void>("delete_profile", { id }),
  duplicateProfile: (id: string) => call<Profile>("duplicate_profile", { id }),
  exportProfiles: () => call<string>("export_profiles"),
  importProfiles: (json: string) => call<number>("import_profiles", { json }),
  listProfileRuns: () => call<ProfileRun[]>("list_profile_runs"),
  recordProfileRun: (run: ProfileRunInput) => call<ProfileRun>("record_profile_run", { run }),
  rollbackProfileRun: (id: string) => call<ProfileRun>("rollback_profile_run", { id }),
  installOpencodeBridge: (scope: string, projectPath?: string | null) =>
    call<InstallOutcome>("install_opencode_bridge", { scope, project_path: projectPath || null }),
  listLibrary: () => call<LibraryItem[]>("list_library"),
  importLibraryFolder: (path: string) => call<LibraryItem>("import_library_folder", { path }),
  importInstalledToLibrary: (id: string, scope: string, projectPath?: string | null) =>
    call<LibraryItem>("import_installed_to_library", { id, scope, project_path: projectPath || null }),
  updateLibraryMeta: (id: string, tags: string[], notes: string) =>
    call<LibraryItem>("update_library_meta", { id, tags, notes }),
  deleteLibraryItem: (id: string) => call<void>("delete_library_item", { id }),
  installLibrarySkill: (id: string, scope: string, projectPath?: string | null) =>
    call<InstallOutcome>("install_library_skill", { id, scope, project_path: projectPath || null }),
  exportLibrary: () => call<string>("export_library"),
  importLibraryBundle: (json: string) => call<LibraryImportOutcome>("import_library_bundle", { json }),
  readTextFile: (path: string) => call<string>("read_text_file", { path }),
  openFolder: (path: string) => call<void>("open_folder", { path }),
};

export async function pickDirectory(title: string): Promise<string | null> {
  if (!isTauriApp) return "D:\\Projects\\demo-app";
  const res = await open({ directory: true, multiple: false, title });
  return typeof res === "string" ? res : null;
}

export async function pickTextFile(title: string, extensions: string[]): Promise<string | null> {
  if (!isTauriApp) return null;
  const res = await open({ title, multiple: false, filters: [{ name: "Файл", extensions }] });
  return typeof res === "string" ? res : null;
}

export async function saveTextFile(defaultName: string, content: string): Promise<boolean> {
  if (!isTauriApp) return false;
  const path = await save({
    title: "Сохранить файл",
    defaultPath: defaultName,
    filters: [{ name: "Файл", extensions: [defaultName.split(".").pop() || "txt"] }],
  });
  if (!path) return false;
  await api.writeTextFile(path, content);
  return true;
}

export async function openExternal(url: string): Promise<void> {
  if (!isTauriApp) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  await openUrl(url);
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
