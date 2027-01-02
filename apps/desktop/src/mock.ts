import catalogJson from "./mock-catalog.json";
import type {
  ActivityEntry,
  AppInfo,
  BackupView,
  Catalog,
  CatalogPayload,
  InstallOutcome,
  InstallPlan,
  InstalledSkill,
  InstalledView,
  PromptBundle,
  RefreshOutcome,
  RemoveOutcome,
  RestoreBackupOutcome,
  ScanFinding,
  Settings,
  SkillEntry,
  TrustLevel,
} from "./types";

const catalog = catalogJson as unknown as Catalog;

let settings: Settings = {
  catalogBaseUrl: "https://raw.githubusercontent.com/dengi4254-stack/opencode-skills-manager/main/catalog-dist",
  repo: "dengi4254-stack/opencode-skills-manager",
  autoRefreshCatalog: true,
  showCommunity: true,
  lastCatalogCheck: undefined,
};

const appInfo: AppInfo = {
  version: "0.5.0",
  dataDir: "C:\\Users\\Дмитрий\\AppData\\Local\\OpenCodeSkillsManager",
  opencode: {
    detected: true,
    version: "opencode v2.6.7",
    cliPath: "C:\\Users\\Дмитрий\\AppData\\Local\\Programs\\ai.opencode.desktop\\opencode-cli.exe",
    configDir: "C:\\Users\\Дмитрий\\.config\\opencode",
    skillsDir: "C:\\Users\\Дмитрий\\.config\\opencode\\skills",
    configExists: true,
    skillsDirExists: false,
    source: "desktop",
  },
  paths: {
    dataDir: "C:\\Users\\Дмитрий\\AppData\\Local\\OpenCodeSkillsManager",
    globalConfigDir: "C:\\Users\\Дмитрий\\.config\\opencode",
    globalSkillsDir: "C:\\Users\\Дмитрий\\.config\\opencode\\skills",
    backupDir: "C:\\Users\\Дмитрий\\AppData\\Local\\OpenCodeSkillsManager\\backups",
    cacheDir: "C:\\Users\\Дмитрий\\AppData\\Local\\OpenCodeSkillsManager\\cache",
  },
};

function primary(id: string): SkillEntry | undefined {
  return catalog.skills.find((s) => s.id === id && s.primary) ?? catalog.skills.find((s) => s.id === id);
}

function makeInstalled(entry: SkillEntry, scope = "global", hashOverride?: string): InstalledSkill {
  return {
    id: entry.id,
    display_name: entry.display_name,
    description: entry.description,
    summary_ru: entry.summary_ru,
    category: entry.category,
    trust: entry.trust,
    scope,
    target_dir:
      scope === "project"
        ? "D:\\Projects\\demo-app\\.opencode\\skills\\" + entry.id
        : "C:\\Users\\Дмитрий\\.config\\opencode\\skills\\" + entry.id,
    source: entry.source,
    manifest_hash: hashOverride ?? entry.manifest_hash,
    files: entry.files,
    installed_at: "2027-01-01T09:15:00Z",
    license: entry.license,
  };
}

const installed: Record<string, InstalledSkill> = {};
for (const id of ["test-driven-development", "brainstorming"]) {
  const e = primary(id);
  if (e) installed[id] = makeInstalled(e);
}
const sec = primary("security-audit");
if (sec) installed["security-audit"] = makeInstalled(sec, "global", "old-hash-for-update-demo");

let activity: ActivityEntry[] = [
  { time: "2027-01-01T09:15:00Z", kind: "install", message: "Установлен навык test-driven-development (глобально)", skillId: "test-driven-development" },
  { time: "2027-01-01T09:14:00Z", kind: "install", message: "Установлен навык brainstorming (глобально)", skillId: "brainstorming" },
  { time: "2027-01-01T09:10:00Z", kind: "catalog", message: "Каталог обновлён до версии 2027.01.01.1: 1678 навыков" },
];

function makeBackup(
  id: string,
  name: string,
  reason: string,
  createdAt: string,
  scope = "global",
  projectPath?: string,
  source?: string,
): BackupView {
  const entry = primary(id);
  const files = (entry?.files ?? [{ path: "SKILL.md", size: 512 }]).slice(0, 24).map((f) => ({
    path: f.path,
    size: f.size,
  }));
  const preview = entry
    ? `---\nname: ${id}\ndescription: ${entry.description}\n---\n\n${entry.summary_ru ?? entry.description}`
    : `---\nname: ${id}\n---\n\nРезервная копия навыка ${id}`;
  return {
    name,
    id,
    createdAt,
    reason,
    scope,
    projectPath,
    source: source ?? entry?.source.repo,
    sizeBytes: files.reduce((sum, f) => sum + f.size, 0),
    fileCount: files.length,
    files,
    preview,
  };
}

