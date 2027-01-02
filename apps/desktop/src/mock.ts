import catalogJson from "./mock-catalog.json";
import type {
  ActivityEntry,
  AppInfo,
  BackupView,
  Catalog,
  CatalogPayload,
  FileBackupInfo,
  InstallOutcome,
  InstallPlan,
  InstalledSkill,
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
  ScanFinding,
  Settings,
  SkillEntry,
  ToolStatus,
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
  version: "0.11.0",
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

const mockManagedFiles: Record<string, string> = {
  "C:\\Users\\Дмитрий\\.config\\opencode\\agents\\reviewer.md":
    "---\ndescription: Проверяет изменения без редактирования файлов.\nmode: subagent\nmodel: opencode/gpt-5#high\npermissions:\n  - action: edit\n    resource: \"*\"\n    effect: deny\n---\n\nПроверяй изменения и сообщай о находках.",
};
const mockFileBackups: FileBackupInfo[] = [];
const mockFileBackupPrevious: Record<string, string | undefined> = {};
let mockFileBackupSeq = 0;
let mockProfiles: Profile[] = [
  {
    id: "profile-demo-1c",
    name: "1С:Предприятие",
    description: "Базовый набор навыков и правил для разработки 1С.",
    targetScope: "global",
    skills: ["1c-cf-init", "1c-config-router", "1c-bsl-validate"],
    agents: [],
    mcp: [],
    createdAt: "2027-01-02T10:00:00Z",
    updatedAt: "2027-01-02T10:00:00Z",
  },
];
let mockProfileRuns: ProfileRun[] = [];
let mockProfileSeq = 1;
let mockLibrary: LibraryItem[] = [];
let mockProfileRunSeq = 1;

const mockMcpCatalog: McpCatalog = {
  schemaVersion: 1,
  generatedAt: "2027-01-02T00:00:00Z",
  servers: [
    {
      id: "context7",
      name: "Context7",
      description: "Актуальная документация библиотек и фреймворков по запросу.",
      repo: "upstash/context7",
      repoUrl: "https://github.com/upstash/context7",
      stars: 67280,
      license: "MIT",
      kind: "remote",
      command: [],
      url: "https://mcp.context7.com/mcp",
      oauth: true,
      env: [],
      docsUrl: "https://github.com/upstash/context7",
      notes: "Удалённый MCP по Streamable HTTP.",
      category: "docs",
    },
    {
      id: "playwright",
      name: "Playwright MCP",
      description: "Управление браузером для проверки веб-интерфейсов.",
      repo: "microsoft/playwright-mcp",
      repoUrl: "https://github.com/microsoft/playwright-mcp",
      stars: 41772,
      license: "Apache-2.0",
      kind: "local",
      command: ["npx", "-y", "@playwright/mcp@latest"],
      oauth: false,
      env: [],
      docsUrl: "https://github.com/microsoft/playwright-mcp",
      notes: "Требуется Node.js/npx.",
      category: "browser",
    },
  ],
};

const mockMcpServers: Record<string, McpServerInput> = {
  browse: {
    name: "browse",
    kind: "local",
    disabled: false,
    codemode: true,
    pool: true,
    protocol: undefined,
    command: ["C:\\Users\\Дмитрий\\.local\\bin\\browse.exe", "mcp"],
    cwd: "C:\\Users\\Дмитрий",
    url: undefined,
    oauth: false,
    env: [{ name: "OPENCODE_BROWSER_RUNTIME", value: "auto-update" }],
    headers: [],
  },
};
const mockMcpScope: Record<string, { scope: string; configPath: string }> = {
  browse: { scope: "global", configPath: "C:\\Users\\Дмитрий\\.config\\opencode\\opencode.json" },
};

function mockFileBackup(kind: string, action: string, target: string, scope: string, project?: string | null): FileBackupInfo {
  const previous = mockManagedFiles[target];
  const id = `mock-${Date.now()}-${++mockFileBackupSeq}`;
  mockFileBackupPrevious[id] = previous;
  const info: FileBackupInfo = {
    id,
    kind,
    action,
    targetPath: target,
    scope,
    projectPath: project ?? undefined,
    createdAt: now(),
    existed: previous !== undefined,
    sizeBefore: previous?.length,
    hasPrevious: previous !== undefined,
  };
  mockFileBackups.unshift(info);
  return info;
}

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

function mockInventory(projectPath?: string | null): InventoryReport {
  const globalConfig = "C:\\Users\\Дмитрий\\.config\\opencode\\opencode.json";
  const proj = projectPath || null;
  const skills: InventoryReport["skills"] = [
    {
      id: "frontend-ui-engineering",
      displayName: "frontend-ui-engineering",
      description: "Создаёт качественные доступные интерфейсы.",
      scope: "global",
      origin: "opencode",
      path: "C:\\Users\\Дмитрий\\.config\\opencode\\skills\\frontend-ui-engineering\\SKILL.md",
      kind: "directory",
      valid: true,
      autoInvoke: true,
      precedence: 30,
      winner: true,
    },
    {
      id: "rust-engineer",
      displayName: "rust-engineer",
      description: "Экспертиза по Rust.",
      scope: "global",
      origin: "opencode",
      path: "C:\\Users\\Дмитрий\\.config\\opencode\\skills\\rust-engineer\\SKILL.md",
      kind: "directory",
      valid: true,
      autoInvoke: true,
      precedence: 30,
      winner: true,
    },
  ];
  const agents: InventoryReport["agents"] = [
    {
      id: "build",
      name: "build",
      description: "Встроенный основной агент OpenCode.",
      mode: "primary",
      scope: "global",
      path: "встроенный",
      origin: "builtin",
      legacy: false,
      disabled: false,
      hidden: false,
      permissionsCount: 0,
      hasSystem: false,
      valid: true,
      builtin: true,
    },
    {
      id: "reviewer",
      name: "reviewer",
      description: "Проверяет изменения без редактирования файлов.",
      mode: "subagent",
      scope: "global",
      path: "C:\\Users\\Дмитрий\\.config\\opencode\\agents\\reviewer.md",
      origin: "file",
      legacy: false,
      model: "opencode/gpt-5#high",
      disabled: false,
      hidden: false,
      permissionsCount: 1,
      hasSystem: true,
      valid: true,
      builtin: false,
    },
  ];
  const mcp: InventoryReport["mcp"] = [
    {
      name: "browse",
      kind: "local",
      scope: "global",
      configPath: globalConfig,
      disabled: false,
      codemode: true,
      command: ["C:\\Users\\Дмитрий\\.local\\bin\\browse.exe", "mcp"],
      cwd: "C:\\Users\\Дмитрий",
      envNames: ["OPENCODE_BROWSER_RUNTIME"],
      headerNames: [],
      oauth: "oauth",
      pool: true,
      legacy: false,
      warnings: [],
    },
    {
      name: "docs",
      kind: "remote",
      scope: "global",
      configPath: globalConfig,
      disabled: false,
      codemode: true,
      envNames: [],
      url: "https://mcp.example.com/mcp",
      headerNames: ["Authorization"],
      oauth: "disabled",
      legacy: false,
      warnings: ["значение заголовка «Authorization» похоже на секрет и хранится в JSON без {env:...}/{file:...}"],
    },
  ];
  const issues: InventoryReport["issues"] = [
    {
      severity: "warning",
      code: "MCP_SECRET_IN_CONFIG",
      message: "MCP: значение заголовка «Authorization» похоже на секрет и хранится в JSON без {env:...}/{file:...}. Значение не показывается.",
      files: [globalConfig],
      suggestion: "Замените значение ссылкой {env:ИМЯ} или {file:путь}.",
    },
    {
      severity: "info",
      code: "RULE_DUPLICATE_LINE",
      message: "Повторяющаяся инструкция (строки 3). Текст не приводится; проверьте файлы правил.",
      files: ["C:\\Users\\Дмитрий\\.config\\opencode\\AGENTS.md", "C:\\Users\\Дмитрий\\.config\\opencode\\INSTRUCTIONS.md"],
    },
  ];
  const rules: InventoryReport["rules"] = [
    {
      path: "C:\\Users\\Дмитрий\\.config\\opencode\\AGENTS.md",
      scope: "global",
      kind: "agents_md",
      source: "auto",
      exists: true,
      sizeBytes: 420,
    },
  ];
  if (proj) {
    skills.push({
      id: "frontend-ui-engineering",
      displayName: "frontend-ui-engineering",
      description: "Создаёт качественные доступные интерфейсы.",
      scope: "project",
      origin: "opencode",
      path: `${proj}\\.opencode\\skills\\frontend-ui-engineering\\SKILL.md`,
      kind: "directory",
      valid: true,
      autoInvoke: true,
      precedence: 60,
      winner: true,
    });
    skills[0].winner = false;
    issues.push({
      severity: "warning",
      code: "SKILL_DUPLICATE",
      message: "Навык «frontend-ui-engineering» найден в 2 местах. OpenCode загрузит вариант с наибольшим приоритетом.",
      files: [skills[0].path, skills[2].path],
    });
    rules.push({ path: `${proj}\\AGENTS.md`, scope: "project", kind: "agents_md", source: "auto", exists: true, sizeBytes: 180 });
  }
  const critical = issues.filter((i) => i.severity === "critical").length;
  const warnings = issues.filter((i) => i.severity === "warning").length;
  const info = issues.filter((i) => i.severity === "info").length;
  return {
    projectPath: proj ?? undefined,
    globalConfigDir: "C:\\Users\\Дмитрий\\.config\\opencode",
    configFiles: [{ path: globalConfig, scope: "global", valid: true }],
    skills,
    agents,
    mcp,
    rules,
    issues,
    stats: { skills: skills.length, agents: agents.length, mcp: mcp.length, rules: rules.length, critical, warnings, info },
  };
}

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
    case "get_opencode_inventory":
      return out(mockInventory(args.project_path ? String(args.project_path) : null));
    case "read_managed_file": {
      const p = String(args.path);
      if (!(p in mockManagedFiles)) throw new Error("Файл не найден");
      return out(mockManagedFiles[p]);
    }
    case "save_agent_file": {
      const scope = String(args.scope || "global");
      const project = args.project_path ? String(args.project_path) : null;
      const id = args.id ? String(args.id) : null;
      let target = args.existing_path ? String(args.existing_path) : "";
      if (!target) {
        if (!id) throw new Error("Укажите ID агента");
        target =
          scope === "project" && project
            ? `${project}\\.opencode\\agents\\${id}.md`
            : `C:\\Users\\Дмитрий\\.config\\opencode\\agents\\${id}.md`;
      }
      if (!args.existing_path && target in mockManagedFiles) throw new Error("Агент с таким ID уже существует");
      const created = !(target in mockManagedFiles);
      const backup = mockFileBackup("agent", created ? "create" : "update", target, scope, project);
      mockManagedFiles[target] = String(args.content);
      const res: SavedFileOutcome = { path: target, backupId: backup.id, created };
      return out(res);
    }
    case "save_rule_file": {
      const scope = String(args.scope || "global");
      const project = args.project_path ? String(args.project_path) : null;
      const target = scope === "project" && project ? `${project}\\AGENTS.md` : "C:\\Users\\Дмитрий\\.config\\opencode\\AGENTS.md";
      const created = !(target in mockManagedFiles);
      const backup = mockFileBackup("rule", created ? "create" : "update", target, scope, project);
      mockManagedFiles[target] = String(args.content);
      const res: SavedFileOutcome = { path: target, backupId: backup.id, created };
      return out(res);
    }
    case "delete_managed_file": {
      const target = String(args.path);
      if (!(target in mockManagedFiles)) throw new Error("Файл не найден");
      const backup = mockFileBackup(String(args.kind || "agent"), "delete", target, String(args.scope || "global"), args.project_path ? String(args.project_path) : null);
      delete mockManagedFiles[target];
      return out(backup);
    }
    case "list_file_backups":
      return out([...mockFileBackups]);
    case "restore_file_backup": {
      const id = String(args.id);
      const b = mockFileBackups.find((x) => x.id === id);
      if (!b) throw new Error("Резервная копия не найдена");
      const current = mockManagedFiles[b.targetPath];
      const newBackup = mockFileBackup(b.kind, "restore-replace", b.targetPath, b.scope, b.projectPath);
      const prev = mockFileBackupPrevious[id];
      let removed = false;
      if (prev !== undefined) mockManagedFiles[b.targetPath] = prev;
      else {
        delete mockManagedFiles[b.targetPath];
        removed = true;
      }
      void current;
      const res: RestoreFileOutcome = { targetPath: b.targetPath, backupId: newBackup.id, removed };
      return out(res);
    }
    case "delete_file_backup": {
      const id = String(args.id);
      const idx = mockFileBackups.findIndex((x) => x.id === id);
      if (idx >= 0) mockFileBackups.splice(idx, 1);
      return out(undefined);
    }
    case "get_mcp_catalog":
      return out(mockMcpCatalog);
    case "refresh_mcp_catalog":
      mockMcpCatalog.generatedAt = now();
      return out(mockMcpCatalog);
    case "read_mcp_server": {
      const name = String(args.name);
      if (!mockMcpServers[name]) throw new Error("MCP-сервер не найден");
      return out(mockMcpServers[name]);
    }
    case "save_mcp_server": {
      const input = clone(args.input as McpServerInput);
      const scope = String(args.scope || "global");
      const original = args.original_name ? String(args.original_name) : null;
      if (!input.name.trim()) throw new Error("Укажите имя MCP-сервера");
      if (input.kind === "local" ? !input.command.length : !input.url) {
        throw new Error(input.kind === "local" ? "Укажите команду" : "Укажите URL");
      }
      const configPath = "C:\\Users\\Дмитрий\\.config\\opencode\\opencode.json";
      const created = !(input.name in mockMcpServers);
      const backup = mockFileBackup("config", created ? "create" : "update", configPath, scope, null);
      if (original && original !== input.name) delete mockMcpServers[original];
      mockMcpServers[input.name] = input;
      mockMcpScope[input.name] = { scope, configPath };
      const res: SavedFileOutcome = { path: configPath, backupId: backup.id, created };
      return out(res);
    }
    case "delete_mcp_server": {
      const name = String(args.name);
      const meta = mockMcpScope[name];
      if (!meta || !mockMcpServers[name]) throw new Error("MCP-сервер не найден");
      const backup = mockFileBackup("config", "update", meta.configPath, meta.scope, null);
      delete mockMcpServers[name];
      const res: SavedFileOutcome = { path: meta.configPath, backupId: backup.id, created: false };
      return out(res);
    }
    case "set_mcp_disabled": {
      const name = String(args.name);
      const server = mockMcpServers[name];
      const meta = mockMcpScope[name];
      if (!server || !meta) throw new Error("MCP-сервер не найден");
      server.disabled = !!args.disabled;
      const backup = mockFileBackup("config", "update", meta.configPath, meta.scope, null);
      const res: SavedFileOutcome = { path: meta.configPath, backupId: backup.id, created: false };
      return out(res);
    }
    case "run_mcp_diagnostics":
      return out("browse  connected\ncontext7  disabled");
    case "list_profiles":
      return out(mockProfiles);
    case "save_profile": {
      const p = clone(args.profile as Profile);
      if (!p.id) {
        p.id = `profile-${++mockProfileSeq}`;
        p.createdAt = now();
        mockProfiles.push(p);
      } else {
        const idx = mockProfiles.findIndex((x) => x.id === p.id);
        if (idx >= 0) mockProfiles[idx] = p;
        else throw new Error("Профиль не найден");
      }
      p.updatedAt = now();
      return out(p);
    }
    case "delete_profile": {
      const id = String(args.id);
      mockProfiles = mockProfiles.filter((p) => p.id !== id);
      return out(undefined);
    }
    case "duplicate_profile": {
      const id = String(args.id);
      const src = mockProfiles.find((p) => p.id === id);
      if (!src) throw new Error("Профиль не найден");
      const copy: Profile = { ...clone(src), id: `profile-${++mockProfileSeq}`, name: `${src.name} (копия)`, createdAt: now(), updatedAt: now() };
      mockProfiles.push(copy);
      return out(copy);
    }
    case "export_profiles":
      return out(JSON.stringify({ schemaVersion: 1, exportedAt: now(), profiles: mockProfiles }, null, 2));
    case "import_profiles": {
      const parsed = JSON.parse(String(args.json)) as { profiles?: Profile[] };
      const items = parsed.profiles ?? [];
      mockProfiles.push(...items.map((p) => ({ ...p, id: p.id ? `${p.id}-import-${++mockProfileSeq}` : `profile-${++mockProfileSeq}`, name: `${p.name} (импорт)` })));
      return out(items.length);
    }
    case "list_profile_runs":
      return out([...mockProfileRuns]);
    case "record_profile_run": {
      const input = clone(args.run as ProfileRunInput);
      const run: ProfileRun = { ...input, id: `run-${++mockProfileRunSeq}`, appliedAt: now(), rolledBack: false };
      mockProfileRuns.unshift(run);
      return out(run);
    }
    case "rollback_profile_run": {
      const run = mockProfileRuns.find((r) => r.id === String(args.id));
      if (!run) throw new Error("Запуск профиля не найден");
      run.rolledBack = true;
      run.rolledBackAt = now();
      return out(run);
    }
    case "install_opencode_bridge": {
      const scope = String(args.scope || "global");
      const entry = primary("frontend-ui-engineering") ?? catalog.skills[0];
      const inst = { ...makeInstalled(entry, scope), id: "opencode-skills-manager", display_name: "OpenCode Skills Manager", description: "Помощник OpenCode Skills Manager" };
      installed[inst.id] = inst;
      const res: InstallOutcome = { installed: inst, targetDir: inst.target_dir, warningsAccepted: true };
      return out(res);
    }
    case "list_library":
      return out([...mockLibrary]);
    case "import_library_folder": {
      const p = String(args.path);
      const name = p.split(/[\\/]/).filter(Boolean).pop() ?? "local-skill";
      const id = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "local-skill";
      if (mockLibrary.some((x) => x.id === id)) throw new Error("Навык уже есть в библиотеке");
      const item: LibraryItem = {
        id,
        displayName: name,
        description: "Навык, импортированный из локальной папки.",
        category: "dev",
        tags: ["библиотека"],
        notes: "",
        source: "Локальная папка",
        license: "unknown",
        importedAt: now(),
        updatedAt: now(),
        files: [{ path: "SKILL.md", size: 512, sha256: "0".repeat(64) }],
        totalSize: 512,
        scanStatus: "clean",
        scanWarnings: 0,
      };
      mockLibrary.unshift(item);
      return out(item);
    }
    case "import_installed_to_library": {
      const id = String(args.id);
      if (mockLibrary.some((x) => x.id === id)) throw new Error("Навык уже есть в библиотеке");
      const item: LibraryItem = {
        id,
        displayName: id,
        description: "Установленный навык, сохранённый в библиотеку.",
        category: "dev",
        tags: ["библиотека"],
        notes: "",
        source: "Установленный навык",
        license: "MIT",
        importedAt: now(),
        updatedAt: now(),
        files: [{ path: "SKILL.md", size: 1024, sha256: "1".repeat(64) }],
        totalSize: 1024,
        scanStatus: "clean",
        scanWarnings: 0,
      };
      mockLibrary.unshift(item);
      return out(item);
    }
    case "update_library_meta": {
      const item = mockLibrary.find((x) => x.id === String(args.id));
      if (!item) throw new Error("Навык не найден в библиотеке");
      item.tags = (args.tags as string[]) ?? [];
      item.notes = String(args.notes ?? "");
      item.updatedAt = now();
      return out(item);
    }
    case "delete_library_item":
      mockLibrary = mockLibrary.filter((x) => x.id !== String(args.id));
      return out(undefined);
    case "install_library_skill": {
      const id = String(args.id);
      const item = mockLibrary.find((x) => x.id === id);
      if (!item) throw new Error("Навык не найден в библиотеке");
      const scope = String(args.scope || "global");
      const entry = primary(id) ?? ({
        id,
        display_name: item.displayName,
        description: item.description,
        category: item.category,
        tags: item.tags,
        trust: "scanned",
        primary: true,
        source: { source_id: "library", repo: "Локальная библиотека", commit: "local", path: "", license: item.license, trust: "scanned", url: "" },
        files: item.files,
        manifest_hash: "library",
        scan: { status: "clean", findings: [] },
        deps: { runtimes: [], env: [], os: [] },
        total_size: item.totalSize,
        context_chars: 10,
      } as unknown as SkillEntry);
      installed[id] = makeInstalled(entry, scope);
      const res: InstallOutcome = { installed: installed[id], targetDir: installed[id].target_dir, warningsAccepted: true };
      return out(res);
    }
    case "export_library":
      return out(JSON.stringify({ schemaVersion: 1, exportedAt: now(), items: [] }));
    case "import_library_bundle": {
      const res: LibraryImportOutcome = { imported: 0, skipped: 0 };
      return out(res);
    }
    case "read_text_file":
      throw new Error("Чтение файлов доступно только в настольном приложении");
    case "check_environment":
      return out([
        { id: "git", name: "Git", found: true, version: "git version 2.51.0.windows.1" },
        { id: "node", name: "Node.js", found: true, version: "v24.11.0" },
        { id: "python", name: "Python", found: true, version: "Python 3.12.10" },
        { id: "cargo", name: "Cargo", found: true, version: "cargo 1.93.0" },
        { id: "pwsh", name: "PowerShell 7", found: false },
        { id: "powershell", name: "Windows PowerShell", found: true, version: "5.1.26100.10248" },
        { id: "docker", name: "Docker", found: false },
        { id: "gh", name: "GitHub CLI", found: true, version: "gh version 2.85.0" },
        { id: "opencode", name: "OpenCode", found: true, version: "opencode v2.6.7" },
      ] as ToolStatus[]);
    case "open_folder":
      return out(undefined);
    default:
      throw new Error(`Неизвестная команда: ${cmd}`);
  }
}

export const mockTrust: TrustLevel[] = ["verified", "scanned", "community"];