let backups: BackupView[] = [
  makeBackup("security-audit", "security-audit-1767255000000000000", "install", "2026-12-31T18:30:00Z"),
  makeBackup("brainstorming", "brainstorming-1767181800000000000", "uninstall", "2026-12-30T22:10:00Z"),
  makeBackup(
    "frontend-ui-engineering",
    "frontend-ui-engineering-1767095400000000000",
    "install",
    "2026-12-29T22:30:00Z",
    "project",
    "D:\\Projects\\demo-app",
    "dengi4254-stack/opencode-skills-manager",
  ),
];

const clone = <T,>(v: T): T => (v === undefined ? v : (JSON.parse(JSON.stringify(v)) as T));
const now = () => new Date().toISOString();

function warningFindings(entry: SkillEntry): ScanFinding[] {
  return entry.scan.findings.filter((f) => f.severity === "warning");
}

function findEntry(id: string, sourceId: string, commit: string): SkillEntry {
  const e = catalog.skills.find(
    (s) => s.id === id && s.source.source_id === sourceId && s.source.commit === commit,
  );
  if (!e) throw new Error("Навык не найден в актуальном каталоге");
  return e;
}

function rawUrl(entry: SkillEntry, path: string): string {
  const base = `https://raw.githubusercontent.com/${entry.source.repo}/${entry.source.commit}/${entry.source.path ? entry.source.path + "/" : ""}${path}`;
  return base.replace(/ /g, "%20");
}

export async function mockInvoke<T>(cmd: string, rawArgs?: Record<string, unknown>): Promise<T> {
  const args = rawArgs ?? {};
  const out = (value: unknown) => clone(value) as T;
  switch (cmd) {
    case "get_app_info":
      return out(appInfo);
    case "get_catalog": {
      const payload: CatalogPayload = { catalog, customSources: [] };
      return out(payload);
    }
    case "get_installed": {
      const list: InstalledView[] = Object.values(installed).map((inst) => {
        const p = primary(inst.id);
        return {
          installed: inst,
          exists: true,
          modified: false,
          modification: { modified: false, missing: [], changed: [], extra: [] },
          updateAvailable: !!p && p.manifest_hash !== inst.manifest_hash,
          primaryHash: p?.manifest_hash,
        };
      });
      list.sort((a, b) => a.installed.id.localeCompare(b.installed.id));
      return out(list);
    }
    case "get_settings":
      return out(settings);
    case "save_settings": {
      const next = args.settings as Settings;
      settings = { ...settings, ...next };
      return out(settings);
    }
    case "get_activity":
      return out([...activity].reverse());
    case "plan_install": {
      const entry = findEntry(String(args.id), String(args.source_id), String(args.commit));
      const existing = installed[entry.id];
      const scope = String(args.scope || "global");
      const targetDir = scope === "project" ? "D:\\Projects\\demo-app\\.opencode\\skills\\" + entry.id : appInfo.paths.globalSkillsDir + "\\" + entry.id;
      const warnings = warningFindings(entry);
      const plan: InstallPlan = {
        id: entry.id,
        displayName: entry.display_name,
        sourceId: entry.source.source_id,
        commit: entry.source.commit,
        scope,
        targetDir,
        targetExists: !!existing,
        owned: !!existing,
        modified: false,
        modification: { modified: false, missing: [], changed: [], extra: [] },
        conflicts: [],
        warnings,
        requiresConfirmation: !!existing || warnings.length > 0 || entry.trust === "community",
        trust: entry.trust,
      };
      return out(plan);
    }
    case "install_skill": {
      const entry = findEntry(String(args.id), String(args.source_id), String(args.commit));
      const scope = String(args.scope || "global");
      const existing = installed[entry.id];
      let backupDir: string | undefined;
      if (existing) {
        const name = `${entry.id}-${Date.now()}000000`;
        backups.unshift(
          makeBackup(
            entry.id,
            name,
            "install",
            now(),
            existing.scope,
            existing.project_path,
            existing.source.repo,
          ),
        );
        backupDir = `${appInfo.paths.backupDir}\\${name}`;
      }
      installed[entry.id] = makeInstalled(entry, scope);
      activity.push({
        time: now(),
        kind: "install",
        message: `Установлен навык ${entry.id} (${scope === "project" ? "проект" : "глобально"})`,
        skillId: entry.id,
      });
      const outcome: InstallOutcome = {
        installed: installed[entry.id],
        backupDir,
        targetDir: installed[entry.id].target_dir,
        warningsAccepted: true,
      };
      return out(outcome);
    }
    case "uninstall_skill_cmd": {
      const id = String(args.id);
      const existing = installed[id];
      let backupDir: string | undefined;
      if (existing) {
        const name = `${id}-${Date.now()}000000`;
        backups.unshift(
          makeBackup(id, name, "uninstall", now(), existing.scope, existing.project_path, existing.source.repo),
        );
        backupDir = `${appInfo.paths.backupDir}\\${name}`;
      }
      delete installed[id];
      activity.push({ time: now(), kind: "uninstall", message: `Удалён навык ${id} (резервная копия сохранена)`, skillId: id });
      const res: RemoveOutcome = {
        removed: !!existing,
        backupDir,
      };
      return out(res);
    }
    case "list_backups":
      return out([...backups].sort((a, b) => b.createdAt.localeCompare(a.createdAt)));
    case "restore_backup": {
      const name = String(args.name);
      const backup = backups.find((b) => b.name === name);
      if (!backup) throw new Error("Резервная копия не найдена");
      const scope = String(args.scope || backup.scope || "global");
      const projectPath = args.project_path ? String(args.project_path) : backup.projectPath;
      const entry = primary(backup.id);
      if (!entry) throw new Error("Навык не найден в каталоге (демо)");
      const existing = installed[backup.id];
      let replacedBackup: string | undefined;
      if (existing) {
        const replacedName = `${backup.id}-${Date.now()}000000`;
        backups.unshift(
          makeBackup(
            backup.id,
            replacedName,
            "restore-replace",
            now(),
            existing.scope,
            existing.project_path,
            existing.source.repo,
          ),
        );
        replacedBackup = replacedName;
      }
      const restored = makeInstalled(entry, scope);
      if (scope === "project" && projectPath) {
        restored.project_path = projectPath;
        restored.target_dir = `${projectPath}/.opencode/skills/${backup.id}`;
      } else {
        restored.scope = "global";
        restored.project_path = undefined;
        restored.target_dir = `${appInfo.paths.globalSkillsDir}\\${backup.id}`;
      }
      installed[backup.id] = restored;
      activity.push({
        time: now(),
        kind: "restore",
        message: `Навык ${backup.id} восстановлен из резервной копии (${scope === "project" ? "проект" : "глобально"})`,
        skillId: backup.id,
      });
      const res: RestoreBackupOutcome = {
        id: backup.id,
        targetDir: restored.target_dir,
        replacedBackup,
      };
      return out(res);
    }
    case "delete_backup": {
      const name = String(args.name);
      const before = backups.length;
      backups = backups.filter((b) => b.name !== name);
      if (backups.length === before) throw new Error("Резервная копия не найдена");
      activity.push({ time: now(), kind: "backup", message: `Удалена резервная копия ${name}` });
      return out(undefined);
    }
    case "refresh_catalog": {
      settings.lastCatalogCheck = now();
      const res: RefreshOutcome = {
        version: catalog.version,
        entries: catalog.stats.entries,
        uniqueIds: catalog.stats.unique_ids,
        verified: catalog.stats.verified,
        scanned: catalog.stats.scanned,
        community: catalog.stats.community,
        signatureVerified: true,
      };
      activity.push({ time: now(), kind: "catalog", message: `Каталог проверен: версия ${catalog.version}` });
      return out(res);
    }
    case "add_custom_source":
      throw new Error("Добавление источников недоступно в браузерном предпросмотре. Запустите приложение.");
    case "remove_custom_source":
      return out(undefined);
    case "refresh_custom_sources":
      return out([]);
    case "build_prompt": {
      const ids = (args.ids as string[]) ?? [];
      const entries = ids.map((id) => primary(id)).filter(Boolean) as SkillEntry[];
      const scope = String(args.scope || "global");
      const projectPath = args.project_path ? String(args.project_path) : null;
      const target = scope === "project" ? `${projectPath ?? "<PROJECT>"}/.opencode/skills` : "~/.config/opencode/skills";
      const manifest = {
        schemaVersion: 1,
        createdAt: now(),
        scope,
        target,
        skills: entries.map((e) => ({
          id: e.id,
          displayName: e.display_name,
          category: e.category,
          trust: e.trust,
          files: e.files.map((f) => ({ path: f.path, size: f.size, sha256: f.sha256, url: rawUrl(e, f.path) })),
        })),
      };
      const manifestJson = JSON.stringify(manifest, null, 2);
      const prompt = `Ты — OpenCode. Установи перечисленные ниже навыки строго по манифесту.\n\nПРАВИЛА:\n1. Сначала покажи план и дождись подтверждения.\n2. Скачивай только файлы по URL из манифеста.\n3. Проверь размер и SHA-256 каждого файла.\n4. Ничего не запускай и не меняй opencode.json.\n5. При конфликте ID остановись.\n\nЦЕЛЬ: ${target}\n\nМАНИФЕСТ:\n\`\`\`json\n${manifestJson}\n\`\`\``;
      const bundle: PromptBundle = {
        prompt,
        manifest_json: manifestJson,
        powershell: `#requires -Version 5.1\n# Установка навыков OpenCode Skills Manager (демо-предпросмотр)\n$manifestJson = @'\n${manifestJson}\n'@`,
        target,
        skill_count: entries.length,
      };
      return out(bundle);
    }
    case "write_text_file":
      throw new Error("Сохранение файлов доступно только в настольном приложении");
    case "check_app_update":
      return out({ available: false, current: appInfo.version });
    case "open_folder":
      return out(undefined);
    default:
      throw new Error(`Неизвестная команда: ${cmd}`);
  }
}

export const mockTrust: TrustLevel[] = ["verified", "scanned", "community"];
