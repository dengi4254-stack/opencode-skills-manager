import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  ArchiveRestore,
  ArrowRight,
  BadgeCheck,
  Boxes,
  Check,
  CheckCircle2,
  ChevronDown,
  Clock,
  Copy,
  Download,
  ExternalLink,
  FileDown,
  FileText,
  FolderOpen,
  Globe,
  History,
  Info,
  Layers,
  ListChecks,
  LoaderCircle,
  Package,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  Search,
  Settings as SettingsIcon,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Star,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { api, copyText, isTauriApp, openExternal, pickDirectory, pickTextFile, saveTextFile } from "./api";
import Modal from "./components/Modal";
import { CategoryIcon } from "./icons";
import { PROFILES, type ProfileDef } from "./profiles";
import { buildSkillsMarkdown } from "./skillsDoc";
import { useFocusTrap } from "./useFocusTrap";
import {
  CATEGORIES,
  categoryById,
  entryKey,
  formatBytes,
  formatDate,
  formatNumber,
  formatShortDate,
  trustLabel,
  type ActivityEntry,
  type AppInfo,
  type AppUpdateInfo,
  type BackupView,
  type Catalog,
  type CatalogPayload,
  type CustomSourceMeta,
  type FileBackupInfo,
  type InstallPlan,
  type InstalledSkill,
  type InstalledView,
  type InventoryMcp,
  type InventoryReport,
  type LibraryItem,
  type McpCatalog,
  type McpServerInput,
  type Profile,
  type ProfileAgent,
  type ProfileMcp,
  type ProfileRun,
  type PromptBundle,
  type ScanFinding,
  type Settings,
  type SkillEntry,
  type ToolStatus,
  type TrustLevel,
  type ViewId,
} from "./types";

type ToastKind = "success" | "error" | "info";
interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

interface InstallTarget {
  id: string;
  sourceId: string;
  commit: string;
  updateOf?: InstalledView;
}

interface ConfirmState {
  title: string;
  body: ReactNode;
  confirmLabel: string;
  danger?: boolean;
  action: () => Promise<void>;
}

const MCP_CATEGORIES: Array<[string, string]> = [
  ["all", "Все"],
  ["docs", "Документация"],
  ["browser", "Браузер и тесты"],
  ["dev", "Разработка"],
  ["web", "Веб и поиск"],
  ["databases", "Базы данных"],
  ["cloud", "Облака и DevOps"],
  ["memory", "Память и рассуждения"],
  ["monitoring", "Мониторинг"],
];

function mcpCategoryLabel(id: string): string {
  return MCP_CATEGORIES.find(([cid]) => cid === id)?.[1] ?? "Другое";
}

interface EditorState {
  kind: "agent" | "rule";
  mode: "create" | "edit";
  scope: "global" | "project";
  path?: string;
  title: string;
  content: string;
  original: string;
  loading: boolean;
  busy: boolean;
  error: string | null;
}

const AGENT_TEMPLATE = `---
description: Кратко опишите, для чего нужен агент и когда его вызывать
mode: subagent
permissions:
  - action: edit
    resource: "*"
    effect: deny
---

Опишите роль агента, правила работы и формат отчёта.`;

const RULE_TEMPLATES: Array<{ id: string; label: string; text: string }> = [
  {
    id: "base",
    label: "Базовые правила",
    text: `# Правила проекта

- Сначала прочитай существующий код и документацию, затем предлагай изменения.
- Не меняй чужие файлы и конфигурацию без явной необходимости.
- После изменений запускай проверки и тесты проекта.
- В ответе кратко перечисляй изменённые файлы и результаты проверок.
`,
  },
  {
    id: "web",
    label: "Веб-разработка",
    text: `# Правила веб-проекта

- Соблюдай доступность (WCAG 2.2 AA): семантика, клавиатура, контраст, focus-видимые элементы.
- Проверяй адаптивность и состояния загрузки/ошибок/пустых данных.
- Запускай сборку, линтер и тесты фронтенда после изменений.
- Не добавляй новые зависимости без необходимости.
`,
  },
  {
    id: "1c",
    label: "1С:Предприятие",
    text: `# Правила разработки 1С

- Не изменяй конфигурацию и внешние обработки без явного подтверждения.
- Соблюдай стандарты разработки 1С и именование объектов.
- Для запросов проверяй производительность и использование индексов.
- Изменения в модулях сопровождай проверкой синтаксиса BSL.
`,
  },
  {
    id: "rust",
    label: "Rust и Windows",
    text: `# Правила Rust/Windows-проекта

- Соблюдай rustfmt и устраняй предупреждения clippy.
- Не используй unwrap/expect в production-коде без обоснования.
- Запускай cargo test после изменений; проверяй междисковые сценарии на Windows.
- Не коммить секреты, ключи подписи и локальные файлы.
`,
  },
];

function buildLineDiff(oldText: string, newText: string): Array<{ kind: "same" | "add" | "del"; text: string }> {
  const a = oldText.replace(/\r\n/g, "\n").split("\n");
  const b = newText.replace(/\r\n/g, "\n").split("\n");
  const n = a.length;
  const m = b.length;
  if (n * m > 250000) {
    return [
      ...a.map((text) => ({ kind: "del" as const, text })),
      ...b.map((text) => ({ kind: "add" as const, text })),
    ];
  }
  const dp: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }
  const out: Array<{ kind: "same" | "add" | "del"; text: string }> = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      out.push({ kind: "same", text: a[i] });
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      out.push({ kind: "del", text: a[i++] });
    } else {
      out.push({ kind: "add", text: b[j++] });
    }
  }
  while (i < n) out.push({ kind: "del", text: a[i++] });
  while (j < m) out.push({ kind: "add", text: b[j++] });
  return out;
}

const PAGE_HINTS: Record<ViewId, string> = {
  catalog: "Каталог навыков",
  list: "Список навыков",
  installed: "Установленные навыки",
  updates: "Обновления",
  profiles: "Наборы",
  sources: "Источники",
  mcp: "MCP-серверы",
  backups: "Резервные копии",
  check: "Проверка и безопасность",
  activity: "Журнал",
  settings: "Настройки",
};

type CheckTab = "issues" | "skills" | "agents" | "mcp" | "rules" | "config" | "env";

function inventoryScopeLabel(scope: string): string {
  if (scope === "project") return "Проект";
  if (scope === "system") return "Система";
  if (scope === "global") return "Глобально";
  return scope;
}

function inventoryOriginLabel(origin: string): string {
  if (origin === "opencode") return "OpenCode";
  if (origin === "claude") return "совместимость Claude";
  if (origin === "agents") return "совместимость Agents";
  if (origin === "system") return "системный";
  if (origin === "config") return "конфигурация";
  if (origin === "file") return "файл";
  if (origin === "legacy") return "устаревший каталог";
  if (origin === "builtin") return "встроенный";
  return origin;
}

function backupReasonLabel(reason: string): string {
  if (reason === "install") return "Перед установкой";
  if (reason === "uninstall") return "Перед удалением";
  if (reason === "restore-replace") return "Замена при восстановлении";
  return "Резервная копия";
}

function backupScopeLabel(b: BackupView): string {
  if (b.scope === "project") return "Проект";
  if (b.scope === "global") return "Глобально";
  return "Назначение не указано";
}

function fileBackupKindLabel(kind: string): string {
  if (kind === "agent") return "Агент";
  if (kind === "rule") return "Правила";
  if (kind === "config") return "Конфигурация MCP";
  return kind;
}

interface McpEditorState {
  mode: "catalog" | "form";
  scope: "global" | "project";
  originalName: string | null;
  input: McpServerInput;
  loading: boolean;
  busy: boolean;
  error: string | null;
}

function emptyMcpInput(): McpServerInput {
  return {
    name: "",
    kind: "local",
    disabled: false,
    codemode: true,
    pool: undefined,
    protocol: undefined,
    command: [],
    cwd: undefined,
    url: undefined,
    oauth: false,
    env: [],
    headers: [],
  };
}

function mcpInputPreview(input: McpServerInput): string {
  const obj: Record<string, unknown> = { type: input.kind };
  if (input.kind === "local") {
    obj.command = input.command.map((s) => s.trim()).filter(Boolean);
    if (input.cwd?.trim()) obj.cwd = input.cwd.trim();
    if (input.env.length) {
      obj.environment = Object.fromEntries(input.env.filter((e) => e.name.trim()).map((e) => [e.name.trim(), e.value]));
    }
  } else {
    obj.url = input.url?.trim() ?? "";
    if (input.headers.length) {
      obj.headers = Object.fromEntries(input.headers.filter((h) => h.name.trim()).map((h) => [h.name.trim(), h.value]));
    }
    if (!input.oauth) obj.oauth = false;
  }
  if (input.disabled) obj.disabled = true;
  if (!input.codemode) obj.codemode = false;
  if (input.pool !== undefined) obj.pool = input.pool;
  if (input.protocol?.trim()) obj.protocol = input.protocol.trim();
  return JSON.stringify(obj, null, 2);
}

function fileBackupActionLabel(action: string): string {
  if (action === "create") return "Создание";
  if (action === "update") return "Изменение";
  if (action === "delete") return "Удаление";
  if (action === "restore-replace") return "Замена при восстановлении";
  return action;
}

function trustClass(t: TrustLevel): string {
  return t;
}

function TrustBadge({ trust, small = false }: { trust: TrustLevel; small?: boolean }) {
  const Icon = trust === "verified" ? ShieldCheck : Check;
  return (
    <span className={`badge ${trustClass(trust)}${small ? " small" : ""}`}>
      <Icon size={small ? 10 : 11} strokeWidth={2.4} />
      {trustLabel(trust)}
    </span>
  );
}

function trustRank(t: TrustLevel): number {
  return t === "verified" ? 0 : t === "scanned" ? 1 : 2;
}

function starsOf(entry: { stars?: number; source?: { stars?: number } } | undefined): number | undefined {
  return entry?.stars ?? entry?.source?.stars;
}

function StarsBadge({ stars, compact = false }: { stars?: number; compact?: boolean }) {
  if (stars === undefined) return null;
  return (
    <span
      className={`stars-badge${compact ? " compact" : ""}`}
      title={`Звёзд на GitHub: ${formatNumber(stars)}`}
      aria-label={`Звёзд на GitHub: ${formatNumber(stars)}`}
    >
      <Star size={compact ? 11 : 12} aria-hidden="true" />
      {formatNumber(stars)}
    </span>
  );
}

function filesWord(n: number): string {
  const m = n % 100;
  if (m >= 11 && m <= 14) return "файлов";
  const d = n % 10;
  if (d === 1) return "файл";
  if (d >= 2 && d <= 4) return "файла";
  return "файлов";
}

function Toggle({
  checked,
  onChange,
  label,
  hint,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  hint?: string;
}) {
  return (
    <label className="toggle-row">
      <span>
        <b>{label}</b>
        {hint && <small>{hint}</small>}
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        className={`switch${checked ? " on" : ""}`}
        onClick={() => onChange(!checked)}
      >
        <i />
      </button>
    </label>
  );
}

function TrustMark({ trust }: { trust: TrustLevel }) {
  const Icon = trust === "verified" ? ShieldCheck : trust === "scanned" ? Check : Info;
  return (
    <span className={`trust-mark ${trust}`}>
      <Icon size={13} />
      {trustLabel(trust)}
    </span>
  );
}

function EmptyState({
  icon,
  title,
  text,
  action,
}: {
  icon: ReactNode;
  title: string;
  text: string;
  action?: ReactNode;
}) {
  return (
    <div className="empty-state">
      <div className="empty-icon">{icon}</div>
      <h3>{title}</h3>
      <p>{text}</p>
      {action}
    </div>
  );
}

function riskNeeded(plan: InstallPlan | null): boolean {
  if (!plan) return false;
  return (
    plan.warnings.length > 0 ||
    plan.conflicts.length > 0 ||
    plan.modified ||
    (plan.targetExists && !plan.owned) ||
    plan.trust === "community"
  );
}

export default function App() {
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [customSources, setCustomSources] = useState<CustomSourceMeta[]>([]);
  const [installed, setInstalled] = useState<InstalledView[]>([]);
  const [activity, setActivity] = useState<ActivityEntry[]>([]);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [view, setView] = useState<ViewId>("mcp");
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastSeq = useRef(0);
  const pushToast = useCallback((kind: ToastKind, message: string) => {
    const id = ++toastSeq.current;
    setToasts((prev) => [...prev.slice(-3), { id, kind, message }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, kind === "error" ? 7000 : 4500);
  }, []);
  const dismissToast = (id: number) => setToasts((prev) => prev.filter((t) => t.id !== id));

  // Catalog browser controls
  const [category, setCategory] = useState("all");
  const [query, setQuery] = useState("");
  const [trustFilter, setTrustFilter] = useState<"all" | TrustLevel>("all");
  const [starsFilter, setStarsFilter] = useState<"all" | "100" | "1000" | "10000">("all");
  const [sortBy, setSortBy] = useState<"trust" | "name" | "size" | "stars-desc" | "stars-asc">("trust");
  const [visibleCount, setVisibleCount] = useState(48);

  // List page controls
  const [listQuery, setListQuery] = useState("");
  const [listCategory, setListCategory] = useState("all");
  const [listTrust, setListTrust] = useState<"all" | TrustLevel>("all");
  const [listStars, setListStars] = useState<"all" | "100" | "1000" | "10000">("all");
  const [listSort, setListSort] = useState<"default" | "stars-desc" | "stars-asc">("default");
  const [listVisible, setListVisible] = useState(80);

  // Drawer
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [drawerKey, setDrawerKey] = useState<string | null>(null);

  // Install flow
  const [installTarget, setInstallTarget] = useState<InstallTarget | null>(null);
  const [installScope, setInstallScope] = useState<"global" | "project">("global");
  const [installProject, setInstallProject] = useState("");
  const [installPlan, setInstallPlan] = useState<InstallPlan | null>(null);
  const [planLoading, setPlanLoading] = useState(false);
  const [planError, setPlanError] = useState<string | null>(null);
  const [installBusy, setInstallBusy] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);
  const [confirmRisk, setConfirmRisk] = useState(false);

  // Uninstall flow
  const [uninstallTarget, setUninstallTarget] = useState<InstalledView | null>(null);
  const [uninstallForce, setUninstallForce] = useState(false);
  const [uninstallBusy, setUninstallBusy] = useState(false);

  // Confirm dialog for batch actions
  const [confirmState, setConfirmState] = useState<ConfirmState | null>(null);
  const [confirmBusy, setConfirmBusy] = useState(false);
  const [confirmProgress, setConfirmProgress] = useState<{ done: number; total: number; label: string } | null>(
    null,
  );

  // Prompt export
  const [promptIds, setPromptIds] = useState<string[]>([]);
  const [exportOpen, setExportOpen] = useState(false);
  const [exportScope, setExportScope] = useState<"global" | "project">("global");
  const [exportProject, setExportProject] = useState("");
  const [exportBundle, setExportBundle] = useState<PromptBundle | null>(null);
  const [exportLoading, setExportLoading] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exportTab, setExportTab] = useState<"prompt" | "manifest" | "powershell">("prompt");
  const [copiedTab, setCopiedTab] = useState<string | null>(null);

  // Sources
  const [customRepo, setCustomRepo] = useState("");
  const [customRef, setCustomRef] = useState("");
  const [sourceBusy, setSourceBusy] = useState<string | null>(null);

  // Backups
  const [backups, setBackups] = useState<BackupView[]>([]);
  const [backupQuery, setBackupQuery] = useState("");
  const [backupScope, setBackupScope] = useState<"all" | "global" | "project">("all");
  const [expandedBackup, setExpandedBackup] = useState<string | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<BackupView | null>(null);
  const [restoreScope, setRestoreScope] = useState<"global" | "project">("global");
  const [restoreProject, setRestoreProject] = useState("");
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);

  // OpenCode inventory / compatibility check
  const [inventory, setInventory] = useState<InventoryReport | null>(null);
  const [inventoryLoading, setInventoryLoading] = useState(false);
  const [inventoryError, setInventoryError] = useState<string | null>(null);
  const [inventoryProject, setInventoryProject] = useState("");
  const [inventoryNonce, setInventoryNonce] = useState(0);
  const [checkTab, setCheckTab] = useState<CheckTab>("issues");
  const [tools, setTools] = useState<ToolStatus[] | null>(null);
  const [toolsBusy, setToolsBusy] = useState(false);

  // File-based agents/rules editing and their backups
  const [fileBackups, setFileBackups] = useState<FileBackupInfo[]>([]);
  const [editor, setEditor] = useState<EditorState | null>(null);
  const [agentNewId, setAgentNewId] = useState("");
  const [mcpCatalog, setMcpCatalog] = useState<McpCatalog | null>(null);
  const [mcpEditor, setMcpEditor] = useState<McpEditorState | null>(null);
  const [mcpDiagOutput, setMcpDiagOutput] = useState<string | null>(null);
  const [mcpDiagBusy, setMcpDiagBusy] = useState(false);
  const [mcpQuery, setMcpQuery] = useState("");
  const [mcpCategory, setMcpCategory] = useState("all");
  const [mcpStars, setMcpStars] = useState<"all" | "100" | "1000" | "10000">("all");
  const [mcpSort, setMcpSort] = useState<"stars-desc" | "stars-asc" | "name">("stars-desc");
  const [mcpScope, setMcpScope] = useState<"global" | "project">("global");

  // Profiles and local library
  const [profileTab, setProfileTab] = useState<"profiles" | "library">("profiles");
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [profileRuns, setProfileRuns] = useState<ProfileRun[]>([]);
  const [libraryItems, setLibraryItems] = useState<LibraryItem[]>([]);
  const [profileNonce, setProfileNonce] = useState(0);
  const [profileEditor, setProfileEditor] = useState<{
    id: string;
    name: string;
    description: string;
    targetScope: "global" | "project";
    skills: string[];
    agents: ProfileAgent[];
    agentsMd: string;
    mcp: ProfileMcp[];
    busy: boolean;
    error: string | null;
  } | null>(null);
  const [profileApply, setProfileApply] = useState<Profile | null>(null);
  const [profileApplyBusy, setProfileApplyBusy] = useState(false);
  const [libraryQuery, setLibraryQuery] = useState("");
  const [libraryCategory, setLibraryCategory] = useState("all");
  const [libraryEdit, setLibraryEdit] = useState<{ id: string; tags: string; notes: string; busy: boolean; error: string | null } | null>(null);
  const [installedPickerOpen, setInstalledPickerOpen] = useState(false);
  const [bridgeOpen, setBridgeOpen] = useState(false);
  const [bridgeBusy, setBridgeBusy] = useState(false);

  // Operation flags
  const [refreshing, setRefreshing] = useState(false);
  const [appUpdate, setAppUpdate] = useState<AppUpdateInfo | null>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  const autoTried = useRef(false);

  const reloadAfterChange = useCallback(async () => {
    const [payload, inst, act, info, s, bks, fbs] = await Promise.all([
      api.getCatalog(),
      api.getInstalled(),
      api.getActivity(),
      api.getAppInfo(),
      api.getSettings(),
      api.listBackups(),
      api.listFileBackups(),
    ]);
    setCatalog(payload.catalog);
    setCustomSources(payload.customSources);
    setInstalled(inst);
    setActivity(act);
    setAppInfo(info);
    setSettings(s);
    setBackups(bks);
    setFileBackups(fbs);
  }, []);

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const [info, payload, inst, act, s, bks, fbs] = await Promise.all([
        api.getAppInfo(),
        api.getCatalog(),
        api.getInstalled(),
        api.getActivity(),
        api.getSettings(),
        api.listBackups(),
        api.listFileBackups(),
      ]);
      setAppInfo(info);
      setCatalog(payload.catalog);
      setCustomSources(payload.customSources);
      setInstalled(inst);
      setActivity(act);
      setSettings(s);
      setBackups(bks);
      setFileBackups(fbs);
      setLoadError(null);
    } catch (e) {
      setLoadError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  // ---- Derived catalog data -------------------------------------------------
  const allSkills = catalog?.skills ?? [];
  const groups = useMemo(() => {
    const map = new Map<string, SkillEntry[]>();
    for (const s of allSkills) {
      const list = map.get(s.id) ?? [];
      list.push(s);
      map.set(s.id, list);
    }
    for (const list of map.values()) {
      list.sort((a, b) => Number(b.primary) - Number(a.primary) || trustRank(a.trust) - trustRank(b.trust));
    }
    return map;
  }, [allSkills]);

  const uniqueById = useMemo(() => {
    const map = new Map<string, SkillEntry>();
    for (const [id, list] of groups) {
      if (list.length) map.set(id, list.find((x) => x.primary) ?? list[0]);
    }
    return map;
  }, [groups]);

  const showCommunity = settings?.showCommunity ?? true;
  const baseEntries = useMemo(() => {
    const list = Array.from(uniqueById.values());
    return showCommunity ? list : list.filter((e) => e.trust !== "community");
  }, [uniqueById, showCommunity]);

  const installedById = useMemo(() => {
    const map = new Map<string, InstalledView>();
    for (const v of installed) map.set(v.installed.id, v);
    return map;
  }, [installed]);

  const categoryCounts = useMemo(() => {
    const counts: Record<string, number> = { all: baseEntries.length };
    for (const e of baseEntries) counts[e.category] = (counts[e.category] ?? 0) + 1;
    return counts;
  }, [baseEntries]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    let list = baseEntries.filter((e) => {
      if (category !== "all" && e.category !== category) return false;
      if (trustFilter !== "all" && e.trust !== trustFilter) return false;
      if (starsFilter !== "all" && (e.source.stars ?? 0) < Number(starsFilter)) return false;
      if (!q) return true;
      const haystack = [e.id, e.display_name, e.description, e.summary_ru ?? "", e.source.repo, ...e.tags]
        .join(" ")
        .toLowerCase();
      return q.split(/\s+/).every((part) => haystack.includes(part));
    });
    list = [...list].sort((a, b) => {
      if (sortBy === "name") return a.display_name.localeCompare(b.display_name, "ru");
      if (sortBy === "size") return a.total_size - b.total_size;
      if (sortBy === "stars-desc") return (b.source.stars ?? -1) - (a.source.stars ?? -1) || a.id.localeCompare(b.id);
      if (sortBy === "stars-asc") return (a.source.stars ?? -1) - (b.source.stars ?? -1) || a.id.localeCompare(b.id);
      return trustRank(a.trust) - trustRank(b.trust) || a.id.localeCompare(b.id);
    });
    return list;
  }, [baseEntries, category, query, trustFilter, starsFilter, sortBy]);

  useEffect(() => {
    setVisibleCount(48);
  }, [category, query, trustFilter, starsFilter, sortBy, showCommunity]);

  const showFeatured = view === "catalog" && category === "all" && !query.trim() && trustFilter === "all" && starsFilter === "all";
  const featured = showFeatured ? filtered.find((e) => e.id === "security-audit") : undefined;
  const cardList = featured ? filtered.filter((e) => e.id !== featured.id) : filtered;
  const visibleCards = cardList.slice(0, visibleCount);
  const visibleFeatured = featured;
  const shownCount = visibleCards.length + (visibleFeatured ? 1 : 0);

  const listFiltered = useMemo(() => {
    const q = listQuery.trim().toLowerCase();
    const catOrder = (id: string) => {
      const idx = CATEGORIES.findIndex((c) => c.id === id);
      return idx < 0 ? 999 : idx;
    };
    return baseEntries
      .filter((e) => {
        if (listCategory !== "all" && e.category !== listCategory) return false;
        if (listTrust !== "all" && e.trust !== listTrust) return false;
        if (listStars !== "all" && (e.source.stars ?? 0) < Number(listStars)) return false;
        if (!q) return true;
        const haystack = [
          e.id,
          e.display_name,
          e.summary_ru ?? "",
          e.description,
          e.source.repo,
          categoryById(e.category).title,
          ...e.tags,
        ]
          .join(" ")
          .toLowerCase();
        return q.split(/\s+/).every((part) => haystack.includes(part));
      })
      .sort((a, b) => {
        if (listSort === "stars-desc") return (b.source.stars ?? -1) - (a.source.stars ?? -1) || a.id.localeCompare(b.id);
        if (listSort === "stars-asc") return (a.source.stars ?? -1) - (b.source.stars ?? -1) || a.id.localeCompare(b.id);
        return (
          catOrder(a.category) - catOrder(b.category) ||
          trustRank(a.trust) - trustRank(b.trust) ||
          a.id.localeCompare(b.id)
        );
      });
  }, [baseEntries, listQuery, listCategory, listTrust, listStars, listSort]);

  useEffect(() => {
    setListVisible(80);
  }, [listQuery, listCategory, listTrust, listStars, showCommunity]);

  const listShown = listFiltered.slice(0, listVisible);
  const selectedEntries = useMemo(
    () => promptIds.map((id) => uniqueById.get(id)).filter((e): e is SkillEntry => !!e),
    [promptIds, uniqueById],
  );

  const updates = useMemo(() => installed.filter((v) => v.updateAvailable), [installed]);
  const installedDeps = useMemo(() => {
    const runtimes = new Set<string>();
    const env = new Set<string>();
    for (const v of installed) {
      const entry = uniqueById.get(v.installed.id);
      if (!entry) continue;
      entry.deps.runtimes.forEach((r) => runtimes.add(r));
      entry.deps.env.forEach((e) => env.add(e));
    }
    return { runtimes: Array.from(runtimes).sort(), env: Array.from(env).sort() };
  }, [installed, uniqueById]);
  const builtInSources = useMemo(
    () => (catalog?.sources ?? []).filter((s) => !s.id.startsWith("custom:")),
    [catalog],
  );

  const filteredBackups = useMemo(() => {
    const q = backupQuery.trim().toLowerCase();
    return backups.filter((b) => {
      if (backupScope !== "all" && b.scope !== backupScope) return false;
      if (!q) return true;
      const haystack = [b.id, b.name, b.reason, b.source ?? "", b.projectPath ?? "", backupScopeLabel(b)]
        .join(" ")
        .toLowerCase();
      return q.split(/\s+/).every((part) => haystack.includes(part));
    });
  }, [backups, backupQuery, backupScope]);

  const backupsTotalBytes = useMemo(() => backups.reduce((sum, b) => sum + b.sizeBytes, 0), [backups]);

  const filteredMcpCatalog = useMemo(() => {
    const q = mcpQuery.trim().toLowerCase();
    const list = (mcpCatalog?.servers ?? []).filter((s) => {
      if (mcpCategory !== "all" && s.category !== mcpCategory) return false;
      if (mcpStars !== "all" && (s.stars ?? 0) < Number(mcpStars)) return false;
      if (!q) return true;
      const hay = [s.name, s.id, s.description, s.repo, s.license, s.category, ...s.env.map((e) => e.name)].join(" ").toLowerCase();
      return q.split(/\s+/).every((part) => hay.includes(part));
    });
    return [...list].sort((a, b) => {
      if (mcpSort === "name") return a.name.localeCompare(b.name, "ru");
      if (mcpSort === "stars-asc") return (a.stars ?? -1) - (b.stars ?? -1) || a.name.localeCompare(b.name, "ru");
      return (b.stars ?? -1) - (a.stars ?? -1) || a.name.localeCompare(b.name, "ru");
    });
  }, [mcpCatalog, mcpCategory, mcpQuery, mcpStars, mcpSort]);

  const drawerList = selectedId ? groups.get(selectedId) ?? [] : [];
  const drawerEntry =
    drawerList.find((e) => entryKey(e) === drawerKey) ?? drawerList.find((e) => e.primary) ?? drawerList[0];

  const openDrawer = (entry: SkillEntry) => {
    setSelectedId(entry.id);
    setDrawerKey(entryKey(entry));
  };

  const closeDrawer = () => {
    setSelectedId(null);
    setDrawerKey(null);
  };

  const drawerRef = useFocusTrap<HTMLElement>(!!selectedId, closeDrawer);

  const togglePrompt = (id: string) => {
    setPromptIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  // ---- Refresh catalog ------------------------------------------------------
  const refreshCatalog = useCallback(
    async (silent = false) => {
      if (!silent) setRefreshing(true);
      try {
        const res = await api.refreshCatalog();
        if (!silent) {
          pushToast(
            "success",
            `Каталог обновлён: версия ${res.version}, ${formatNumber(res.entries)} навыков, подпись подтверждена`,
          );
        }
        await reloadAfterChange();
      } catch (e) {
        if (!silent) pushToast("error", `Не удалось обновить каталог: ${String(e)}`);
      } finally {
        if (!silent) setRefreshing(false);
      }
    },
    [pushToast, reloadAfterChange],
  );

  useEffect(() => {
    if (!isTauriApp || autoTried.current || loading) return;
    if (settings?.autoRefreshCatalog && settings.catalogBaseUrl.trim()) {
      autoTried.current = true;
      void refreshCatalog(true);
      void api.refreshMcpCatalog().then((cat) => setMcpCatalog(cat)).catch(() => undefined);
    }
  }, [loading, settings, refreshCatalog]);

  // ---- Install flow ---------------------------------------------------------
  const openInstall = (
    id: string,
    sourceId: string,
    commit: string,
    opts?: { updateOf?: InstalledView; scope?: "global" | "project"; projectPath?: string },
  ) => {
    closeDrawer();
    setInstallTarget({ id, sourceId, commit, updateOf: opts?.updateOf });
    setInstallScope(opts?.scope ?? "global");
    setInstallProject(opts?.projectPath ?? "");
    setInstallPlan(null);
    setPlanError(null);
    setInstallError(null);
    setConfirmRisk(false);
  };

  useEffect(() => {
    if (!installTarget) return;
    if (installScope === "project" && !installProject.trim()) {
      setInstallPlan(null);
      setPlanError(null);
      setPlanLoading(false);
      return;
    }
    let cancelled = false;
    setPlanLoading(true);
    setPlanError(null);
    setInstallError(null);
    setInstallPlan(null);
    setConfirmRisk(false);
    api
      .planInstall({
        id: installTarget.id,
        source_id: installTarget.sourceId,
        commit: installTarget.commit,
        scope: installScope,
        project_path: installScope === "project" ? installProject.trim() : null,
      })
      .then((plan) => {
        if (!cancelled) setInstallPlan(plan);
      })
      .catch((e) => {
        if (!cancelled) setPlanError(String(e));
      })
      .finally(() => {
        if (!cancelled) setPlanLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [installTarget, installScope, installProject]);

  const pickInstallProject = async () => {
    const dir = await pickDirectory("Выберите папку проекта");
    if (dir) setInstallProject(dir);
  };

  const doInstall = async () => {
    if (!installTarget || !installPlan) return;
    if (riskNeeded(installPlan) && !confirmRisk) return;
    setInstallBusy(true);
    setInstallError(null);
    try {
      const allowExternal = installPlan.conflicts.length > 0 || (installPlan.targetExists && !installPlan.owned);
      const outcome = await api.installSkill({
        id: installTarget.id,
        source_id: installTarget.sourceId,
        commit: installTarget.commit,
        scope: installScope,
        project_path: installScope === "project" ? installProject.trim() : null,
        accept_warnings: true,
        allow_external: allowExternal,
        allow_modified: installPlan.modified,
      });
      pushToast(
        "success",
        `${installTarget.updateOf ? "Обновлён" : "Установлен"} навык ${outcome.installed.id}${
          outcome.backupDir ? " · резервная копия создана" : ""
        }`,
      );
      setInstallTarget(null);
      await reloadAfterChange();
    } catch (e) {
      setInstallError(String(e));
    } finally {
      setInstallBusy(false);
    }
  };

  // ---- Uninstall & updates --------------------------------------------------
  const requestUninstall = (v: InstalledView) => {
    setUninstallTarget(v);
    setUninstallForce(false);
  };

  const doUninstall = async () => {
    if (!uninstallTarget) return;
    if (uninstallTarget.modified && !uninstallForce) return;
    setUninstallBusy(true);
    try {
      await api.uninstallSkill({
        id: uninstallTarget.installed.id,
        scope: uninstallTarget.installed.scope,
        project_path: uninstallTarget.installed.project_path ?? null,
        force: uninstallForce || uninstallTarget.modified,
      });
      pushToast("success", `Навык ${uninstallTarget.installed.id} удалён · резервная копия сохранена`);
      setUninstallTarget(null);
      await reloadAfterChange();
    } catch (e) {
      pushToast("error", `Не удалось удалить навык: ${String(e)}`);
    } finally {
      setUninstallBusy(false);
    }
  };

  const startUpdate = (v: InstalledView) => {
    const target = uniqueById.get(v.installed.id);
    if (!target) {
      pushToast("error", "Навык не найден в актуальном каталоге");
      return;
    }
    openInstall(target.id, target.source.source_id, target.source.commit, {
      updateOf: v,
      scope: v.installed.scope === "project" ? "project" : "global",
      projectPath: v.installed.project_path ?? "",
    });
  };

  const updateAll = () => {
    const targets = updates
      .map((v) => ({ v, e: uniqueById.get(v.installed.id) }))
      .filter((x): x is { v: InstalledView; e: SkillEntry } => !!x.e);
    if (!targets.length) return;
    const modifiedCount = targets.filter((x) => x.v.modified).length;
    setConfirmState({
      title: "Обновить все навыки?",
      confirmLabel: `Обновить ${targets.length}`,
      body: (
        <div className="confirm-body">
          <p>
            Будут обновлены: {targets.map((x) => x.e.id).join(", ")}. Перед заменой каждого навыка создаётся
            резервная копия.
          </p>
          {modifiedCount > 0 && (
            <div className="notice warning">
              <AlertTriangle size={16} />
              <span>
                У {modifiedCount} навык(ов) изменены файлы. Автоматическое обновление остановится на них — обновите
                вручную после подтверждения.
              </span>
            </div>
          )}
        </div>
      ),
      action: async () => {
        let ok = 0;
        const failed: string[] = [];
        for (let i = 0; i < targets.length; i++) {
          const { v, e } = targets[i];
          setConfirmProgress({
            done: i,
            total: targets.length,
            label: `Обновляем ${e.id}…`,
          });
          try {
            await api.installSkill({
              id: e.id,
              source_id: e.source.source_id,
              commit: e.source.commit,
              scope: v.installed.scope === "project" ? "project" : "global",
              project_path: v.installed.scope === "project" ? v.installed.project_path ?? null : null,
              accept_warnings: true,
              allow_external: false,
              allow_modified: false,
            });
            ok += 1;
          } catch (err) {
            failed.push(`${e.id}: ${String(err)}`);
          }
          setConfirmProgress({
            done: i + 1,
            total: targets.length,
            label: `Готово ${i + 1} из ${targets.length}`,
          });
        }
        await reloadAfterChange();
        pushToast(failed.length ? "info" : "success", `Обновлено ${ok} из ${targets.length}`);
        if (failed.length) pushToast("error", failed.slice(0, 2).join(" · "));
      },
    });
  };

  // ---- Profiles -------------------------------------------------------------
  const profileEntries = (p: ProfileDef): SkillEntry[] =>
    p.skillIds.map((id) => uniqueById.get(id)).filter((e): e is SkillEntry => !!e);

  const installEntriesBatch = (sourceEntries: SkillEntry[], actionTitle: string, description: string) => {
    if (!sourceEntries.length) {
      pushToast("error", "Не выбрано ни одного навыка");
      return;
    }
    const entries = sourceEntries.filter((e) => installedById.get(e.id)?.installed.manifest_hash !== e.manifest_hash);
    if (!entries.length) {
      pushToast("info", "Все выбранные навыки уже установлены в актуальной версии");
      return;
    }
    const warnings = entries.reduce((n, e) => n + e.scan.findings.filter((f) => f.severity === "warning").length, 0);
    const alreadyInstalled = sourceEntries.length - entries.length;
    setConfirmState({
      title: `${actionTitle}?`,
      confirmLabel: `Установить ${entries.length}`,
      body: (
        <div className="confirm-body">
          <p>{description}</p>
          <div className="chip-list">
            {entries.map((e) => (
              <span className="tag" key={e.id}>
                {e.id}
              </span>
            ))}
          </div>
          {alreadyInstalled > 0 && (
            <div className="notice info">
              <Info size={16} />
              <span>Уже установлены в актуальной версии и будут пропущены: {alreadyInstalled}.</span>
            </div>
          )}
          {warnings > 0 && (
            <div className="notice warning">
              <AlertTriangle size={16} />
              <span>
                Предупреждений сканера: {warnings}. Навыки с предупреждениями будут установлены после вашего
                подтверждения.
              </span>
            </div>
          )}
        </div>
      ),
      action: async () => {
        let ok = 0;
        const failed: string[] = [];
        for (let i = 0; i < entries.length; i++) {
          const e = entries[i];
          setConfirmProgress({
            done: i,
            total: entries.length,
            label: `Устанавливаем ${e.id}…`,
          });
          try {
            await api.installSkill({
              id: e.id,
              source_id: e.source.source_id,
              commit: e.source.commit,
              scope: "global",
              project_path: null,
              accept_warnings: true,
              allow_external: false,
              allow_modified: false,
            });
            ok += 1;
          } catch (err) {
            failed.push(`${e.id}: ${String(err)}`);
          }
          setConfirmProgress({
            done: i + 1,
            total: entries.length,
            label: `Готово ${i + 1} из ${entries.length}`,
          });
        }
        await reloadAfterChange();
        pushToast(failed.length ? "info" : "success", `Установлено ${ok} из ${entries.length}`);
        if (failed.length) pushToast("error", failed.slice(0, 2).join(" · "));
      },
    });
  };

  const installProfile = (p: ProfileDef) =>
    installEntriesBatch(
      profileEntries(p),
      `Установить набор «${p.title}»`,
      "Навыки будут установлены глобально в OpenCode. Перед установкой каждого создаётся резервная копия.",
    );

  const saveSkillsList = async (mode: "auto" | "all") => {
    if (!catalog) return;
    const useSelection = mode === "auto" && selectedEntries.length > 0;
    const entries = useSelection ? selectedEntries : baseEntries;
    if (!entries.length) {
      pushToast("info", "В списке нет навыков для сохранения");
      return;
    }
    const content = buildSkillsMarkdown(entries, catalog, useSelection);
    const filename = useSelection ? "OPENCODE_SKILLS_selected.md" : "OPENCODE_SKILLS.md";
    if (!isTauriApp) {
      pushToast("info", "В браузерном предпросмотре сохранение файла недоступно — используется настольное приложение.");
      return;
    }
    try {
      const ok = await saveTextFile(filename, content);
      if (ok) pushToast("success", `Список сохранён: ${filename}`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  // ---- Custom sources -------------------------------------------------------
  const addCustomSource = async () => {
    const repo = customRepo.trim();
    if (!repo) {
      pushToast("info", "Укажите репозиторий в формате owner/repo или ссылку GitHub");
      return;
    }
    setSourceBusy("Индексируем репозиторий и сканируем навыки…");
    try {
      const res = await api.addCustomSource(repo, customRef.trim() || undefined);
      pushToast("success", `Источник ${res.repo}: добавлено ${res.added} навыков (отклонено ${res.rejected})`);
      setCustomRepo("");
      setCustomRef("");
      await reloadAfterChange();
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setSourceBusy(null);
    }
  };

  const removeCustomSource = (repo: string) => {
    setConfirmState({
      title: "Удалить пользовательский источник?",
      confirmLabel: "Удалить источник",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>
            Навыки из <b>{repo}</b> исчезнут из каталога. Уже установленные навыки останутся в OpenCode.
          </p>
        </div>
      ),
      action: async () => {
        await api.removeCustomSource(repo);
        await reloadAfterChange();
        pushToast("success", `Источник ${repo} удалён`);
      },
    });
  };

  const refreshCustom = async () => {
    if (!customSources.length) {
      pushToast("info", "Пользовательских источников пока нет");
      return;
    }
    setSourceBusy("Обновляем пользовательские источники…");
    try {
      const res = await api.refreshCustomSources();
      pushToast("success", `Обновлено источников: ${res.length}`);
      await reloadAfterChange();
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setSourceBusy(null);
    }
  };

  // ---- Export prompt --------------------------------------------------------
  const openExport = () => {
    if (!promptIds.length) {
      pushToast("info", "Отметьте навыки значком «+» на карточках или в деталях навыка");
      return;
    }
    closeDrawer();
    setExportError(null);
    setExportBundle(null);
    setExportOpen(true);
    setExportTab("prompt");
  };

  useEffect(() => {
    if (!exportOpen) return;
    if (!promptIds.length) {
      setExportBundle(null);
      return;
    }
    if (exportScope === "project" && !exportProject.trim()) {
      setExportBundle(null);
      setExportError(null);
      return;
    }
    let cancelled = false;
    setExportLoading(true);
    setExportError(null);
    api
      .buildPrompt(promptIds, exportScope, exportScope === "project" ? exportProject.trim() : null)
      .then((b) => {
        if (!cancelled) setExportBundle(b);
      })
      .catch((e) => {
        if (!cancelled) {
          setExportBundle(null);
          setExportError(String(e));
        }
      })
      .finally(() => {
        if (!cancelled) setExportLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [exportOpen, promptIds, exportScope, exportProject]);

  const exportContent = (): { text: string; filename: string } => {
    if (!exportBundle) return { text: "", filename: "" };
    if (exportTab === "manifest") return { text: exportBundle.manifest_json, filename: "manifest.json" };
    if (exportTab === "powershell") return { text: exportBundle.powershell, filename: "install.ps1" };
    return { text: exportBundle.prompt, filename: "open-code-install-prompt.md" };
  };

  const copyExport = async () => {
    const { text } = exportContent();
    if (!text) return;
    const ok = await copyText(text);
    if (ok) {
      setCopiedTab(exportTab);
      window.setTimeout(() => setCopiedTab(null), 1600);
    } else {
      pushToast("error", "Не удалось скопировать в буфер обмена");
    }
  };

  const saveExport = async () => {
    const { text, filename } = exportContent();
    if (!text) return;
    if (!isTauriApp) {
      pushToast("info", "Сохранение файлов доступно в настольном приложении. В предпросмотре используйте копирование.");
      return;
    }
    try {
      const ok = await saveTextFile(filename, text);
      if (ok) pushToast("success", `Файл сохранён: ${filename}`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const pickExportProject = async () => {
    const dir = await pickDirectory("Выберите папку проекта");
    if (dir) setExportProject(dir);
  };

  // ---- Backups --------------------------------------------------------------
  const openRestore = (b: BackupView) => {
    setRestoreTarget(b);
    setRestoreScope(b.scope === "project" ? "project" : "global");
    setRestoreProject(b.projectPath ?? "");
    setRestoreError(null);
  };

  const pickRestoreProject = async () => {
    const dir = await pickDirectory("Выберите папку проекта для восстановления");
    if (dir) setRestoreProject(dir);
  };

  const doRestore = async () => {
    if (!restoreTarget) return;
    const project = restoreProject.trim();
    if (restoreScope === "project" && !project) {
      setRestoreError("Выберите папку проекта");
      return;
    }
    setRestoreBusy(true);
    setRestoreError(null);
    try {
      const res = await api.restoreBackup(
        restoreTarget.name,
        restoreScope,
        restoreScope === "project" ? project : null,
      );
      pushToast(
        "success",
        `Навык ${res.id} восстановлен${
          res.replacedBackup ? " · текущая версия сохранена в резервной копии" : ""
        }`,
      );
      setRestoreTarget(null);
      await reloadAfterChange();
    } catch (e) {
      setRestoreError(String(e));
    } finally {
      setRestoreBusy(false);
    }
  };

  const requestDeleteBackup = (b: BackupView) => {
    setConfirmState({
      title: "Удалить резервную копию?",
      confirmLabel: "Удалить копию",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>
            Резервная копия навыка <b>{b.id}</b> от {formatDate(b.createdAt)} будет удалена без возможности
            восстановления.
          </p>
          <div className="plan-box">
            <div className="kv">
              <span>Папка копии</span>
              <b className="mono break">{b.name}</b>
            </div>
            <div className="kv">
              <span>Содержимое</span>
              <b>
                {b.fileCount} {filesWord(b.fileCount)} · {formatBytes(b.sizeBytes)}
              </b>
            </div>
          </div>
          <div className="notice warning">
            <AlertTriangle size={16} />
            <span>Установленный в OpenCode навык не изменится — удаляется только сохранённая копия.</span>
          </div>
        </div>
      ),
      action: async () => {
        await api.deleteBackup(b.name);
        await reloadAfterChange();
        pushToast("success", `Резервная копия ${b.id} удалена`);
      },
    });
  };

  // ---- OpenCode inventory ---------------------------------------------------
  useEffect(() => {
    if (view !== "check" && view !== "mcp" && view !== "profiles") return;
    let cancelled = false;
    setInventoryLoading(true);
    setInventoryError(null);
    api
      .getOpencodeInventory(inventoryProject.trim() || null)
      .then((report) => {
        if (!cancelled) setInventory(report);
      })
      .catch((e) => {
        if (!cancelled) setInventoryError(String(e));
      })
      .finally(() => {
        if (!cancelled) setInventoryLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [view, inventoryProject, inventoryNonce]);

  useEffect(() => {
    if (view !== "mcp" || mcpCatalog) return;
    let cancelled = false;
    api
      .getMcpCatalog()
      .then((cat) => {
        if (!cancelled) setMcpCatalog(cat);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [view, mcpCatalog]);

  const pickInventoryProject = async () => {
    const dir = await pickDirectory("Выберите папку проекта OpenCode");
    if (dir) setInventoryProject(dir);
  };

  const checkToolsNow = async () => {
    setToolsBusy(true);
    try {
      setTools(await api.checkEnvironment());
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setToolsBusy(false);
    }
  };

  // ---- Agents / rules editing ------------------------------------------------
  const requireProject = (): string | null => {
    const p = inventoryProject.trim();
    if (!p) {
      pushToast("info", "Сначала выберите папку проекта в разделе «Проверка»");
      return null;
    }
    return p;
  };

  const openAgentCreate = (scope: "global" | "project") => {
    if (scope === "project" && !requireProject()) return;
    setAgentNewId("");
    setEditor({
      kind: "agent",
      mode: "create",
      scope,
      title: scope === "project" ? "Новый агент проекта" : "Новый глобальный агент",
      content: AGENT_TEMPLATE,
      original: "",
      loading: false,
      busy: false,
      error: null,
    });
  };

  const openAgentEdit = async (path: string, scope: string) => {
    const scopeNorm: "global" | "project" = scope === "project" ? "project" : "global";
    setEditor({
      kind: "agent",
      mode: "edit",
      scope: scopeNorm,
      path,
      title: "Редактирование агента",
      content: "",
      original: "",
      loading: true,
      busy: false,
      error: null,
    });
    try {
      const text = await api.readManagedFile(path, inventoryProject.trim() || null, "agent");
      setEditor((prev) => (prev ? { ...prev, content: text, original: text, loading: false } : prev));
    } catch (e) {
      setEditor((prev) => (prev ? { ...prev, loading: false, error: String(e) } : prev));
    }
  };

  const rulePathFor = (scope: "global" | "project"): string => {
    const sep = inventory?.globalConfigDir.includes("\\") ? "\\" : "/";
    if (scope === "project") {
      const p = inventoryProject.trim();
      return `${p}${sep}AGENTS.md`;
    }
    return `${inventory?.globalConfigDir ?? ""}${sep}AGENTS.md`;
  };

  const openRuleEdit = async (scope: "global" | "project") => {
    if (scope === "project" && !requireProject()) return;
    const path = rulePathFor(scope);
    setEditor({
      kind: "rule",
      mode: "edit",
      scope,
      path,
      title: scope === "project" ? "Правила проекта (AGENTS.md)" : "Глобальные правила (AGENTS.md)",
      content: "",
      original: "",
      loading: true,
      busy: false,
      error: null,
    });
    try {
      const text = await api.readManagedFile(path, inventoryProject.trim() || null, "rule");
      setEditor((prev) => (prev ? { ...prev, content: text, original: text, loading: false, mode: "edit" } : prev));
    } catch (e) {
      const message = String(e);
      if (message.includes("не найден")) {
        // New file: keep the editor open with a ready template.
        setEditor((prev) =>
          prev
            ? { ...prev, content: RULE_TEMPLATES[0].text, original: "", loading: false, mode: "create" }
            : prev,
        );
      } else {
        setEditor((prev) => (prev ? { ...prev, loading: false, error: message } : prev));
      }
    }
  };

  const saveEditor = async () => {
    if (!editor || editor.busy) return;
    const project = inventoryProject.trim() || null;
    setEditor((prev) => (prev ? { ...prev, busy: true, error: null } : prev));
    try {
      if (editor.kind === "agent") {
        const id = editor.mode === "create" ? agentNewId.trim() : null;
        if (editor.mode === "create" && !id) throw new Error("Укажите ID агента");
        await api.saveAgentFile({
          project_path: editor.scope === "project" ? project : null,
          scope: editor.scope,
          existing_path: editor.mode === "edit" ? editor.path ?? null : null,
          id,
          content: editor.content,
        });
        pushToast("success", `Агент ${id ?? ""} сохранён · резервная копия создана`.replace(/\s+/g, " "));
      } else {
        await api.saveRuleFile({
          project_path: editor.scope === "project" ? project : null,
          scope: editor.scope,
          content: editor.content,
        });
        pushToast("success", "Правила сохранены · резервная копия создана");
      }
      setEditor(null);
      await reloadAfterChange();
      setInventoryNonce((n) => n + 1);
    } catch (e) {
      setEditor((prev) => (prev ? { ...prev, busy: false, error: String(e) } : prev));
    }
  };

  const requestDeleteManaged = (path: string, kind: "agent" | "rule", label: string) => {
    setConfirmState({
      title: `Удалить ${kind === "agent" ? "агента" : "правила"}?`,
      confirmLabel: "Удалить",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>
            Файл <b className="mono">{path}</b> будет удалён. Перед удалением содержимое сохранится в резервной копии.
          </p>
          <div className="notice warning">
            <AlertTriangle size={16} />
            <span>OpenCode перестанет видеть этот {kind === "agent" ? "агент" : "файл правил"} после перезапуска или новой сессии.</span>
          </div>
        </div>
      ),
      action: async () => {
        await api.deleteManagedFile(path, inventoryProject.trim() || null, kind);
        await reloadAfterChange();
        setInventoryNonce((n) => n + 1);
        pushToast("success", `${label} удалён · резервная копия сохранена`);
      },
    });
  };

  const requestRestoreFileBackup = (b: FileBackupInfo) => {
    setConfirmState({
      title: "Восстановить файл из резервной копии?",
      confirmLabel: "Восстановить",
      body: (
        <div className="confirm-body">
          <p>
            Файл <b className="mono">{b.targetPath}</b> будет приведён к состоянию из копии ({fileBackupActionLabel(b.action)}).
          </p>
          {b.action === "create" || !b.existed ? (
            <div className="notice warning">
              <AlertTriangle size={16} />
              <span>Копия была создана перед созданием файла: восстановление удалит этот файл.</span>
            </div>
          ) : (
            <div className="notice info">
              <Info size={16} />
              <span>Текущее содержимое файла сначала будет сохранено в новую резервную копию.</span>
            </div>
          )}
        </div>
      ),
      action: async () => {
        const res = await api.restoreFileBackup(b.id);
        await reloadAfterChange();
        setInventoryNonce((n) => n + 1);
        pushToast(
          "success",
          res.removed ? `Файл удалён при откате: ${res.targetPath}` : `Файл восстановлен: ${res.targetPath}`,
        );
      },
    });
  };

  const requestDeleteFileBackup = (b: FileBackupInfo) => {
    setConfirmState({
      title: "Удалить резервную копию файла?",
      confirmLabel: "Удалить копию",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>
            Копия файла <b className="mono">{b.targetPath}</b> от {formatDate(b.createdAt)} будет удалена без возможности восстановления.
          </p>
        </div>
      ),
      action: async () => {
        await api.deleteFileBackup(b.id);
        await reloadAfterChange();
        pushToast("success", "Резервная копия файла удалена");
      },
    });
  };

  // ---- MCP management --------------------------------------------------------
  const openMcpCatalog = async (scope: "global" | "project") => {
    if (scope === "project" && !requireProject()) return;
    try {
      const cat = mcpCatalog ?? (await api.getMcpCatalog());
      setMcpCatalog(cat);
      setMcpEditor({
        mode: "catalog",
        scope,
        originalName: null,
        input: emptyMcpInput(),
        loading: false,
        busy: false,
        error: null,
      });
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const openMcpManual = (scope: "global" | "project") => {
    if (scope === "project" && !requireProject()) return;
    setMcpEditor({
      mode: "form",
      scope,
      originalName: null,
      input: emptyMcpInput(),
      loading: false,
      busy: false,
      error: null,
    });
  };

  const openMcpEdit = async (m: InventoryMcp) => {
    const scope: "global" | "project" = m.scope === "project" ? "project" : "global";
    setMcpEditor({
      mode: "form",
      scope,
      originalName: m.name,
      input: emptyMcpInput(),
      loading: true,
      busy: false,
      error: null,
    });
    try {
      const input = await api.readMcpServer(inventoryProject.trim() || null, scope, m.name);
      setMcpEditor((prev) => (prev ? { ...prev, input, loading: false } : prev));
    } catch (e) {
      setMcpEditor((prev) => (prev ? { ...prev, loading: false, error: String(e) } : prev));
    }
  };

  const configureFromCatalog = async (id: string) => {
    if (!mcpEditor || !mcpCatalog) return;
    const entry = mcpCatalog.servers.find((s) => s.id === id);
    if (!entry) return;
    const scope = mcpEditor.scope;
    const project = inventoryProject.trim() || null;
    const existing = inventory?.mcp.find((m) => m.name === entry.id && m.scope === scope);
    if (existing) {
      try {
        const input = await api.readMcpServer(project, scope, entry.id);
        setMcpEditor({ ...mcpEditor, mode: "form", originalName: entry.id, input, loading: false, error: null });
      } catch (e) {
        setMcpEditor({ ...mcpEditor, error: String(e) });
      }
      return;
    }
    const input: McpServerInput = {
      name: entry.id,
      kind: entry.kind,
      disabled: false,
      codemode: true,
      pool: undefined,
      protocol: undefined,
      command: [...entry.command],
      cwd: undefined,
      url: entry.url,
      oauth: entry.oauth,
      env: entry.env.map((e) => ({ name: e.name, value: `{env:${e.name}}` })),
      headers: [],
    };
    setMcpEditor({ ...mcpEditor, mode: "form", originalName: null, input, loading: false, error: null });
  };

  const configureCatalogInScope = async (id: string, scope: "global" | "project") => {
    if (scope === "project" && !requireProject()) return;
    let cat = mcpCatalog;
    if (!cat) {
      try {
        cat = await api.getMcpCatalog();
        setMcpCatalog(cat);
      } catch (e) {
        pushToast("error", String(e));
        return;
      }
    }
    const entry = cat.servers.find((s) => s.id === id);
    if (!entry) return;
    const project = inventoryProject.trim() || null;
    const existing = (inventory?.mcp ?? []).find((m) => m.name === entry.id && m.scope === scope);
    if (existing) {
      try {
        const input = await api.readMcpServer(project, scope, entry.id);
        setMcpEditor({ mode: "form", scope, originalName: entry.id, input, loading: false, busy: false, error: null });
      } catch (e) {
        pushToast("error", String(e));
      }
      return;
    }
    setMcpEditor({
      mode: "form",
      scope,
      originalName: null,
      input: {
        name: entry.id,
        kind: entry.kind,
        disabled: false,
        codemode: true,
        pool: undefined,
        protocol: undefined,
        command: [...entry.command],
        cwd: undefined,
        url: entry.url,
        oauth: entry.oauth,
        env: entry.env.map((e) => ({ name: e.name, value: `{env:${e.name}}` })),
        headers: [],
      },
      loading: false,
      busy: false,
      error: null,
    });
  };

  const patchMcpInput = (patch: Partial<McpServerInput>) => {
    setMcpEditor((prev) => (prev ? { ...prev, input: { ...prev.input, ...patch } } : prev));
  };

  const patchMcpKv = (field: "env" | "headers", idx: number, key: "name" | "value", value: string) => {
    setMcpEditor((prev) => {
      if (!prev) return prev;
      const list = prev.input[field].map((item, i) => (i === idx ? { ...item, [key]: value } : item));
      return { ...prev, input: { ...prev.input, [field]: list } };
    });
  };

  const addMcpKv = (field: "env" | "headers") => {
    setMcpEditor((prev) =>
      prev
        ? { ...prev, input: { ...prev.input, [field]: [...prev.input[field], { name: "", value: "" }] } }
        : prev,
    );
  };

  const removeMcpKv = (field: "env" | "headers", idx: number) => {
    setMcpEditor((prev) =>
      prev
        ? { ...prev, input: { ...prev.input, [field]: prev.input[field].filter((_, i) => i !== idx) } }
        : prev,
    );
  };

  const saveMcp = async () => {
    if (!mcpEditor || mcpEditor.busy) return;
    setMcpEditor((prev) => (prev ? { ...prev, busy: true, error: null } : prev));
    const project = mcpEditor.scope === "project" ? inventoryProject.trim() || null : null;
    try {
      await api.saveMcpServer({
        project_path: project,
        scope: mcpEditor.scope,
        original_name: mcpEditor.originalName,
        input: mcpEditor.input,
      });
      pushToast("success", `MCP «${mcpEditor.input.name.trim()}» сохранён · резервная копия конфигурации создана`);
      setMcpEditor(null);
      await reloadAfterChange();
      setInventoryNonce((n) => n + 1);
    } catch (e) {
      setMcpEditor((prev) => (prev ? { ...prev, busy: false, error: String(e) } : prev));
    }
  };

  const toggleMcpDisabled = async (m: InventoryMcp) => {
    const scope = m.scope === "project" ? "project" : "global";
    try {
      await api.setMcpDisabled(inventoryProject.trim() || null, scope, m.name, !m.disabled);
      pushToast("success", `MCP «${m.name}» ${m.disabled ? "включён" : "отключён"}`);
      await reloadAfterChange();
      setInventoryNonce((n) => n + 1);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const requestDeleteMcp = (m: InventoryMcp) => {
    const scope = m.scope === "project" ? "project" : "global";
    setConfirmState({
      title: `Удалить MCP-сервер «${m.name}»?`,
      confirmLabel: "Удалить MCP",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>
            Запись <b className="mono">{m.name}</b> будет удалена из <b className="mono">{m.configPath}</b>.
          </p>
          <div className="notice warning">
            <AlertTriangle size={16} />
            <span>Перед изменением создаётся резервная копия opencode.json(c); её можно восстановить на странице «Резервные копии».</span>
          </div>
        </div>
      ),
      action: async () => {
        await api.deleteMcpServer(inventoryProject.trim() || null, scope, m.name);
        await reloadAfterChange();
        setInventoryNonce((n) => n + 1);
        pushToast("success", `MCP «${m.name}» удалён · резервная копия конфигурации сохранена`);
      },
    });
  };

  const refreshMcpCatalogNow = async (silent = false) => {
    try {
      const cat = await api.refreshMcpCatalog();
      setMcpCatalog(cat);
      if (!silent) pushToast("success", `Каталог MCP обновлён: ${cat.servers.length} серверов, подпись подтверждена`);
    } catch (e) {
      if (!silent) pushToast("error", `Не удалось обновить каталог MCP: ${String(e)}`);
    }
  };

  const runMcpDiagnostics = async () => {
    setMcpDiagBusy(true);
    try {
      const output = await api.runMcpDiagnostics(inventoryProject.trim() || null);
      setMcpDiagOutput(output);
    } catch (e) {
      setMcpDiagOutput(String(e));
    } finally {
      setMcpDiagBusy(false);
    }
  };

  // ---- Profiles & local library ----------------------------------------------
  useEffect(() => {
    if (view !== "profiles") return;
    let cancelled = false;
    Promise.all([api.listProfiles(), api.listProfileRuns(), api.listLibrary()])
      .then(([p, r, l]) => {
        if (!cancelled) {
          setProfiles(p);
          setProfileRuns(r);
          setLibraryItems(l);
        }
      })
      .catch((e) => {
        if (!cancelled) pushToast("error", String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [view, profileNonce, pushToast]);

  const refreshProfiles = async () => {
    await reloadAfterChange();
    setProfileNonce((n) => n + 1);
    setInventoryNonce((n) => n + 1);
  };

  const createProfileFromCurrent = async (scope: "global" | "project") => {
    const project = inventoryProject.trim() || null;
    if (scope === "project" && !project) {
      pushToast("info", "Сначала выберите проект в разделе «Проверка» или «Профили»");
      return;
    }
    try {
      const skills = installed
        .filter((v) => v.installed.scope === scope && (scope === "global" || v.installed.project_path === project))
        .map((v) => v.installed.id);
      const agentEntries = (inventory?.agents ?? []).filter((a) => a.origin === "file" && a.scope === scope);
      const agents: ProfileAgent[] = [];
      for (const a of agentEntries) {
        try {
          agents.push({ id: a.id, content: await api.readManagedFile(a.path, project, "agent") });
        } catch {
          // ignore unreadable agent
        }
      }
      let agentsMd = "";
      const sep = inventory?.globalConfigDir.includes("\\") ? "\\" : "/";
      const rulePath = scope === "project" && project ? `${project}${sep}AGENTS.md` : `${inventory?.globalConfigDir ?? ""}${sep}AGENTS.md`;
      try {
        agentsMd = await api.readManagedFile(rulePath, project, "rule");
      } catch {
        agentsMd = "";
      }
      const mcpEntries = (inventory?.mcp ?? []).filter((m) => m.scope === scope);
      const mcp: ProfileMcp[] = [];
      for (const m of mcpEntries) {
        try {
          mcp.push({ name: m.name, input: await api.readMcpServer(project, scope, m.name) });
        } catch {
          // ignore unreadable MCP
        }
      }
      setProfileEditor({
        id: "",
        name: "",
        description: "",
        targetScope: scope,
        skills: Array.from(new Set(skills)),
        agents,
        agentsMd,
        mcp,
        busy: false,
        error: null,
      });
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const saveProfileEditor = async () => {
    if (!profileEditor || profileEditor.busy) return;
    if (!profileEditor.name.trim()) {
      setProfileEditor((p) => (p ? { ...p, error: "Укажите название профиля" } : p));
      return;
    }
    setProfileEditor((p) => (p ? { ...p, busy: true, error: null } : p));
    try {
      const existing = profileEditor.id ? profiles.find((p) => p.id === profileEditor.id) : undefined;
      const profile: Profile = {
        id: profileEditor.id,
        name: profileEditor.name.trim(),
        description: profileEditor.description.trim(),
        targetScope: profileEditor.targetScope,
        skills: profileEditor.skills,
        agents: profileEditor.agents,
        agentsMd: profileEditor.agentsMd.trim() ? profileEditor.agentsMd : undefined,
        mcp: profileEditor.mcp,
        createdAt: existing?.createdAt ?? "",
        updatedAt: existing?.updatedAt ?? "",
      };
      await api.saveProfile(profile);
      setProfileEditor(null);
      await refreshProfiles();
      pushToast("success", `Профиль «${profile.name}» сохранён`);
    } catch (e) {
      setProfileEditor((p) => (p ? { ...p, busy: false, error: String(e) } : p));
    }
  };

  const applyProfileNow = async (profile: Profile) => {
    const project = profile.targetScope === "project" ? inventoryProject.trim() || null : null;
    if (profile.targetScope === "project" && !project) {
      pushToast("info", "Для проектного профиля выберите проект");
      return;
    }
    setProfileApplyBusy(true);
    const errors: string[] = [];
    const beforeFiles = new Set((await api.listFileBackups().catch(() => [])).map((b) => b.id));
    const installedRefs: Array<{ id: string; scope: string; projectPath?: string }> = [];
    const updatedRefs: Array<{ id: string; scope: string; projectPath?: string; backupName: string }> = [];
    for (const a of profile.agents) {
      try {
        const existing = (inventory?.agents ?? []).find(
          (x) => x.id === a.id && x.scope === profile.targetScope && x.origin === "file",
        );
        await api.saveAgentFile({
          project_path: project,
          scope: profile.targetScope,
          existing_path: existing?.path ?? null,
          id: a.id,
          content: a.content,
        });
      } catch (e) {
        errors.push(`Агент ${a.id}: ${String(e)}`);
      }
    }
    if (profile.agentsMd?.trim()) {
      try {
        await api.saveRuleFile({ project_path: project, scope: profile.targetScope, content: profile.agentsMd });
      } catch (e) {
        errors.push(`AGENTS.md: ${String(e)}`);
      }
    }
    for (const m of profile.mcp) {
      try {
        const existing = (inventory?.mcp ?? []).find((x) => x.name === m.name && x.scope === profile.targetScope);
        await api.saveMcpServer({
          project_path: project,
          scope: profile.targetScope,
          original_name: existing ? m.name : null,
          input: m.input,
        });
      } catch (e) {
        errors.push(`MCP ${m.name}: ${String(e)}`);
      }
    }
    for (const id of profile.skills) {
      const entry = uniqueById.get(id);
      if (!entry) {
        errors.push(`Навык ${id}: нет в каталоге`);
        continue;
      }
      const iv = installedById.get(id);
      const sameTarget =
        iv &&
        iv.installed.scope === profile.targetScope &&
        (profile.targetScope === "global" || iv.installed.project_path === project) &&
        iv.installed.manifest_hash === entry.manifest_hash;
      if (sameTarget) continue;
      try {
        const out = await api.installSkill({
          id,
          source_id: entry.source.source_id,
          commit: entry.source.commit,
          scope: profile.targetScope,
          project_path: project,
          accept_warnings: true,
          allow_external: false,
          allow_modified: false,
        });
        const backupName = out.backupDir ? out.backupDir.split(/[\\/]/).filter(Boolean).pop() ?? "" : "";
        if (iv) {
          if (backupName) updatedRefs.push({ id, scope: profile.targetScope, projectPath: project ?? undefined, backupName });
        } else {
          installedRefs.push({ id, scope: profile.targetScope, projectPath: project ?? undefined });
        }
      } catch (e) {
        errors.push(`Навык ${id}: ${String(e)}`);
      }
    }
    const afterFiles = await api.listFileBackups().catch(() => []);
    const newFileBackups = afterFiles.filter((b) => !beforeFiles.has(b.id)).map((b) => b.id);
    try {
      await api.recordProfileRun({
        profileId: profile.id,
        profileName: profile.name,
        fileBackups: newFileBackups,
        installedSkills: installedRefs,
        updatedSkills: updatedRefs,
      });
    } catch (e) {
      errors.push(`История профиля: ${String(e)}`);
    }
    await refreshProfiles();
    pushToast(errors.length ? "info" : "success", errors.length ? `Профиль применён с ошибками: ${errors.length}` : `Профиль «${profile.name}» применён`);
    if (errors.length) pushToast("error", errors.slice(0, 2).join(" · "));
    setProfileApplyBusy(false);
    setProfileApply(null);
  };

  const requestDeleteProfile = (p: Profile) => {
    setConfirmState({
      title: `Удалить профиль «${p.name}»?`,
      confirmLabel: "Удалить профиль",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>Профиль будет удалён. Установленные компоненты и OpenCode не изменятся.</p>
        </div>
      ),
      action: async () => {
        await api.deleteProfile(p.id);
        await refreshProfiles();
        pushToast("success", `Профиль «${p.name}» удалён`);
      },
    });
  };

  const requestRollbackRun = (run: ProfileRun) => {
    setConfirmState({
      title: `Откатить профиль «${run.profileName}»?`,
      confirmLabel: "Откатить",
      danger: true,
      body: (
        <div className="confirm-body">
          <p>Будут возвращены файлы правил, агентов и конфигурации MCP, обновлённые навыки и удалены навыки, установленные этим запуском.</p>
          <div className="notice warning">
            <AlertTriangle size={16} />
            <span>Текущие версии файлов и навыков сначала сохраняются в резервных копиях.</span>
          </div>
        </div>
      ),
      action: async () => {
        await api.rollbackProfileRun(run.id);
        await refreshProfiles();
        pushToast("success", `Профиль «${run.profileName}» откатан`);
      },
    });
  };

  const resetLibraryData = async () => {
    setLibraryItems(await api.listLibrary());
  };

  const importLibraryFolder = async () => {
    const dir = await pickDirectory("Выберите папку навыка с SKILL.md");
    if (!dir) return;
    try {
      const item = await api.importLibraryFolder(dir);
      await resetLibraryData();
      pushToast("success", `Навык «${item.id}» добавлен в библиотеку`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const importInstalledPick = async (view: InstalledView) => {
    try {
      const item = await api.importInstalledToLibrary(
        view.installed.id,
        view.installed.scope,
        view.installed.project_path ?? null,
      );
      setInstalledPickerOpen(false);
      await resetLibraryData();
      pushToast("success", `Навык «${item.id}» сохранён в библиотеку`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const saveLibraryEdit = async () => {
    if (!libraryEdit || libraryEdit.busy) return;
    setLibraryEdit((p) => (p ? { ...p, busy: true, error: null } : p));
    try {
      await api.updateLibraryMeta(
        libraryEdit.id,
        libraryEdit.tags.split(",").map((t) => t.trim()).filter(Boolean),
        libraryEdit.notes,
      );
      setLibraryEdit(null);
      await resetLibraryData();
      pushToast("success", "Заметки и теги сохранены");
    } catch (e) {
      setLibraryEdit((p) => (p ? { ...p, busy: false, error: String(e) } : p));
    }
  };

  const installFromLibrary = async (item: LibraryItem, scope: "global" | "project") => {
    const project = scope === "project" ? inventoryProject.trim() || null : null;
    if (scope === "project" && !project) {
      pushToast("info", "Сначала выберите проект");
      return;
    }
    try {
      await api.installLibrarySkill(item.id, scope, project);
      await reloadAfterChange();
      pushToast("success", `Навык «${item.id}» установлен из библиотеки (${scope === "project" ? "проект" : "глобально"})`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const exportLibrary = async () => {
    try {
      const json = await api.exportLibrary();
      if (!isTauriApp) {
        pushToast("info", "Экспорт библиотеки доступен в настольном приложении");
        return;
      }
      const ok = await saveTextFile("opencode-library.json", json);
      if (ok) pushToast("success", "Библиотека экспортирована");
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const importLibrary = async () => {
    const path = await pickTextFile("Выберите файл библиотеки", ["json"]);
    if (!path) return;
    try {
      const json = await api.readTextFile(path);
      const res = await api.importLibraryBundle(json);
      await resetLibraryData();
      pushToast("success", `Библиотека импортирована: ${res.imported}, пропущено: ${res.skipped}`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const installBridge = async (scope: "global" | "project") => {
    const project = scope === "project" ? inventoryProject.trim() || null : null;
    if (scope === "project" && !project) {
      pushToast("info", "Сначала выберите проект");
      return;
    }
    setBridgeBusy(true);
    try {
      await api.installOpencodeBridge(scope, project);
      await reloadAfterChange();
      setBridgeOpen(false);
      pushToast("success", `Помощник OpenCode установлен (${scope === "project" ? "в проект" : "глобально"}). Начните новую сессию OpenCode.`);
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setBridgeBusy(false);
    }
  };

  const saveProfilesFile = async () => {
    try {
      const json = await api.exportProfiles();
      if (!isTauriApp) {
        pushToast("info", "Экспорт профилей доступен в настольном приложении");
        return;
      }
      const ok = await saveTextFile("opencode-profiles.json", json);
      if (ok) pushToast("success", "Профили экспортированы");
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const importProfilesFile = async () => {
    const path = await pickTextFile("Выберите файл профилей", ["json"]);
    if (!path) return;
    try {
      const json = await api.readTextFile(path);
      const count = await api.importProfiles(json);
      setProfileNonce((n) => n + 1);
      pushToast("success", `Импортировано профилей: ${count}`);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  // ---- Settings & updates ---------------------------------------------------
  const patchSettings = (patch: Partial<Settings>) => {
    setSettings((prev) => (prev ? { ...prev, ...patch } : prev));
  };

  const saveSettingsNow = async () => {
    if (!settings) return;
    try {
      const saved = await api.saveSettings(settings);
      setSettings(saved);
      pushToast("success", "Настройки сохранены");
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const checkAppUpdate = async () => {
    setUpdateBusy(true);
    try {
      const info = await api.checkAppUpdate();
      setAppUpdate(info);
      if (info.available) pushToast("info", `Доступна новая версия ${info.latest}`);
      else pushToast("info", "У вас последняя версия приложения");
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setUpdateBusy(false);
    }
  };

  const runConfirm = async () => {
    if (!confirmState) return;
    setConfirmBusy(true);
    setConfirmProgress(null);
    try {
      await confirmState.action();
      setConfirmState(null);
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setConfirmBusy(false);
      setConfirmProgress(null);
    }
  };

  const closeConfirm = () => {
    if (confirmBusy) return;
    setConfirmState(null);
    setConfirmProgress(null);
  };

  // Lock body scroll while any modal/drawer is open
  useEffect(() => {
    const anyOpen = !!(selectedId || installTarget || uninstallTarget || exportOpen || confirmState || restoreTarget);
    document.body.style.overflow = anyOpen ? "hidden" : "";
    return () => {
      document.body.style.overflow = "";
    };
  }, [selectedId, installTarget, uninstallTarget, exportOpen, confirmState, restoreTarget]);

  if (loading && !catalog) {
    return (
      <div className="splash">
        <div className="splash-mark">OC</div>
        <LoaderCircle className="spin" size={22} />
        <p>Загружаем каталог навыков…</p>
      </div>
    );
  }

  if (!catalog || !appInfo || !settings) {
    return (
      <div className="splash">
        <div className="splash-mark">OC</div>
        <h2>Не удалось запустить приложение</h2>
        <p className="splash-error">{loadError ?? "Неизвестная ошибка"}</p>
        <button className="btn dark" onClick={() => void loadAll()}>
          <RotateCcw size={15} /> Повторить
        </button>
      </div>
    );
  }

  const ocVersion = (appInfo.opencode.version ?? "не найден").replace(/^opencode\s+/i, "");
  const totalUnique = baseEntries.length;
  const selectedVariantKeys = drawerEntry ? entryKey(drawerEntry) : "";
  const drawerInstalled = drawerEntry ? installedById.get(drawerEntry.id) : undefined;
  const drawerIsCurrent = !!drawerInstalled && drawerEntry && drawerInstalled.installed.manifest_hash === drawerEntry.manifest_hash;
  const anyBusy = refreshing || !!sourceBusy || installBusy || uninstallBusy || confirmBusy || restoreBusy;

  return (
    <div className="app-shell">
      {anyBusy && <div className="progress-line" />}
      <header className="topbar">
        <button className="brand" onClick={() => setView("mcp")}>
          <div className="mark">OC</div>
          <div>
            <b>Skills Manager</b>
            <small>OpenCode · каталог навыков</small>
          </div>
        </button>
        <nav className="main">
          <button
            className={view === "mcp" ? "active" : ""}
            title="Каталог и управление MCP-серверами"
            onClick={() => setView("mcp")}
          >
            MCP
          </button>
          <button className={view === "catalog" ? "active" : ""} onClick={() => setView("catalog")}>
            Каталог <span className="n">{formatNumber(totalUnique)}</span>
          </button>
          <button className={view === "list" ? "active" : ""} onClick={() => setView("list")}>
            Список{promptIds.length > 0 && <span className="n alert">{promptIds.length}</span>}
          </button>
          <button className={view === "installed" ? "active" : ""} onClick={() => setView("installed")}>
            Установленные <span className="n">{installed.length}</span>
          </button>
          <button className={view === "updates" ? "active" : ""} onClick={() => setView("updates")}>
            Обновления {updates.length > 0 && <span className="n alert">{updates.length}</span>}
          </button>
          <button className={view === "profiles" ? "active" : ""} onClick={() => setView("profiles")}>
            Профили
          </button>
          <button className={view === "sources" ? "active" : ""} onClick={() => setView("sources")}>
            Источники <span className="n">{builtInSources.length}</span>
          </button>
        </nav>
        <div className="top-right">
          <div className={`status${appInfo.opencode.detected ? "" : " off"}`} title={appInfo.opencode.skillsDir}>
            <i />
            {appInfo.opencode.detected ? `OpenCode ${ocVersion}` : "OpenCode не найден"} · глобально
          </div>
          <button
            className={`icon-btn${view === "check" ? " on" : ""}`}
            title="Проверка, агенты, правила и безопасность"
            aria-label="Проверка и безопасность"
            onClick={() => setView("check")}
          >
            <ListChecks size={16} />
          </button>
          <button
            className={`icon-btn${view === "backups" ? " on" : ""}`}
            title="Резервные копии"
            aria-label="Резервные копии"
            onClick={() => {
              setView("backups");
              if (isTauriApp) void reloadAfterChange().catch(() => undefined);
            }}
          >
            <ArchiveRestore size={16} />
          </button>
          <button
            className={`icon-btn${view === "activity" ? " on" : ""}`}
            title="Журнал действий"
            aria-label="Журнал действий"
            onClick={() => setView("activity")}
          >
            <History size={16} />
          </button>
          <button
            className={`icon-btn${view === "settings" ? " on" : ""}`}
            title="Настройки"
            aria-label="Настройки"
            onClick={() => setView("settings")}
          >
            <SettingsIcon size={16} />
          </button>
        </div>
      </header>

      {!appInfo.opencode.detected && (
        <div className="banner warning">
          <AlertTriangle size={15} />
          <span>
            OpenCode не обнаружен в PATH и стандартных местах установки. Установка навыков всё равно доступна — путь
            можно проверить в настройках.
          </span>
        </div>
      )}

      <div className="wrap">
        {view === "catalog" && (
          <>
            <section className="hero">
              <div>
                <div className="kicker">
                  Каталог <span>· версия {catalog.version}</span>
                </div>
                <h1>
                  Хорошие навыки.
                  <br />
                  <em>Без лишнего шума.</em>
                </h1>
                <p className="lead">
                  Курируемая библиотека Agent Skills для OpenCode: проверяем структуру и безопасность, показываем
                  источник и лицензию, устанавливаем с резервной копией.
                </p>
              </div>
              <div className="hero-side">
                <div className="hero-actions">
                  <button className="btn dark" onClick={() => void refreshCatalog()} disabled={refreshing}>
                    <RefreshCw size={15} className={refreshing ? "spin" : ""} />
                    {refreshing ? "Обновляем…" : "Обновить каталог"}
                  </button>
                  <button className="btn accent" onClick={openExport}>
                    <Sparkles size={15} />
                    Экспорт промпта{promptIds.length > 0 ? ` · ${promptIds.length}` : ""}
                  </button>
                </div>
                <div className="numbers">
                  <div className="num">
                    <b>{formatNumber(catalog.stats.entries)}</b>
                    <span>навыков</span>
                  </div>
                  <div className="num">
                    <b>{formatNumber(catalog.stats.verified)}</b>
                    <span>проверено</span>
                  </div>
                  <div className="num">
                    <b>{formatNumber(catalog.stats.unique_ids)}</b>
                    <span>уникальных ID</span>
                  </div>
                  <div className="num">
                    <b>{formatNumber(builtInSources.length)}</b>
                    <span>источников</span>
                  </div>
                </div>
              </div>
            </section>

            <div className="layout">
              <aside className="cats">
                <h4>Категории</h4>
                <button className={category === "all" ? "active" : ""} onClick={() => setCategory("all")}>
                  <i />
                  Все навыки <span className="n">{formatNumber(categoryCounts.all ?? 0)}</span>
                </button>
                {CATEGORIES.filter((c) => c.id !== "all").map((c) => (
                  <button key={c.id} className={category === c.id ? "active" : ""} onClick={() => setCategory(c.id)}>
                    <i />
                    {c.title} <span className="n">{formatNumber(categoryCounts[c.id] ?? 0)}</span>
                  </button>
                ))}
                <div className="side-note">
                  <b>Совет.</b> Для старта достаточно 4–6 навыков. Начните с набора «Уверенный старт» — остальные
                  добавляйте по мере задач.
                </div>
              </aside>

              <main className="catalog-main">
                <div className="content-head">
                  <div className="search">
                    <Search size={15} />
                    <input
                      value={query}
                      onChange={(e) => setQuery(e.target.value)}
                      placeholder="Найти навык, например «code review» или «презентации»…"
                      aria-label="Поиск навыков"
                    />
                    {query && (
                      <button className="clear-input" onClick={() => setQuery("")} aria-label="Очистить поиск">
                        <X size={14} />
                      </button>
                    )}
                  </div>
                  <div className="filters">
                    {(
                      [
                        ["all", "Все"],
                        ["verified", "Проверенные"],
                        ["scanned", "Скачанные"],
                        ["community", "Сообщество"],
                      ] as const
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        className={trustFilter === id ? "on" : ""}
                        onClick={() => setTrustFilter(id)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <div className="sort-wrap">
                    <select value={sortBy} onChange={(e) => setSortBy(e.target.value as typeof sortBy)} aria-label="Сортировка">
                      <option value="trust">По доверию</option>
                      <option value="stars-desc">Звёзды: больше → меньше</option>
                      <option value="stars-asc">Звёзды: меньше → больше</option>
                      <option value="name">По названию</option>
                      <option value="size">По размеру</option>
                    </select>
                  </div>
                  <div className="sort-wrap">
                    <select
                      className="stars-select"
                      value={starsFilter}
                      onChange={(e) => setStarsFilter(e.target.value as typeof starsFilter)}
                      aria-label="Минимальное число звёзд"
                    >
                      <option value="all">Любые звёзды</option>
                      <option value="100">★ 100+</option>
                      <option value="1000">★ 1 000+</option>
                      <option value="10000">★ 10 000+</option>
                    </select>
                  </div>
                </div>

                {visibleFeatured && (
                  <FeaturedCard
                    entry={visibleFeatured}
                    installed={installedById.get(visibleFeatured.id)}
                    onOpen={() => openDrawer(visibleFeatured)}
                    onInstall={() =>
                      openInstall(visibleFeatured.id, visibleFeatured.source.source_id, visibleFeatured.source.commit)
                    }
                    promptSelected={promptIds.includes(visibleFeatured.id)}
                    onTogglePrompt={() => togglePrompt(visibleFeatured.id)}
                  />
                )}

                <div className="result-line">
                  Найдено: <b>{formatNumber(filtered.length)}</b>
                  {cardList.length > 0 && (
                    <>
                      {" "}
                      · показано {formatNumber(shownCount)}
                    </>
                  )}
                </div>

                {visibleCards.length === 0 && !visibleFeatured ? (
                  <EmptyState
                    icon={<Search size={26} />}
                    title="Ничего не найдено"
                    text="Попробуйте изменить запрос, выбрать другую категорию или снять фильтры доверия и звёзд."
                    action={
                      <button
                        className="btn"
                        onClick={() => {
                          setQuery("");
                          setCategory("all");
                          setTrustFilter("all");
                          setStarsFilter("all");
                        }}
                      >
                        Сбросить фильтры
                      </button>
                    }
                  />
                ) : (
                  <div className="cards">
                    {visibleCards.map((entry) => (
                      <SkillCard
                        key={entryKey(entry)}
                        entry={entry}
                        installed={installedById.get(entry.id)}
                        selected={selectedId === entry.id}
                        promptSelected={promptIds.includes(entry.id)}
                        onOpen={() => openDrawer(entry)}
                        onInstall={() => openInstall(entry.id, entry.source.source_id, entry.source.commit)}
                        onTogglePrompt={() => togglePrompt(entry.id)}
                      />
                    ))}
                  </div>
                )}

                {visibleCount < cardList.length && (
                  <div className="more-row">
                    <button className="more-btn" onClick={() => setVisibleCount((n) => n + 48)}>
                      Показать ещё {formatNumber(cardList.length - visibleCount)} навыков
                    </button>
                  </div>
                )}
              </main>
            </div>
          </>
        )}

        {view === "list" && (
          <section>
            <PageHead
              kicker="Список навыков"
              title="Список навыков для OpenCode"
              lead="Полный русский список навыков с поиском и выбором. Отметьте нужное и установите прямо здесь или сохраните файл OPENCODE_SKILLS.md и передайте его новому OpenCode."
              actions={
                <>
                  <button className="btn" onClick={() => void saveSkillsList("auto")}>
                    <Save size={15} />
                    {selectedEntries.length > 0 ? `Сохранить выбранные (${selectedEntries.length})` : "Сохранить весь список"}
                  </button>
                  <button
                    className="btn accent"
                    onClick={() =>
                      installEntriesBatch(
                        selectedEntries,
                        "Установить выбранные навыки",
                        "Навыки будут установлены глобально в OpenCode. Перед установкой каждого создаётся резервная копия.",
                      )
                    }
                    disabled={!selectedEntries.length}
                  >
                    <Download size={15} /> Установить выбранные{selectedEntries.length ? ` · ${selectedEntries.length}` : ""}
                  </button>
                </>
              }
            />
            <div className="list-toolbar">
              <div className="search">
                <Search size={15} />
                <input
                  value={listQuery}
                  onChange={(e) => setListQuery(e.target.value)}
                  placeholder="Поиск по русскому описанию, ID или источнику…"
                  aria-label="Поиск по списку навыков"
                />
                {listQuery && (
                  <button className="clear-input" onClick={() => setListQuery("")} aria-label="Очистить поиск">
                    <X size={14} />
                  </button>
                )}
              </div>
              <select
                className="list-select"
                value={listCategory}
                onChange={(e) => setListCategory(e.target.value)}
                aria-label="Категория"
              >
                <option value="all">Все категории</option>
                {CATEGORIES.filter((c) => c.id !== "all").map((c) => (
                  <option value={c.id} key={c.id}>
                    {c.title} ({categoryCounts[c.id] ?? 0})
                  </option>
                ))}
              </select>
              <div className="filters">
                {(
                  [
                    ["all", "Все"],
                    ["verified", "Проверенные"],
                    ["scanned", "Скачанные"],
                    ["community", "Сообщество"],
                  ] as const
                ).map(([id, label]) => (
                  <button key={id} className={listTrust === id ? "on" : ""} onClick={() => setListTrust(id)}>
                    {label}
                  </button>
                ))}
              </div>
              <select
                className="list-select stars-select"
                value={listStars}
                onChange={(e) => setListStars(e.target.value as typeof listStars)}
                aria-label="Минимальное число звёзд в списке"
              >
                <option value="all">Любые звёзды</option>
                <option value="100">★ 100+</option>
                <option value="1000">★ 1 000+</option>
                <option value="10000">★ 10 000+</option>
              </select>
              <select
                className="list-select"
                value={listSort}
                onChange={(e) => setListSort(e.target.value as typeof listSort)}
                aria-label="Сортировка списка по звёздам"
              >
                <option value="default">Обычный порядок</option>
                <option value="stars-desc">Звёзды: больше → меньше</option>
                <option value="stars-asc">Звёзды: меньше → больше</option>
              </select>
            </div>
            <div className="list-summary">
              <span>
                Показано <b>{formatNumber(listShown.length)}</b> из <b>{formatNumber(listFiltered.length)}</b> · выбрано{" "}
                <b>{formatNumber(promptIds.length)}</b>
              </span>
              <div className="list-summary-actions">
                <button
                  className="link-btn"
                  onClick={() =>
                    setPromptIds((prev) => Array.from(new Set([...prev, ...listFiltered.map((e) => e.id)])))
                  }
                  disabled={!listFiltered.length}
                >
                  <Check size={13} /> Выбрать все видимые ({formatNumber(listFiltered.length)})
                </button>
                {promptIds.length > 0 && (
                  <button className="link-btn muted-link" onClick={() => setPromptIds([])}>
                    <X size={13} /> Снять выбор
                  </button>
                )}
                <span className="summary-sep" />
                <button
                  className="btn small"
                  onClick={openExport}
                  disabled={!promptIds.length}
                  title="Сформировать промпт и манифест установки для OpenCode"
                >
                  <Sparkles size={14} /> Экспорт промпта
                </button>
                <button className="btn small" onClick={() => void saveSkillsList("all")}>
                  <FileDown size={14} /> Весь список .md
                </button>
              </div>
            </div>

            {listShown.length === 0 ? (
              <EmptyState
                icon={<ListChecks size={26} />}
                title="Ничего не найдено"
                text="Измените запрос, категорию или фильтр доверия."
                action={
                  <button
                    className="btn"
                    onClick={() => {
                      setListQuery("");
                      setListCategory("all");
                      setListTrust("all");
                      setListStars("all");
                    }}
                  >
                    Сбросить фильтры
                  </button>
                }
              />
            ) : (
              <div className="skill-list">
                {listShown.map((entry) => {
                  const checked = promptIds.includes(entry.id);
                  const installedView = installedById.get(entry.id);
                  const isCurrent =
                    !!installedView && installedView.installed.manifest_hash === entry.manifest_hash;
                  const cat = categoryById(entry.category);
                  return (
                    <div
                      className={`list-row${checked ? " selected" : ""}`}
                      key={entry.id}
                      onClick={() => openDrawer(entry)}
                    >
                      <button
                        className={`row-check${checked ? " on" : ""}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          togglePrompt(entry.id);
                        }}
                        aria-label={checked ? `Убрать ${entry.id} из выбора` : `Выбрать ${entry.id}`}
                        title={checked ? "Убрать из выбора" : "Выбрать навык"}
                      >
                        {checked ? <Check size={13} /> : <Plus size={13} />}
                      </button>
                      <div className="list-main">
                        <div className="list-title">
                          <h3>
                            <button
                              type="button"
                              className="title-link"
                              onClick={(e) => {
                                e.stopPropagation();
                                openDrawer(entry);
                              }}
                            >
                              {entry.display_name}
                            </button>
                          </h3>
                          <span className="tag mono">{entry.id}</span>
                          <TrustBadge trust={entry.trust} small />
                          {isCurrent && (
                            <span className="badge neutral small">
                              <Check size={10} /> Установлен
                            </span>
                          )}
                        </div>
                        <p>{entry.summary_ru ?? entry.description}</p>
                        <div className="list-meta">
                          <span style={{ color: cat.color }}>{cat.title}</span>
                          <span>·</span>
                          <span className="mono">{entry.source.repo}</span>
                          <span>·</span>
                          <span>{entry.license ?? entry.source.license}</span>
                          <span>·</span>
                          <span>
                            {entry.files.length} {filesWord(entry.files.length)}
                          </span>
                          <StarsBadge stars={starsOf(entry)} compact />
                        </div>
                      </div>
                      <div className="list-row-action">
                        {isCurrent ? (
                          <span className="installed-mark">
                            <CheckCircle2 size={15} /> Установлен
                          </span>
                        ) : (
                          <button
                            className="btn small accent"
                            onClick={(e) => {
                              e.stopPropagation();
                              openInstall(entry.id, entry.source.source_id, entry.source.commit);
                            }}
                          >
                            <Download size={13} /> Установить
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
            {listVisible < listFiltered.length && (
              <div className="more-row">
                <button className="more-btn" onClick={() => setListVisible((n) => n + 80)}>
                  Показать ещё {formatNumber(listFiltered.length - listVisible)} навыков
                </button>
              </div>
            )}
          </section>
        )}

        {view === "installed" && (
          <section>
            <PageHead
              kicker="Установленные"
              title="В вашем OpenCode"
              lead="Навыки, установленные через Skills Manager. Для каждого хранится источник, коммит и хэши файлов — поэтому обновление и удаление безопасны."
              actions={
                <button className="btn" onClick={() => void reloadAfterChange()}>
                  <RefreshCw size={15} /> Проверить обновления
                </button>
              }
            />
            {installed.length === 0 ? (
              <EmptyState
                icon={<Package size={28} />}
                title="Пока ничего не установлено"
                text="Выберите навыки в каталоге или установите готовый набор — они появятся здесь."
                action={
                  <button className="btn accent" onClick={() => setView("catalog")}>
                    Перейти в каталог <ArrowRight size={15} />
                  </button>
                }
              />
            ) : (
              <div className="installed-list">
                {installed.map((v) => (
                  <InstalledRow
                    key={`${v.installed.id}:${v.installed.scope}:${v.installed.target_dir}`}
                    view={v}
                    primary={uniqueById.get(v.installed.id)}
                    onUpdate={() => startUpdate(v)}
                    onUninstall={() => requestUninstall(v)}
                    onOpenFolder={() => void openFolderSafe(v.installed.target_dir, pushToast)}
                  />
                ))}
              </div>
            )}
          </section>
        )}

        {view === "updates" && (
          <section>
            <PageHead
              kicker="Обновления"
              title="Держите навыки актуальными"
              lead="Мы сравниваем установленные файлы с актуальным каталогом. Обновление всегда создаёт резервную копию, а изменённые вручную файлы не перезаписываются без подтверждения."
              actions={
                <button className="btn accent" onClick={updateAll} disabled={!updates.length}>
                  <Download size={15} /> Обновить всё{updates.length ? ` · ${updates.length}` : ""}
                </button>
              }
            />
            {updates.length === 0 ? (
              <EmptyState
                icon={<CheckCircle2 size={28} />}
                title="Всё актуально"
                text="Установленные навыки совпадают с лучшими версиями в каталоге. Загляните позже — каталог обновляется регулярно."
                action={
                  <button className="btn dark" onClick={() => void refreshCatalog()} disabled={refreshing}>
                    <RefreshCw size={15} className={refreshing ? "spin" : ""} /> Обновить каталог
                  </button>
                }
              />
            ) : (
              <div className="installed-list">
                {updates.map((v) => {
                  const p = uniqueById.get(v.installed.id);
                  return (
                    <div className="installed-card update-card" key={`${v.installed.id}:${v.installed.scope}`}>
                      <div className="c-ico amber">
                        <RefreshCw size={18} />
                      </div>
                      <div className="installed-main">
                        <div className="installed-title">
                          <h3>{v.installed.display_name}</h3>
                          <span className="tag mono">{v.installed.id}</span>
                          {v.modified && (
                            <span className="badge warn">
                              <AlertTriangle size={11} /> Файлы изменены
                            </span>
                          )}
                        </div>
                        <p>{p?.summary_ru ?? v.installed.description}</p>
                        <div className="update-meta mono">
                          <span>{v.installed.source.repo}</span>
                          <span className="commit-old">{v.installed.source.commit.slice(0, 8)}</span>
                          <ArrowRight size={12} />
                          <span className="commit-new">{p?.source.commit.slice(0, 8) ?? "—"}</span>
                          <span>· {v.installed.scope === "project" ? "проект" : "глобально"}</span>
                        </div>
                      </div>
                      <div className="installed-actions">
                        <button className="btn accent small" onClick={() => startUpdate(v)}>
                          <Download size={14} /> Обновить
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        )}

        {view === "profiles" && (
          <section>
            <PageHead
              kicker="Профили и библиотека"
              title="Профили OpenCode и локальная библиотека"
              lead="Профиль сохраняет текущий набор Skills, файловых агентов, AGENTS.md и MCP и применяет его с предпросмотром и откатом. Библиотека хранит проверенные навыки офлайн для установки без интернета."
              actions={
                <>
                  <button className="btn" onClick={() => void pickInventoryProject()}>
                    <FolderOpen size={15} /> {inventoryProject ? "Сменить проект" : "Выбрать проект"}
                  </button>
                  {inventoryProject && (
                    <button className="btn" onClick={() => setInventoryProject("")}>
                      <X size={14} /> Без проекта
                    </button>
                  )}
                </>
              }
            />
            {inventoryProject && (
              <div className="check-project"><FolderOpen size={14} /> Проект: <span className="mono">{inventoryProject}</span></div>
            )}
            <div className="check-tabs filters" role="tablist" aria-label="Профили и библиотека">
              <button role="tab" aria-selected={profileTab === "profiles"} className={profileTab === "profiles" ? "on" : ""} onClick={() => setProfileTab("profiles")}>
                Профили
              </button>
              <button role="tab" aria-selected={profileTab === "library"} className={profileTab === "library" ? "on" : ""} onClick={() => setProfileTab("library")}>
                Библиотека <span className="n">{libraryItems.length}</span>
              </button>
            </div>

            {profileTab === "profiles" && (
              <div role="tabpanel">
                <div className="check-actions">
                  <button className="btn accent small" onClick={() => void createProfileFromCurrent("global")}>
                    <Plus size={14} /> Профиль из текущего (глобально)
                  </button>
                  <button className="btn small" disabled={!inventoryProject.trim()} onClick={() => void createProfileFromCurrent("project")}>
                    <Plus size={14} /> Профиль из текущего (проект)
                  </button>
                  <button className="btn small" onClick={() => void saveProfilesFile()}>
                    <FileDown size={14} /> Экспорт профилей
                  </button>
                  <button className="btn small" onClick={() => void importProfilesFile()}>
                    <FolderOpen size={14} /> Импорт профилей
                  </button>
                </div>
                {profiles.length === 0 ? (
                  <div className="empty-state">
                    <div className="empty-icon"><Layers size={26} /></div>
                    <h3>Пользовательских профилей пока нет</h3>
                    <p>Настройте OpenCode под задачу и нажмите «Профиль из текущего» — приложение сохранит установленные навыки, файловых агентов, AGENTS.md и MCP.</p>
                  </div>
                ) : (
                  <div className="profiles-grid">
                    {profiles.map((p) => (
                      <article className="profile-card" key={p.id}>
                        <div className="profile-top">
                          <div className="c-ico" style={{ background: "var(--violet-soft)", color: "var(--violet)" }}>
                            <Layers size={20} />
                          </div>
                          <div>
                            <h3>{p.name}</h3>
                            <small>{inventoryScopeLabel(p.targetScope)} · {p.skills.length} навыков · {p.agents.length} агентов · {p.mcp.length} MCP</small>
                          </div>
                        </div>
                        <p>{p.description || "Описание не задано"}</p>
                        <div className="chip-list">
                          {p.skills.slice(0, 8).map((id) => <span className="tag" key={id}>{id}</span>)}
                          {p.agents.length > 0 && <span className="tag">Агенты: {p.agents.map((a) => a.id).join(", ")}</span>}
                          {p.agentsMd && <span className="tag">AGENTS.md</span>}
                          {p.mcp.map((m) => <span className="tag" key={m.name}>MCP: {m.name}</span>)}
                        </div>
                        <div className="profile-foot">
                          <button className="btn accent small" onClick={() => setProfileApply(p)}>
                            <Check size={14} /> Применить
                          </button>
                          <button className="btn small" onClick={() => setProfileEditor({ id: p.id, name: p.name, description: p.description, targetScope: p.targetScope === "project" ? "project" : "global", skills: p.skills, agents: p.agents, agentsMd: p.agentsMd ?? "", mcp: p.mcp, busy: false, error: null })}>
                            <SettingsIcon size={14} /> Изменить
                          </button>
                          <button className="btn small" onClick={() => void api.duplicateProfile(p.id).then(() => refreshProfiles()).catch((e) => pushToast("error", String(e)))}>
                            <Copy size={14} /> Копия
                          </button>
                          <button className="btn small danger-ghost" onClick={() => requestDeleteProfile(p)}>
                            <Trash2 size={14} /> Удалить
                          </button>
                        </div>
                      </article>
                    ))}
                  </div>
                )}

                {profileRuns.length > 0 && (
                  <div className="panel profile-runs-panel">
                    <div className="panel-head">
                      <div>
                        <h3>История применения профилей</h3>
                        <p>Откат возвращает файлы и обновлённые навыки и удаляет навыки, установленные этим запуском.</p>
                      </div>
                    </div>
                    <div className="check-list">
                      {profileRuns.map((run) => (
                        <div className="check-item" key={run.id}>
                          <div className="check-item-head">
                            <h4>{run.profileName}</h4>
                            <span className="tag">{formatDate(run.appliedAt)}</span>
                            {run.rolledBack ? <span className="badge neutral small">Откатан</span> : <span className="badge verified small">Применён</span>}
                          </div>
                          <div className="check-meta">
                            <span>файловых копий: {run.fileBackups.length}</span>
                            <span>установлено навыков: {run.installedSkills.length}</span>
                            <span>обновлено навыков: {run.updatedSkills.length}</span>
                          </div>
                          {!run.rolledBack && (
                            <div className="check-item-actions">
                              <button className="btn small danger-ghost" onClick={() => requestRollbackRun(run)}>
                                <RotateCcw size={14} /> Откатить профиль
                              </button>
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                <div className="panel-head" style={{ marginTop: 22 }}>
                  <div>
                    <h3>Встроенные наборы навыков</h3>
                    <p>Готовые стартовые комплекты. Их можно применить сразу или сохранить как пользовательский профиль.</p>
                  </div>
                </div>
                <div className="profiles-grid">
                  {PROFILES.map((p) => {
                    const entries = profileEntries(p);
                    const missing = p.skillIds.filter((id) => !uniqueById.has(id));
                    return (
                      <article className="profile-card" key={p.id}>
                        <div className="profile-top">
                          <div className="c-ico" style={{ background: p.soft, color: p.accent }}>
                            <CategoryIcon name={p.icon} size={20} />
                          </div>
                          <div>
                            <h3>{p.title}</h3>
                            <small>{entries.length} из {p.skillIds.length} навыков доступно в каталоге</small>
                          </div>
                        </div>
                        <p>{p.description}</p>
                        <div className="chip-list">
                          {entries.map((e) => <span className="tag" key={e.id}>{e.id}</span>)}
                          {missing.map((id) => <span className="tag missing" key={id}>{id} · нет в каталоге</span>)}
                        </div>
                        <div className="profile-foot">
                          <button className="btn accent small" onClick={() => installProfile(p)} disabled={!entries.length}>
                            <Download size={14} /> Установить набор
                          </button>
                          <button
                            className="btn small"
                            onClick={() =>
                              setProfileEditor({
                                id: "",
                                name: p.title,
                                description: p.description,
                                targetScope: "global",
                                skills: p.skillIds.filter((id) => uniqueById.has(id)),
                                agents: [],
                                agentsMd: "",
                                mcp: [],
                                busy: false,
                                error: null,
                              })
                            }
                          >
                            <Save size={14} /> Сохранить как профиль
                          </button>
                          <button
                            className="btn small"
                            onClick={() => {
                              setPromptIds((prev) => Array.from(new Set([...prev, ...entries.map((e) => e.id)])));
                              pushToast("success", `Навыки набора «${p.title}» добавлены в промпт`);
                            }}
                            disabled={!entries.length}
                          >
                            <Sparkles size={14} /> В промпт
                          </button>
                        </div>
                      </article>
                    );
                  })}
                </div>
              </div>
            )}

            {profileTab === "library" && (
              <div role="tabpanel">
                <div className="check-actions">
                  <button className="btn accent small" onClick={() => void importLibraryFolder()}>
                    <FolderOpen size={14} /> Импортировать папку навыка
                  </button>
                  <button className="btn small" onClick={() => setInstalledPickerOpen(true)}>
                    <Download size={14} /> Из установленного навыка
                  </button>
                  <button className="btn small" onClick={() => void exportLibrary()}>
                    <FileDown size={14} /> Экспорт библиотеки
                  </button>
                  <button className="btn small" onClick={() => void importLibrary()}>
                    <FolderOpen size={14} /> Импорт библиотеки
                  </button>
                </div>
                <div className="list-toolbar">
                  <div className="search">
                    <Search size={15} />
                    <input value={libraryQuery} onChange={(e) => setLibraryQuery(e.target.value)} placeholder="Поиск по библиотеке: ID, описание, заметки, теги…" aria-label="Поиск по библиотеке" />
                  </div>
                  <select className="list-select" value={libraryCategory} onChange={(e) => setLibraryCategory(e.target.value)} aria-label="Категория библиотеки">
                    <option value="all">Все категории</option>
                    {CATEGORIES.filter((c) => c.id !== "all").map((c) => <option key={c.id} value={c.id}>{c.title}</option>)}
                  </select>
                </div>
                {libraryItems.filter((item) => {
                  if (libraryCategory !== "all" && item.category !== libraryCategory) return false;
                  const q = libraryQuery.trim().toLowerCase();
                  if (!q) return true;
                  return [item.id, item.displayName, item.description, item.source, item.notes, ...item.tags].join(" ").toLowerCase().split(/\s+/).every((part) => part.length === 0 || [item.id, item.displayName, item.description, item.source, item.notes, ...item.tags].join(" ").toLowerCase().includes(part));
                }).length === 0 ? (
                  <div className="empty-state">
                    <div className="empty-icon"><Boxes size={26} /></div>
                    <h3>Библиотека пуста</h3>
                    <p>Импортируйте папку навыка с SKILL.md или сохраните уже установленный навык — он будет доступен офлайн и переносится одним JSON-файлом.</p>
                  </div>
                ) : (
                  <div className="check-list">
                    {libraryItems.filter((item) => {
                      if (libraryCategory !== "all" && item.category !== libraryCategory) return false;
                      const q = libraryQuery.trim().toLowerCase();
                      if (!q) return true;
                      return [item.id, item.displayName, item.description, item.source, item.notes, ...item.tags].join(" ").toLowerCase().split(/\s+/).every((part) => part.length === 0 || [item.id, item.displayName, item.description, item.source, item.notes, ...item.tags].join(" ").toLowerCase().includes(part));
                    }).map((item) => (
                      <article className="check-item" key={item.id}>
                        <div className="check-item-head">
                          <h4>{item.displayName}</h4>
                          <span className="tag mono">{item.id}</span>
                          <span className="tag">{categoryById(item.category).title}</span>
                          {item.scanStatus === "clean" ? <span className="badge verified small">Без замечаний</span> : <span className="badge warn small">Предупреждений: {item.scanWarnings}</span>}
                          <span className="tag">{item.license}</span>
                        </div>
                        <p>{item.description}</p>
                        <div className="check-meta">
                          <span>{item.files.length} файлов · {formatBytes(item.totalSize)}</span>
                          <span>Источник: {item.source}</span>
                          <span>Импортирован: {formatDate(item.importedAt)}</span>
                        </div>
                        {item.tags.length > 0 && <div className="chip-list">{item.tags.map((t) => <span className="tag" key={t}>{t}</span>)}</div>}
                        {item.notes && <p className="mcp-note">{item.notes}</p>}
                        <div className="check-item-actions">
                          <button className="btn accent small" onClick={() => void installFromLibrary(item, "global")}>
                            <Download size={14} /> Установить глобально
                          </button>
                          <button className="btn small" disabled={!inventoryProject.trim()} onClick={() => void installFromLibrary(item, "project")}>
                            <Download size={14} /> В проект
                          </button>
                          <button className="btn small" onClick={() => setLibraryEdit({ id: item.id, tags: item.tags.join(", "), notes: item.notes, busy: false, error: null })}>
                            <FileText size={14} /> Заметки и теги
                          </button>
                          <button
                            className="btn small danger-ghost"
                            onClick={() =>
                              setConfirmState({
                                title: `Удалить «${item.id}» из библиотеки?`,
                                confirmLabel: "Удалить из библиотеки",
                                danger: true,
                                body: (
                                  <div className="confirm-body">
                                    <p>Будут удалены офлайн-копия и заметки. Установленные в OpenCode навыки не изменятся.</p>
                                  </div>
                                ),
                                action: async () => {
                                  await api.deleteLibraryItem(item.id);
                                  await resetLibraryData();
                                  pushToast("success", `Навык «${item.id}» удалён из библиотеки`);
                                },
                              })
                            }
                          >
                            <Trash2 size={14} /> Удалить
                          </button>
                        </div>
                      </article>
                    ))}
                  </div>
                )}
                <p className="hint-line">
                  Библиотека работает офлайн. Импорт папки проверяет SKILL.md, размеры и сканер; архивные файлы и символические ссылки не поддерживаются. Экспорт создаёт один JSON-файл для переноса на другой компьютер.
                </p>
              </div>
            )}
          </section>
        )}

        {view === "sources" && (
          <section>
            <PageHead
              kicker="Источники"
              title="Откуда берутся навыки"
              lead="Каталог собирается из публичных GitHub-репозиториев по закреплённым коммитам. Можно подключить собственный репозиторий — он будет проиндексирован и просканирован локально."
              actions={
                <>
                  <button className="btn" onClick={() => void refreshCustom()} disabled={!!sourceBusy || !customSources.length}>
                    <RefreshCw size={15} className={sourceBusy ? "spin" : ""} /> Обновить свои
                  </button>
                  <button className="btn dark" onClick={() => void refreshCatalog(true)} disabled={refreshing}>
                    <RefreshCw size={15} className={refreshing ? "spin" : ""} /> Обновить каталог
                  </button>
                </>
              }
            />
            <div className="sources-grid">
              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h3>Добавить свой GitHub-репозиторий</h3>
                    <p>Публичный репозиторий с навыками в формате SKILL.md. Ничего не запускается: только чтение, проверка и сканирование.</p>
                  </div>
                </div>
                <div className="form-row">
                  <label>
                    Репозиторий
                    <input
                      className="input mono"
                      placeholder="owner/repo или https://github.com/owner/repo"
                      value={customRepo}
                      onChange={(e) => setCustomRepo(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void addCustomSource();
                      }}
                    />
                  </label>
                  <label className="ref-input">
                    Ветка / тег
                    <input
                      className="input mono"
                      placeholder="HEAD"
                      value={customRef}
                      onChange={(e) => setCustomRef(e.target.value)}
                    />
                  </label>
                  <button className="btn accent" onClick={() => void addCustomSource()} disabled={!!sourceBusy}>
                    {sourceBusy ? <LoaderCircle size={15} className="spin" /> : <Plus size={15} />}
                    Добавить
                  </button>
                </div>
                {sourceBusy && <div className="inline-busy"><LoaderCircle size={14} className="spin" /> {sourceBusy}</div>}
                {customSources.length > 0 && (
                  <div className="custom-sources">
                    {customSources.map((s) => (
                      <div className="custom-source-row" key={s.repo}>
                        <div>
                          <b className="mono">{s.repo}</b>
                          <small>
                            {s.git_ref} · {s.commit.slice(0, 10)} · {s.skill_count} навыков · {s.license} · обновлён{" "}
                            {formatDate(s.updated_at)}
                          </small>
                        </div>
                        <div className="row-actions">
                          <button className="icon-plain" title="Открыть на GitHub" onClick={() => void openExternal(`https://github.com/${s.repo}`)}>
                            <ExternalLink size={15} />
                          </button>
                          <button className="icon-plain danger" title="Удалить источник" onClick={() => removeCustomSource(s.repo)}>
                            <Trash2 size={15} />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h3>Встроенные источники</h3>
                    <p>
                      {builtInSources.length} репозиториев · версия каталога {catalog.version} ·{" "}
                      {formatShortDate(catalog.generated_at)}
                    </p>
                  </div>
                </div>
                <div className="table-scroll">
                  <table className="sources-table">
                    <thead>
                      <tr>
                        <th>Репозиторий</th>
                        <th>Навыков</th>
                        <th>Звёзды</th>
                        <th>Доверие</th>
                        <th>Лицензия</th>
                        <th>Коммит</th>
                        <th />
                      </tr>
                    </thead>
                    <tbody>
                      {builtInSources.map((s) => (
                        <tr key={s.id}>
                          <td className="mono">{s.repo}</td>
                          <td>{s.skill_count}</td>
                          <td className="stars-cell">
                            {s.stars !== undefined ? (
                              <>
                                <Star size={12} aria-hidden="true" /> {formatNumber(s.stars)}
                              </>
                            ) : (
                              "—"
                            )}
                          </td>
                          <td>
                            <TrustBadge trust={s.trust} small />
                          </td>
                          <td>{s.license}</td>
                          <td className="mono muted">{s.commit.slice(0, 8)}</td>
                          <td>
                            <button className="icon-plain" title="Открыть репозиторий" onClick={() => void openExternal(s.url)}>
                              <ExternalLink size={14} />
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          </section>
        )}

        {view === "mcp" && (
          <section>
            <PageHead
              kicker="MCP"
              title="MCP-серверы для OpenCode"
              lead="Каталог известных MCP-серверов со звёздами GitHub и управление mcp.servers в opencode.json(c). Серверы не запускаются при просмотре; секреты хранятся только как ссылки {env:...} или {file:...}."
              actions={
                <>
                  <button className="btn" onClick={() => void refreshMcpCatalogNow()}>
                    <RefreshCw size={15} /> Обновить каталог MCP
                  </button>
                  <button className="btn accent" onClick={() => setBridgeOpen(true)}>
                    <Sparkles size={15} /> Подключить OpenCode
                  </button>
                  <button className="btn" onClick={() => openMcpManual("global")}>
                    <Plus size={15} /> MCP вручную
                  </button>
                  <button className="btn dark" onClick={() => void runMcpDiagnostics()} disabled={mcpDiagBusy}>
                    {mcpDiagBusy ? <LoaderCircle size={15} className="spin" /> : <ShieldCheck size={15} />} Диагностика
                  </button>
                </>
              }
            />
            {mcpDiagOutput && (
              <div className="panel mcp-diag-panel">
                <div className="panel-head">
                  <div>
                    <h3>Диагностика OpenCode CLI</h3>
                    <p>Вывод <code className="mono">opencode mcp list --standalone</code>. Запускается только по кнопке и может подключиться к MCP-серверам.</p>
                  </div>
                  <button className="icon-plain" onClick={() => setMcpDiagOutput(null)} aria-label="Скрыть вывод диагностики">
                    <X size={15} />
                  </button>
                </div>
                <pre className="backup-preview" tabIndex={0} aria-label="Вывод диагностики MCP">{mcpDiagOutput}</pre>
              </div>
            )}
            <div className="check-actions">
              <div className="search mcp-search">
                <Search size={15} />
                <input
                  value={mcpQuery}
                  onChange={(e) => setMcpQuery(e.target.value)}
                  placeholder="Поиск MCP по названию, описанию или репозиторию…"
                  aria-label="Поиск MCP-серверов"
                />
                {mcpQuery && (
                  <button className="clear-input" onClick={() => setMcpQuery("")} aria-label="Очистить поиск MCP">
                    <X size={14} />
                  </button>
                )}
              </div>
              <select
                className="list-select stars-select"
                value={mcpStars}
                onChange={(e) => setMcpStars(e.target.value as typeof mcpStars)}
                aria-label="Минимальное число звёзд MCP"
              >
                <option value="all">Любые звёзды</option>
                <option value="100">★ 100+</option>
                <option value="1000">★ 1 000+</option>
                <option value="10000">★ 10 000+</option>
              </select>
              <select
                className="list-select"
                value={mcpSort}
                onChange={(e) => setMcpSort(e.target.value as typeof mcpSort)}
                aria-label="Сортировка MCP"
              >
                <option value="stars-desc">Звёзды: больше → меньше</option>
                <option value="stars-asc">Звёзды: меньше → больше</option>
                <option value="name">По названию</option>
              </select>
              <div className="filters">
                {MCP_CATEGORIES.map(([id, label]) => (
                  <button key={id} className={mcpCategory === id ? "on" : ""} onClick={() => setMcpCategory(id)}>
                    {label}
                  </button>
                ))}
              </div>
              <div className="filters">
                <button
                  className={mcpScope === "global" ? "on" : ""}
                  onClick={() => setMcpScope("global")}
                  title="Куда добавлять серверы из каталога"
                >
                  Глобально
                </button>
                <button
                  className={mcpScope === "project" ? "on" : ""}
                  disabled={!inventoryProject.trim()}
                  onClick={() => setMcpScope("project")}
                  title={!inventoryProject.trim() ? "Сначала выберите проект" : undefined}
                >
                  В проект
                </button>
              </div>
              <button
                className="btn small"
                onClick={() => void pickInventoryProject()}
              >
                <FolderOpen size={14} /> {inventoryProject ? "Сменить проект" : "Выбрать проект"}
              </button>
            </div>
            {inventoryProject && mcpScope === "project" && (
              <div className="check-project"><FolderOpen size={14} /> Проект: <span className="mono">{inventoryProject}</span></div>
            )}
            <div className="mcp-grid">
              {filteredMcpCatalog.map((s) => (
                  <article className="mcp-card" key={s.id}>
                    <div className="mcp-card-head">
                      <div className="c-ico" style={{ background: "var(--blue-soft)", color: "var(--blue)" }}>
                        <Globe size={18} />
                      </div>
                      <div className="mcp-card-title">
                        <h3>{s.name}</h3>
                        <small className="mono">{s.repo}</small>
                      </div>
                      <StarsBadge stars={s.stars} />
                    </div>
                    <div className="chip-list">
                      <span className="tag">{mcpCategoryLabel(s.category)}</span>
                      <span className="tag">{s.kind === "local" ? "локальный" : "удалённый"}</span>
                      <span className="tag">{s.license}</span>
                    </div>
                    <p>{s.description}</p>
                    {s.notes && <p className="mcp-note">{s.notes}</p>}
                    {s.env.length > 0 && (
                      <div className="mcp-env">
                        {s.env.map((e) => (
                          <span className="tag mono" key={e.name}>{e.name}</span>
                        ))}
                      </div>
                    )}
                    <div className="mcp-card-foot">
                      <button className="link-btn" onClick={() => void openExternal(s.repoUrl)}>
                        <ExternalLink size={13} /> Репозиторий
                      </button>
                      <button className="btn accent small" onClick={() => void configureCatalogInScope(s.id, mcpScope)}>
                        <Plus size={14} /> Настроить
                      </button>
                    </div>
                  </article>
                ))}
            </div>
            {filteredMcpCatalog.length === 0 && (
              <p className="hint-line">Нет MCP-серверов по выбранным фильтрам.</p>
            )}

            <div className="mcp-configured">
              <div className="panel-head">
                <div>
                  <h3>Настроенные MCP-серверы</h3>
                  <p>Из глобального opencode.json(c){inventoryProject ? " и выбранного проекта" : ""}. Изменения сохраняются с резервной копией конфигурации.</p>
                </div>
              </div>
              {inventoryLoading && !inventory ? (
                <div className="inline-busy"><LoaderCircle size={15} className="spin" /> Проверяем конфигурацию…</div>
              ) : !inventory || inventory.mcp.length === 0 ? (
                <div className="empty-state">
                  <div className="empty-icon"><Globe size={26} /></div>
                  <h3>MCP-серверы не настроены</h3>
                  <p>Выберите сервер в каталоге выше или добавьте вручную. Команды не запускаются.</p>
                </div>
              ) : (
                <div className="check-list">
                  {inventory.mcp.map((m, idx) => (
                    <article className="check-item" key={`${m.configPath}:${m.name}:${idx}`}>
                      <div className="check-item-head">
                        <h4>{m.name}</h4>
                        <span className="tag">{m.kind === "local" ? "локальный" : m.kind === "remote" ? "удалённый" : m.kind}</span>
                        <span className="tag">{inventoryScopeLabel(m.scope)}</span>
                        {m.disabled && <span className="badge neutral small">Отключён</span>}
                        {m.legacy && <span className="badge warn small">V1-формат</span>}
                        {m.warnings.length > 0 && (
                          <span className="badge warn small"><AlertTriangle size={10} /> {m.warnings.length} предупрежд.</span>
                        )}
                      </div>
                      {m.command && <div className="check-command mono">{m.command.join(" ")}</div>}
                      {m.url && <div className="check-command mono">{m.url}</div>}
                      <div className="check-meta">
                        <span>oauth: {m.oauth}</span>
                        <span>codemode: {m.codemode ? "вкл" : "выкл"}</span>
                        {m.envNames.length > 0 && <span>env: {m.envNames.join(", ")}</span>}
                        {m.headerNames.length > 0 && <span>заголовки: {m.headerNames.join(", ")}</span>}
                      </div>
                      <div className="check-path mono">{m.configPath}</div>
                      {m.warnings.length > 0 && (
                        <ul className="warning-list">
                          {m.warnings.map((w, wi) => <li key={wi}>{w}</li>)}
                        </ul>
                      )}
                      {m.scope !== "system" && (
                        <div className="check-item-actions">
                          <button className="btn small" onClick={() => void openMcpEdit(m)}>
                            <SettingsIcon size={14} /> Изменить
                          </button>
                          <button className="btn small" onClick={() => void toggleMcpDisabled(m)}>
                            {m.disabled ? <CheckCircle2 size={14} /> : <X size={14} />}
                            {m.disabled ? "Включить" : "Отключить"}
                          </button>
                          <button className="btn small danger-ghost" onClick={() => requestDeleteMcp(m)}>
                            <Trash2 size={14} /> Удалить
                          </button>
                        </div>
                      )}
                    </article>
                  ))}
                </div>
              )}
            </div>
          </section>
        )}

        {view === "backups" && (
          <section>
            <PageHead
              kicker="Резервные копии"
              title="Вернуть навык из резервной копии"
              lead="Перед установкой, обновлением и удалением приложение сохраняет папку навыка. Здесь можно посмотреть содержимое копии, восстановить её глобально или в проект и удалить ненужные копии."
              actions={
                <>
                  <button className="btn" onClick={() => void reloadAfterChange()} disabled={restoreBusy}>
                    <RefreshCw size={15} /> Обновить список
                  </button>
                  <button
                    className="btn dark"
                    onClick={() => void openFolderSafe(appInfo.paths.backupDir, pushToast)}
                  >
                    <FolderOpen size={15} /> Папка копий
                  </button>
                </>
              }
            />
            {backups.length === 0 ? (
              <EmptyState
                icon={<ArchiveRestore size={28} />}
                title="Резервных копий пока нет"
                text="Копия появится автоматически перед заменой или удалением установленного навыка. После первой такой операции она будет доступна здесь."
              />
            ) : (
              <>
                <div className="backup-toolbar">
                  <div className="search backup-search">
                    <Search size={15} />
                    <input
                      aria-label="Поиск по резервным копиям"
                      placeholder="Поиск по навыку, источнику или папке проекта"
                      value={backupQuery}
                      onChange={(e) => setBackupQuery(e.target.value)}
                    />
                    {backupQuery && (
                      <button
                        className="clear-input"
                        aria-label="Очистить поиск"
                        onClick={() => setBackupQuery("")}
                      >
                        <X size={14} />
                      </button>
                    )}
                  </div>
                  <div className="filters" role="group" aria-label="Область резервных копий">
                    <button className={backupScope === "all" ? "on" : ""} onClick={() => setBackupScope("all")}>
                      Все <span className="n">{backups.length}</span>
                    </button>
                    <button
                      className={backupScope === "global" ? "on" : ""}
                      onClick={() => setBackupScope("global")}
                    >
                      Глобальные{" "}
                      <span className="n">{backups.filter((b) => b.scope === "global").length}</span>
                    </button>
                    <button
                      className={backupScope === "project" ? "on" : ""}
                      onClick={() => setBackupScope("project")}
                    >
                      Проекты{" "}
                      <span className="n">{backups.filter((b) => b.scope === "project").length}</span>
                    </button>
                  </div>
                  <span className="backup-total">
                    {filteredBackups.length} из {backups.length} · {formatBytes(backupsTotalBytes)}
                  </span>
                </div>

                {filteredBackups.length === 0 ? (
                  <EmptyState
                    icon={<Search size={28} />}
                    title="Ничего не найдено"
                    text="Измените запрос или выберите другую область резервных копий."
                    action={
                      <button
                        className="btn"
                        onClick={() => {
                          setBackupQuery("");
                          setBackupScope("all");
                        }}
                      >
                        Сбросить фильтры
                      </button>
                    }
                  />
                ) : (
                  <div className="backup-list">
                    {filteredBackups.map((b) => {
                      const expanded = expandedBackup === b.name;
                      const destination =
                        b.scope === "project"
                          ? `${b.projectPath ?? "папка проекта"}\\.opencode\\skills\\${b.id}`
                          : b.scope === "global"
                            ? `${appInfo.paths.globalSkillsDir}\\${b.id}`
                            : "не сохранено в копии — выберите при восстановлении";
                      return (
                        <article className={`backup-card${expanded ? " expanded" : ""}`} key={b.name}>
                          <div className="backup-main">
                            <div className={`backup-ico ${b.scope === "project" ? "project" : "global"}`}>
                              <ArchiveRestore size={18} />
                            </div>
                            <div className="backup-info">
                              <div className="backup-title-row">
                                <h3>{b.id}</h3>
                                <span className={`backup-pill ${b.scope === "project" ? "project" : "global"}`}>
                                  {backupScopeLabel(b)}
                                </span>
                                <span className="backup-reason">{backupReasonLabel(b.reason)}</span>
                              </div>
                              <div className="backup-meta">
                                <span>
                                  <Clock size={12} /> {formatDate(b.createdAt)}
                                </span>
                                <span>
                                  <FileText size={12} /> {b.fileCount} {filesWord(b.fileCount)} ·{" "}
                                  {formatBytes(b.sizeBytes)}
                                </span>
                                {b.source && (
                                  <span className="mono">
                                    <Globe size={12} /> {b.source}
                                  </span>
                                )}
                              </div>
                              <div className="backup-dest mono" title={destination}>
                                Восстановление: {destination}
                              </div>
                            </div>
                            <div className="backup-actions">
                              <button
                                className="btn small"
                                aria-expanded={expanded}
                                aria-controls={`backup-detail-${b.name}`}
                                onClick={() => setExpandedBackup(expanded ? null : b.name)}
                              >
                                {expanded ? "Скрыть" : "Подробнее"}
                                <ChevronDown
                                  size={14}
                                  className={`chevron${expanded ? " open" : ""}`}
                                  aria-hidden="true"
                                />
                              </button>
                              <button className="btn accent small" onClick={() => openRestore(b)}>
                                <RotateCcw size={14} /> Восстановить
                              </button>
                              <button
                                className="icon-plain danger"
                                title="Удалить резервную копию"
                                aria-label={`Удалить резервную копию ${b.id} от ${formatDate(b.createdAt)}`}
                                onClick={() => requestDeleteBackup(b)}
                              >
                                <Trash2 size={15} />
                              </button>
                            </div>
                          </div>
                          {expanded && (
                            <div className="backup-detail" id={`backup-detail-${b.name}`}>
                              <div className="backup-detail-grid">
                                <div>
                                  <h6>Содержимое копии</h6>
                                  <div className="file-list backup-files">
                                    {b.files.length === 0 ? (
                                      <p className="hint-line">В копии нет файлов.</p>
                                    ) : (
                                      b.files.map((f) => (
                                        <div className="file-row" key={f.path}>
                                          <FileText size={13} />
                                          <span className="mono">{f.path}</span>
                                          <small>{formatBytes(f.size)}</small>
                                        </div>
                                      ))
                                    )}
                                  </div>
                                </div>
                                <div>
                                  <h6>Предпросмотр SKILL.md</h6>
                                  {b.preview ? (
                                    <pre className="backup-preview" tabIndex={0} aria-label={`Содержимое SKILL.md из копии ${b.id}`}>
                                      {b.preview}
                                    </pre>
                                  ) : (
                                    <p className="hint-line">Файл SKILL.md в копии отсутствует.</p>
                                  )}
                                </div>
                              </div>
                              <div className="backup-detail-foot">
                                <span className="mono muted">Имя копии: {b.name}</span>
                                {b.projectPath && <span className="mono muted">Проект: {b.projectPath}</span>}
                              </div>
                            </div>
                          )}
                        </article>
                      );
                    })}
                  </div>
                )}
              </>
            )}
            {fileBackups.length > 0 && (
              <div className="panel file-backups-panel">
                <div className="panel-head">
                  <div>
                    <h3>Копии правил и агентов</h3>
                    <p>Создаются перед каждым изменением AGENTS.md или файла агента. Восстановление тоже сохраняет текущую версию.</p>
                  </div>
                </div>
                <div className="check-list">
                  {fileBackups.map((b) => (
                    <div className="check-item" key={b.id}>
                      <div className="check-item-head">
                        <h4 className="check-rule-kind">{fileBackupKindLabel(b.kind)}</h4>
                        <span className="tag">{fileBackupActionLabel(b.action)}</span>
                        <span className="meta">{formatDate(b.createdAt)}</span>
                        {b.sizeBefore !== undefined && <span className="meta">{formatBytes(b.sizeBefore)}</span>}
                      </div>
                      <div className="check-path mono">{b.targetPath}</div>
                      <div className="check-item-actions">
                        <button className="btn small" onClick={() => requestRestoreFileBackup(b)}>
                          <RotateCcw size={14} /> Восстановить
                        </button>
                        <button
                          className="icon-plain danger"
                          title="Удалить резервную копию файла"
                          aria-label={`Удалить резервную копию файла ${b.targetPath}`}
                          onClick={() => requestDeleteFileBackup(b)}
                        >
                          <Trash2 size={15} />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </section>
        )}

        {view === "check" && (
          <section>
            <PageHead
              kicker="Проверка"
              title="Совместимость и безопасность OpenCode"
              lead="Только чтение: приложение показывает, какие Skills, Agents, MCP-серверы и правила видит OpenCode, где есть конфликты и потенциальные риски. Файлы не изменяются, команды MCP не запускаются."
              actions={
                <>
                  <button className="btn" onClick={() => void pickInventoryProject()}>
                    <FolderOpen size={15} /> {inventoryProject ? "Сменить проект" : "Добавить проект"}
                  </button>
                  {inventoryProject && (
                    <button className="btn" onClick={() => setInventoryProject("")}>
                      <X size={14} /> Только глобально
                    </button>
                  )}
                  <button
                    className="btn dark"
                    onClick={() => setInventoryNonce((n) => n + 1)}
                    disabled={inventoryLoading}
                  >
                    <RefreshCw size={15} className={inventoryLoading ? "spin" : ""} /> Проверить снова
                  </button>
                </>
              }
            />
            {inventoryProject && (
              <div className="check-project">
                <FolderOpen size={14} /> Проект: <span className="mono">{inventoryProject}</span>
              </div>
            )}
            {inventoryError && (
              <div className="notice danger" role="alert">
                <AlertTriangle size={16} />
                <span>{inventoryError}</span>
              </div>
            )}
            {inventoryLoading && !inventory ? (
              <div className="inline-busy">
                <LoaderCircle size={15} className="spin" /> Сканируем конфигурацию OpenCode…
              </div>
            ) : inventory ? (
              <>
                <div className="check-stats">
                  <div className="check-stat">
                    <span>Skills</span>
                    <b>{inventory.stats.skills}</b>
                  </div>
                  <div className="check-stat">
                    <span>Agents</span>
                    <b>{inventory.stats.agents}</b>
                  </div>
                  <div className="check-stat">
                    <span>MCP</span>
                    <b>{inventory.stats.mcp}</b>
                  </div>
                  <div className="check-stat">
                    <span>Правила</span>
                    <b>{inventory.stats.rules}</b>
                  </div>
                  <div className={`check-stat${inventory.stats.critical ? " danger" : ""}`}>
                    <span>Критичных</span>
                    <b>{inventory.stats.critical}</b>
                  </div>
                  <div className={`check-stat${inventory.stats.warnings ? " warn" : ""}`}>
                    <span>Предупреждений</span>
                    <b>{inventory.stats.warnings}</b>
                  </div>
                  <div className="check-stat">
                    <span>Информация</span>
                    <b>{inventory.stats.info}</b>
                  </div>
                </div>
                <div className="check-tabs filters" role="tablist" aria-label="Разделы проверки">
                  {(
                    [
                      ["issues", "Проблемы", inventory.stats.critical + inventory.stats.warnings + inventory.stats.info],
                      ["skills", "Skills", inventory.stats.skills],
                      ["agents", "Agents", inventory.stats.agents],
                      ["rules", "Правила", inventory.stats.rules],
                      ["config", "Конфигурация", inventory.configFiles.length],
                      ["env", "Зависимости", 0],
                    ] as Array<[CheckTab, string, number]>
                  ).map(([id, label, count]) => (
                    <button
                      key={id}
                      role="tab"
                      aria-selected={checkTab === id}
                      className={checkTab === id ? "on" : ""}
                      onClick={() => setCheckTab(id)}
                    >
                      {label}
                      {count > 0 && <span className="n"> {count}</span>}
                    </button>
                  ))}
                </div>

                {checkTab === "issues" && (
                  <div className="check-panel" role="tabpanel">
                    {inventory.issues.length === 0 ? (
                      <EmptyState
                        icon={<CheckCircle2 size={28} />}
                        title="Проблем не найдено"
                        text="Проверены конфигурация, Skills, Agents, MCP и правила. Это статическая проверка: она не гарантирует безопасность содержимого компонентов."
                      />
                    ) : (
                      <div className="issue-list">
                        {inventory.issues.map((issue, idx) => (
                          <div className={`issue-row ${issue.severity}`} key={`${issue.code}:${idx}`}>
                            <div className="issue-ico" aria-hidden="true">
                              {issue.severity === "critical" ? (
                                <ShieldAlert size={16} />
                              ) : issue.severity === "warning" ? (
                                <AlertTriangle size={16} />
                              ) : (
                                <Info size={16} />
                              )}
                            </div>
                            <div className="issue-main">
                              <div className="issue-title">
                                <b>
                                  {issue.severity === "critical"
                                    ? "Критическая проблема"
                                    : issue.severity === "warning"
                                      ? "Предупреждение"
                                      : "Информация"}
                                </b>
                                <span className="tag mono">{issue.code}</span>
                              </div>
                              <p>{issue.message}</p>
                              {issue.files.length > 0 && (
                                <div className="issue-files">
                                  {issue.files.map((f) => (
                                    <div className="mono" key={f}>
                                      {f}
                                    </div>
                                  ))}
                                </div>
                              )}
                              {issue.suggestion && <small className="issue-fix">{issue.suggestion}</small>}
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {checkTab === "skills" && (
                  <div className="check-panel" role="tabpanel">
                    {inventory.skills.length === 0 ? (
                      <EmptyState
                        icon={<Package size={28} />}
                        title="Навыки не найдены"
                        text="OpenCode не нашёл Skills в глобальных и проектных путях. Установите навыки или добавьте проект."
                      />
                    ) : (
                      <div className="check-list">
                        {inventory.skills.map((s, idx) => (
                          <article className={`check-item${s.winner ? " active" : ""}`} key={`${s.path}:${idx}`}>
                            <div className="check-item-head">
                              <h4>{s.id}</h4>
                              <span className="tag">{inventoryScopeLabel(s.scope)}</span>
                              <span className="tag">{inventoryOriginLabel(s.origin)}</span>
                              <span className="tag">{s.kind}</span>
                              {s.winner ? (
                                <span className="badge verified small">
                                  <Check size={10} /> Активен
                                </span>
                              ) : (
                                <span className="badge neutral small">Перекрыт</span>
                              )}
                              {!s.autoInvoke && <span className="badge scanned small">Скрыт от модели</span>}
                              {!s.valid && <span className="badge warn small">Ошибка</span>}
                            </div>
                            <p>{s.description || "Описание отсутствует"}</p>
                            <div className="check-path mono">{s.path}</div>
                            {s.error && <div className="check-error">{s.error}</div>}
                          </article>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {checkTab === "agents" && (
                  <div className="check-panel" role="tabpanel">
                    <div className="check-actions">
                      <button className="btn accent small" onClick={() => openAgentCreate("global")}>
                        <Plus size={14} /> Новый глобальный агент
                      </button>
                      <button
                        className="btn small"
                        onClick={() => openAgentCreate("project")}
                        disabled={!inventoryProject.trim()}
                        title={!inventoryProject.trim() ? "Сначала выберите проект" : undefined}
                      >
                        <Plus size={14} /> Агент проекта
                      </button>
                    </div>
                    {inventory.agents.length === 0 ? (
                      <EmptyState
                        icon={<Sparkles size={28} />}
                        title="Пользовательские агенты не найдены"
                        text="В глобальных и проектных каталогах agents/ и opencode.json(c) нет пользовательских агентов."
                      />
                    ) : (
                      <div className="check-list">
                        {inventory.agents.map((a, idx) => (
                          <article className="check-item" key={`${a.path}:${a.id}:${idx}`}>
                            <div className="check-item-head">
                              <h4>{a.id}</h4>
                              <span className="tag">{inventoryScopeLabel(a.scope)}</span>
                              <span className="tag">{inventoryOriginLabel(a.origin)}</span>
                              <span className="tag">режим: {a.mode}</span>
                              {a.builtin && <span className="badge scanned small">Встроенный</span>}
                              {a.legacy && <span className="badge warn small">V1-каталог</span>}
                              {a.disabled && <span className="badge neutral small">Отключён</span>}
                              {a.hidden && <span className="badge neutral small">Скрыт</span>}
                              {!a.valid && <span className="badge warn small">Ошибка</span>}
                            </div>
                            <p>{a.description || "Описание отсутствует"}</p>
                            <div className="check-meta">
                              {a.model && <span className="mono">model: {a.model}</span>}
                              <span>инструкции: {a.hasSystem ? "есть" : "нет"}</span>
                              {a.permissionsCount > 0 && <span>правил доступа: {a.permissionsCount}</span>}
                            </div>
                            <div className="check-path mono">{a.path}</div>
                            {a.error && <div className="check-error">{a.error}</div>}
                            {a.origin === "file" && a.scope !== "system" && (
                              <div className="check-item-actions">
                                <button className="btn small" onClick={() => void openAgentEdit(a.path, a.scope)}>
                                  <FileText size={14} /> Редактировать
                                </button>
                                <button
                                  className="btn small danger-ghost"
                                  onClick={() => requestDeleteManaged(a.path, "agent", `Агент ${a.id}`)}
                                >
                                  <Trash2 size={14} /> Удалить
                                </button>
                              </div>
                            )}
                            {a.origin === "config" && (
                              <div className="check-meta">Агент задан в opencode.json(c) — редактирование в конфигурации пока не поддерживается.</div>
                            )}
                          </article>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {checkTab === "mcp" && (
                  <div className="check-panel" role="tabpanel">
                    <div className="check-actions">
                      <button className="btn accent small" onClick={() => void openMcpCatalog("global")}>
                        <Plus size={14} /> Каталог MCP
                      </button>
                      <button className="btn small" onClick={() => openMcpManual("global")}>
                        <Plus size={14} /> Вручную (глобально)
                      </button>
                      <button
                        className="btn small"
                        onClick={() => openMcpManual("project")}
                        disabled={!inventoryProject.trim()}
                        title={!inventoryProject.trim() ? "Сначала выберите проект" : undefined}
                      >
                        <Plus size={14} /> Вручную (проект)
                      </button>
                      <button className="btn small" onClick={() => void runMcpDiagnostics()} disabled={mcpDiagBusy}>
                        {mcpDiagBusy ? <LoaderCircle size={14} className="spin" /> : <ShieldCheck size={14} />}
                        Диагностика OpenCode
                      </button>
                    </div>
                    {mcpDiagOutput && (
                      <div className="panel mcp-diag-panel">
                        <div className="panel-head">
                          <div>
                            <h3>Диагностика OpenCode CLI</h3>
                            <p>Вывод <code className="mono">opencode mcp list --standalone</code>. Запускается только по кнопке и может подключиться к MCP-серверам.</p>
                          </div>
                          <button className="icon-plain" onClick={() => setMcpDiagOutput(null)} aria-label="Скрыть вывод диагностики">
                            <X size={15} />
                          </button>
                        </div>
                        <pre className="backup-preview" tabIndex={0} aria-label="Вывод диагностики MCP">
                          {mcpDiagOutput}
                        </pre>
                      </div>
                    )}
                    {inventory.mcp.length === 0 ? (
                      <EmptyState
                        icon={<Globe size={28} />}
                        title="MCP-серверы не настроены"
                        text="В глобальной и проектной конфигурации нет записей mcp.servers. Команды не запускались."
                      />
                    ) : (
                      <div className="check-list">
                        {inventory.mcp.map((m, idx) => (
                          <article className="check-item" key={`${m.configPath}:${m.name}:${idx}`}>
                            <div className="check-item-head">
                              <h4>{m.name}</h4>
                              <span className="tag">{m.kind === "local" ? "локальный" : m.kind === "remote" ? "удалённый" : m.kind}</span>
                              <span className="tag">{inventoryScopeLabel(m.scope)}</span>
                              {m.disabled && <span className="badge neutral small">Отключён</span>}
                              {m.legacy && <span className="badge warn small">V1-формат</span>}
                              {m.warnings.length > 0 && (
                                <span className="badge warn small">
                                  <AlertTriangle size={10} /> {m.warnings.length} предупрежд.
                                </span>
                              )}
                            </div>
                            {m.command && (
                              <div className="check-command mono">{m.command.join(" ")}</div>
                            )}
                            {m.url && <div className="check-command mono">{m.url}</div>}
                            <div className="check-meta">
                              <span>oauth: {m.oauth}</span>
                              <span>codemode: {m.codemode ? "вкл" : "выкл"}</span>
                              {m.cwd && <span className="mono">cwd: {m.cwd}</span>}
                              {m.protocol && <span className="mono">protocol: {m.protocol}</span>}
                              {m.pool !== undefined && <span>pool: {m.pool ? "да" : "нет"}</span>}
                              {m.envNames.length > 0 && <span>env: {m.envNames.join(", ")}</span>}
                              {m.headerNames.length > 0 && <span>заголовки: {m.headerNames.join(", ")}</span>}
                            </div>
                            <div className="check-path mono">{m.configPath}</div>
                            {m.warnings.length > 0 && (
                              <ul className="warning-list">
                                {m.warnings.map((w, wi) => (
                                  <li key={wi}>{w}</li>
                                ))}
                              </ul>
                            )}
                            {m.scope !== "system" && (
                              <div className="check-item-actions">
                                <button className="btn small" onClick={() => void openMcpEdit(m)}>
                                  <SettingsIcon size={14} /> Изменить
                                </button>
                                <button className="btn small" onClick={() => void toggleMcpDisabled(m)}>
                                  {m.disabled ? <CheckCircle2 size={14} /> : <X size={14} />}
                                  {m.disabled ? "Включить" : "Отключить"}
                                </button>
                                <button className="btn small danger-ghost" onClick={() => requestDeleteMcp(m)}>
                                  <Trash2 size={14} /> Удалить
                                </button>
                              </div>
                            )}
                          </article>
                        ))}
                      </div>
                    )}
                    <p className="hint-line">
                      Серверы не запускаются при просмотре. Секреты храните только как{" "}
                      <code>{"{env:ИМЯ}"}</code> или <code>{"{file:путь}"}</code>; литеральные секретные значения не
                      записываются. Перед изменением создаётся резервная копия opencode.json(c).
                    </p>
                  </div>
                )}

                {checkTab === "rules" && (
                  <div className="check-panel" role="tabpanel">
                    <div className="check-actions">
                      <button className="btn accent small" onClick={() => void openRuleEdit("global")}>
                        <FileText size={14} /> Глобальный AGENTS.md
                      </button>
                      <button
                        className="btn small"
                        onClick={() => void openRuleEdit("project")}
                        disabled={!inventoryProject.trim()}
                        title={!inventoryProject.trim() ? "Сначала выберите проект" : undefined}
                      >
                        <FileText size={14} /> AGENTS.md проекта
                      </button>
                    </div>
                    {inventory.rules.length === 0 ? (
                      <EmptyState
                        icon={<FileText size={28} />}
                        title="Правила и инструкции не найдены"
                        text="Нет AGENTS.md, CLAUDE.md и записей instructions в конфигурации."
                      />
                    ) : (
                      <div className="check-list">
                        {inventory.rules.map((r, idx) => (
                          <article className="check-item" key={`${r.path}:${idx}`}>
                            <div className="check-item-head">
                              <h4 className="check-rule-kind">
                                {r.kind === "agents_md"
                                  ? "AGENTS.md"
                                  : r.kind === "claude_md"
                                    ? "CLAUDE.md"
                                    : "Инструкция"}
                              </h4>
                              <span className="tag">{inventoryScopeLabel(r.scope)}</span>
                              <span className="tag">{r.source === "auto" ? "автообнаружение" : "из конфигурации"}</span>
                              {r.exists === true && <span className="badge verified small">Файл найден</span>}
                              {r.exists === false && <span className="badge warn small">Файл не найден</span>}
                              {r.exists === undefined && <span className="badge scanned small">Не проверяется</span>}
                              {r.sizeBytes !== undefined && <span className="meta">{formatBytes(r.sizeBytes)}</span>}
                            </div>
                            <div className="check-path mono">{r.path}</div>
                            {r.detail && <div className="check-meta">{r.detail}</div>}
                            {r.kind === "agents_md" && r.source === "auto" && (r.scope === "global" || r.scope === "project") && (
                              <div className="check-item-actions">
                                <button
                                  className="btn small"
                                  onClick={() => void openRuleEdit(r.scope === "project" ? "project" : "global")}
                                >
                                  <FileText size={14} /> Редактировать
                                </button>
                                <button
                                  className="btn small danger-ghost"
                                  onClick={() => requestDeleteManaged(r.path, "rule", "AGENTS.md")}
                                >
                                  <Trash2 size={14} /> Удалить
                                </button>
                              </div>
                            )}
                          </article>
                        ))}
                      </div>
                    )}
                    <p className="hint-line">
                      Управление доступно для AGENTS.md (глобального и проектного). Записи instructions из
                      opencode.json(c) и CLAUDE.md пока показываются только для просмотра. Шаблоны правил доступны в
                      редакторе.
                    </p>
                  </div>
                )}

                {checkTab === "config" && (
                  <div className="check-panel" role="tabpanel">
                    <div className="panel">
                      <div className="panel-head">
                        <div>
                          <h3>Глобальная папка конфигурации</h3>
                          <p className="mono break">{inventory.globalConfigDir}</p>
                        </div>
                      </div>
                      {inventory.configFiles.length === 0 ? (
                        <p className="hint-line">Файлы opencode.json(c) не найдены. OpenCode использует настройки по умолчанию.</p>
                      ) : (
                        <div className="check-list">
                          {inventory.configFiles.map((c) => (
                            <div className="check-item" key={c.path}>
                              <div className="check-item-head">
                                <span className="tag">{inventoryScopeLabel(c.scope)}</span>
                                {c.valid ? (
                                  <span className="badge verified small">
                                    <Check size={10} /> Корректный JSON/JSONC
                                  </span>
                                ) : (
                                  <span className="badge warn small">
                                    <AlertTriangle size={10} /> Ошибка разбора
                                  </span>
                                )}
                              </div>
                              <div className="check-path mono">{c.path}</div>
                              {c.error && <div className="check-error">{c.error}</div>}
                            </div>
                          ))}
                        </div>
                      )}
                      <p className="hint-line">
                        Учитываются глобальный opencode.json(c), проектные opencode.json(c) и .opencode/opencode.json(c),
                        системный %ProgramData%\opencode — только чтение. Приложение не изменяет конфигурацию.
                      </p>
                    </div>
                  </div>
                )}

                {checkTab === "env" && (
                  <div className="check-panel" role="tabpanel">
                    <div className="settings-grid">
                      <div className="panel">
                        <div className="panel-head">
                          <div>
                            <h3>Зависимости установленных Skills</h3>
                            <p>Подсказки из каталога: что может понадобиться для работы навыков.</p>
                          </div>
                        </div>
                        {installedDeps.runtimes.length === 0 && installedDeps.env.length === 0 ? (
                          <p className="hint-line">Установленные навыки не требуют явно указанных программ или переменных окружения.</p>
                        ) : (
                          <div className="kv-list">
                            <div className="kv">
                              <span>Программы и среды</span>
                              <b>{installedDeps.runtimes.length ? installedDeps.runtimes.join(", ") : "—"}</b>
                            </div>
                            <div className="kv">
                              <span>Переменные окружения</span>
                              <b className="mono break">{installedDeps.env.length ? installedDeps.env.join(", ") : "—"}</b>
                            </div>
                          </div>
                        )}
                        <p className="hint-line">
                          Приложение не устанавливает зависимости. Проверка ниже запускает только фиксированный список
                          безопасных команд версии.
                        </p>
                      </div>
                      <div className="panel">
                        <div className="panel-head">
                          <div>
                            <h3>Проверка окружения</h3>
                            <p>Наличие программ в PATH. Ничего не устанавливается и не изменяется.</p>
                          </div>
                          <button className="btn small" onClick={() => void checkToolsNow()} disabled={toolsBusy}>
                            {toolsBusy ? <LoaderCircle size={14} className="spin" /> : <RefreshCw size={14} />} Проверить
                          </button>
                        </div>
                        {tools ? (
                          <div className="tool-list">
                            {tools.map((t) => (
                              <div className="tool-row" key={t.id}>
                                <span className={`tool-dot${t.found ? " ok" : ""}`} aria-hidden="true" />
                                <b>{t.name}</b>
                                <span className="mono">{t.found ? (t.version ?? "найдено") : "не найдено"}</span>
                              </div>
                            ))}
                          </div>
                        ) : (
                          <p className="hint-line">Нажмите «Проверить», чтобы определить наличие Git, Node.js, Python, Rust, Docker, GitHub CLI и OpenCode.</p>
                        )}
                      </div>
                    </div>
                  </div>
                )}
              </>
            ) : !inventoryError ? (
              <div className="inline-busy">
                <LoaderCircle size={15} className="spin" /> Сканируем конфигурацию OpenCode…
              </div>
            ) : null}
          </section>
        )}

        {view === "activity" && (
          <section>
            <PageHead
              kicker="Журнал"
              title="Что происходило в приложении"
              lead="История установок, обновлений, удалений и обновлений каталога. Резервные копии перед изменениями сохраняются в папке данных приложения."
              actions={
                <button className="btn" onClick={() => setView("backups")}>
                  <ArchiveRestore size={15} /> Резервные копии
                  {backups.length > 0 && <span className="n">{backups.length}</span>}
                </button>
              }
            />
            {activity.length === 0 ? (
              <EmptyState
                icon={<History size={28} />}
                title="Журнал пока пуст"
                text="Здесь появятся записи об установке навыков, обновлении каталога и подключении источников."
              />
            ) : (
              <div className="activity-list">
                {activity.map((a, idx) => (
                  <div className="activity-row" key={`${a.time}:${idx}`}>
                    <div className={`activity-ico ${a.kind}`}>
                      {a.kind === "install" ? (
                        <Download size={15} />
                      ) : a.kind === "uninstall" ? (
                        <Trash2 size={15} />
                      ) : a.kind === "catalog" ? (
                        <RefreshCw size={15} />
                      ) : a.kind === "source" ? (
                        <Globe size={15} />
                      ) : a.kind === "restore" ? (
                        <RotateCcw size={15} />
                      ) : a.kind === "backup" ? (
                        <ArchiveRestore size={15} />
                      ) : (
                        <History size={15} />
                      )}
                    </div>
                    <div className="activity-main">
                      <span>{a.message}</span>
                      <small>{formatDate(a.time)}</small>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        )}

        {view === "settings" && (
          <section>
            <PageHead
              kicker="Настройки"
              title="Подключение и поведение"
              lead="Пути определяются автоматически. Здесь можно уточнить адрес каталога, поведение фильтров и проверить обновления приложения."
              actions={
                <button className="btn accent" onClick={() => void saveSettingsNow()}>
                  <Save size={15} /> Сохранить настройки
                </button>
              }
            />
            <div className="settings-grid">
              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h3>OpenCode</h3>
                    <p>Обнаружение и пути установки навыков.</p>
                  </div>
                  <span className={`badge ${appInfo.opencode.detected ? "verified" : "community"}`}>
                    {appInfo.opencode.detected ? <Check size={11} /> : <AlertTriangle size={11} />}
                    {appInfo.opencode.detected ? "Обнаружен" : "Не найден"}
                  </span>
                </div>
                <div className="kv-list">
                  <div className="kv">
                    <span>Версия</span>
                    <b>{appInfo.opencode.version ?? "неизвестно"}</b>
                  </div>
                  <div className="kv">
                    <span>Источник</span>
                    <b>{appInfo.opencode.source === "path" ? "PATH" : appInfo.opencode.source === "desktop" ? "Desktop-приложение" : "не найден"}</b>
                  </div>
                  <div className="kv">
                    <span>Исполняемый файл</span>
                    <b className="mono break">{appInfo.opencode.cliPath ?? "—"}</b>
                  </div>
                </div>
                <div className="path-box">
                  <div>
                    <small>Глобальные навыки</small>
                    <code>{appInfo.paths.globalSkillsDir}</code>
                  </div>
                  <button
                    className="icon-plain"
                    title="Открыть папку"
                    disabled={!appInfo.opencode.skillsDirExists}
                    onClick={() => void openFolderSafe(appInfo.paths.globalSkillsDir, pushToast)}
                  >
                    <FolderOpen size={15} />
                  </button>
                </div>
                <div className="path-box">
                  <div>
                    <small>Конфигурация OpenCode</small>
                    <code>{appInfo.paths.globalConfigDir}</code>
                  </div>
                  <button className="icon-plain" title="Открыть папку" onClick={() => void openFolderSafe(appInfo.paths.globalConfigDir, pushToast)}>
                    <FolderOpen size={15} />
                  </button>
                </div>
                {!appInfo.opencode.skillsDirExists && (
                  <p className="hint-line">
                    Папка <code>skills</code> ещё не создана — она появится автоматически при первой установке.
                  </p>
                )}
              </div>

              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h3>Каталог и обновления</h3>
                    <p>Адрес подписанного каталога и параметры отображения.</p>
                  </div>
                </div>
                <label className="field">
                  URL каталога
                  <input
                    className="input mono"
                    value={settings.catalogBaseUrl}
                    onChange={(e) => patchSettings({ catalogBaseUrl: e.target.value })}
                    placeholder="https://raw.githubusercontent.com/owner/repo/main/catalog-dist"
                  />
                  <small>Кнопка «Обновить каталог» скачивает latest.json, catalog.json и проверяет подпись Ed25519.</small>
                </label>
                <Toggle
                  checked={settings.autoRefreshCatalog}
                  onChange={(v) => patchSettings({ autoRefreshCatalog: v })}
                  label="Автоматически обновлять каталог при запуске"
                  hint="Тихо проверяет обновления в фоне, если указан URL каталога."
                />
                <Toggle
                  checked={settings.showCommunity}
                  onChange={(v) => patchSettings({ showCommunity: v })}
                  label="Показывать навыки уровня «Сообщество»"
                  hint="Автоматически добавленные и пользовательские источники. Установка требует подтверждения."
                />
                <div className="kv-list" style={{ marginTop: 6 }}>
                  <div className="kv">
                    <span>Последняя проверка каталога</span>
                    <b>{settings.lastCatalogCheck ? formatDate(settings.lastCatalogCheck) : "ещё не выполнялась"}</b>
                  </div>
                  <div className="kv">
                    <span>Версия каталога</span>
                    <b className="mono">{catalog.version}</b>
                  </div>
                </div>
              </div>

              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h3>Приложение</h3>
                    <p>Версия, данные и обновления Skills Manager.</p>
                  </div>
                </div>
                <div className="kv-list">
                  <div className="kv">
                    <span>Версия</span>
                    <b>{appInfo.version}</b>
                  </div>
                  <div className="kv">
                    <span>Данные приложения</span>
                    <b className="mono break">{appInfo.paths.dataDir}</b>
                  </div>
                  <div className="kv">
                    <span>Резервные копии</span>
                    <b className="mono break">{appInfo.paths.backupDir}</b>
                  </div>
                </div>
                <div className="button-row">
                  <button className="btn small" onClick={() => void openFolderSafe(appInfo.paths.dataDir, pushToast)}>
                    <FolderOpen size={14} /> Данные приложения
                  </button>
                  <button className="btn small" onClick={() => void openFolderSafe(appInfo.paths.backupDir, pushToast)}>
                    <FolderOpen size={14} /> Папка копий
                  </button>
                  <button className="btn small" onClick={() => setView("backups")}>
                    <ArchiveRestore size={14} /> Менеджер копий
                    {backups.length > 0 && <span className="n">{backups.length}</span>}
                  </button>
                </div>
                <div className="button-row" style={{ marginTop: 10 }}>
                  <button className="btn dark small" onClick={() => void checkAppUpdate()} disabled={updateBusy}>
                    {updateBusy ? <LoaderCircle size={14} className="spin" /> : <RefreshCw size={14} />}
                    Проверить обновления приложения
                  </button>
                  {appUpdate?.available && appUpdate.url && (
                    <button className="btn accent small" onClick={() => void openExternal(appUpdate.url!)}>
                      <Download size={14} /> Скачать {appUpdate.latest}
                    </button>
                  )}
                </div>
                {settings.repo && (
                  <p className="hint-line">
                    Репозиторий проекта:{" "}
                    <button className="link-btn mono" onClick={() => void openExternal(`https://github.com/${settings.repo}`)}>
                      github.com/{settings.repo}
                    </button>
                  </p>
                )}
              </div>

              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h3>Безопасность</h3>
                    <p>Что приложение делает и чего не делает.</p>
                  </div>
                </div>
                <ul className="check-list">
                  <li>
                    <CheckCircle2 size={15} /> Каталог и обновления проверяются по подписи Ed25519 и SHA-256.
                  </li>
                  <li>
                    <CheckCircle2 size={15} /> Никакие скрипты навыков не запускаются при индексации и установке.
                  </li>
                  <li>
                    <CheckCircle2 size={15} /> Перед заменой или удалением создаётся резервная копия.
                  </li>
                  <li>
                    <CheckCircle2 size={15} /> Файлы, изменённые пользователем, не перезаписываются без подтверждения.
                  </li>
                  <li>
                    <Info size={15} /> Навыки — это инструкции для агента. Проверяйте предупреждения сканера перед
                    использованием.
                  </li>
                </ul>
              </div>
            </div>
          </section>
        )}
      </div>

      {/* ---------------- Skill detail drawer ---------------- */}
      {selectedId && drawerEntry && (
        <div className="drawer-overlay" onMouseDown={(e) => e.target === e.currentTarget && closeDrawer()}>
          <aside
            className="drawer"
            role="dialog"
            aria-modal="true"
            aria-label={`Навык ${drawerEntry.display_name}`}
            tabIndex={-1}
            ref={drawerRef}
          >
            <div className="drawer-head">
              <div className="drawer-head-top">
                <TrustBadge trust={drawerEntry.trust} />
                <button className="icon-plain" onClick={closeDrawer} aria-label="Закрыть">
                  <X size={18} />
                </button>
              </div>
              <div className="drawer-title">
                <div className="c-ico" style={{ background: categoryById(drawerEntry.category).soft, color: categoryById(drawerEntry.category).color }}>
                  <CategoryIcon name={categoryById(drawerEntry.category).icon} size={20} />
                </div>
                <div>
                  <h2>{drawerEntry.display_name}</h2>
                  <div className="drawer-sub">
                    <span className="mono">{drawerEntry.id}</span> · {categoryById(drawerEntry.category).title}
                  </div>
                </div>
              </div>
            </div>
            <div className="drawer-body">
              {drawerList.length > 1 && (
                <div className="variants">
                  <div className="section-label">Варианты навыка ({drawerList.length})</div>
                  {drawerList.map((v, i) => (
                    <button
                      key={entryKey(v)}
                      className={`variant-btn${selectedVariantKeys === entryKey(v) ? " on" : ""}`}
                      onClick={() => setDrawerKey(entryKey(v))}
                    >
                      <span>
                        <b>{i === 0 ? "Основной" : `Вариант ${i + 1}`}</b>
                        <small className="mono">
                          {v.source.repo} · {v.source.commit.slice(0, 8)}
                        </small>
                      </span>
                      <TrustBadge trust={v.trust} small />
                    </button>
                  ))}
                </div>
              )}

              <p className="drawer-desc">{drawerEntry.summary_ru ?? drawerEntry.description}</p>
              {drawerEntry.summary_ru && <p className="drawer-original">{drawerEntry.description}</p>}

              <div className="chip-list">
                {drawerEntry.tags.slice(0, 8).map((t) => (
                  <span className="tag" key={t}>
                    {t}
                  </span>
                ))}
              </div>

              <div className="drawer-actions">
                {drawerIsCurrent ? (
                  <button className="btn dark full" disabled>
                    <Check size={15} /> Установлен
                  </button>
                ) : (
                  <button
                    className="btn accent full"
                    onClick={() =>
                      openInstall(drawerEntry.id, drawerEntry.source.source_id, drawerEntry.source.commit, {
                        updateOf: drawerInstalled,
                        scope: drawerInstalled?.installed.scope === "project" ? "project" : "global",
                        projectPath: drawerInstalled?.installed.project_path ?? "",
                      })
                    }
                  >
                    <Download size={15} /> {drawerInstalled ? "Обновить навык" : "Установить навык"}
                  </button>
                )}
                <button
                  className={`btn${promptIds.includes(drawerEntry.id) ? " accent-soft" : ""}`}
                  onClick={() => togglePrompt(drawerEntry.id)}
                  title="Добавить в экспорт промпта"
                >
                  {promptIds.includes(drawerEntry.id) ? <Check size={15} /> : <Plus size={15} />}
                  {promptIds.includes(drawerEntry.id) ? "В промпте" : "В промпт"}
                </button>
              </div>

              {drawerEntry.trust === "community" && (
                <div className="notice warning">
                  <AlertTriangle size={16} />
                  <span>Уровень «Сообщество»: источник добавлен автоматически. Проверьте содержимое перед использованием.</span>
                </div>
              )}
              {drawerEntry.trust === "scanned" && (
                <div className="notice info">
                  <Info size={16} />
                  <span>Навык просканирован автоматически, но не проходил ручную проверку.</span>
                </div>
              )}

              <div className="drawer-section">
                <h6>Проверка</h6>
                <ScanList entry={drawerEntry} />
              </div>

              <div className="drawer-section">
                <h6>Источник</h6>
                <div className="kv">
                  <span>Репозиторий</span>
                  <b className="mono">{drawerEntry.source.repo}</b>
                </div>
                <div className="kv">
                  <span>Коммит</span>
                  <b className="mono">{drawerEntry.source.commit.slice(0, 12)}</b>
                </div>
                <div className="kv">
                  <span>Путь</span>
                  <b className="mono break">{drawerEntry.source.path || "корень репозитория"}</b>
                </div>
                <div className="kv">
                  <span>Лицензия</span>
                  <b>{drawerEntry.license ?? drawerEntry.source.license}</b>
                </div>
                <div className="kv">
                  <span>Звёзды на GitHub</span>
                  <b>
                    {drawerEntry.source.stars !== undefined ? (
                      <StarsBadge stars={drawerEntry.source.stars} compact />
                    ) : (
                      "нет данных"
                    )}
                  </b>
                </div>
                <div className="button-row" style={{ marginTop: 8 }}>
                  <button className="btn small" onClick={() => void openExternal(drawerEntry.source.url)}>
                    <ExternalLink size={14} /> Открыть на GitHub
                  </button>
                  <button
                    className="btn small"
                    onClick={() => void copyText(drawerEntry.source.commit).then((ok) => ok && pushToast("success", "Коммит скопирован"))}
                  >
                    <Copy size={14} /> Коммит
                  </button>
                </div>
              </div>

              <div className="drawer-section">
                <h6>Сведения</h6>
                <div className="kv">
                  <span>Файлов</span>
                  <b>{drawerEntry.files.length}</b>
                </div>
                <div className="kv">
                  <span>Размер</span>
                  <b>{formatBytes(drawerEntry.total_size)}</b>
                </div>
                <div className="kv">
                  <span>Зависимости</span>
                  <b>{drawerEntry.deps.runtimes.length ? drawerEntry.deps.runtimes.join(", ") : "не обнаружены"}</b>
                </div>
                <div className="kv">
                  <span>Переменные окружения</span>
                  <b className="mono break">{drawerEntry.deps.env.length ? drawerEntry.deps.env.join(", ") : "—"}</b>
                </div>
                <div className="kv">
                  <span>ОС</span>
                  <b>{drawerEntry.deps.os.join(" · ")}</b>
                </div>
              </div>

              <div className="drawer-section">
                <h6>Файлы ({drawerEntry.files.length})</h6>
                <div className="file-list">
                  {drawerEntry.files.map((f) => (
                    <div className="file-row" key={f.path}>
                      <FileText size={13} />
                      <span className="mono">{f.path}</span>
                      <small>{formatBytes(f.size)}</small>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </aside>
        </div>
      )}

      {/* ---------------- Install modal ---------------- */}
      {installTarget && (
        <Modal
          title={
            installTarget.updateOf
              ? `Обновить ${installTarget.id}`
              : `Установка ${installTarget.id}`
          }
          subtitle={
            installTarget.updateOf
              ? "Текущая версия будет сохранена в резервной копии перед заменой."
              : "Проверьте план установки и подтвердите действие."
          }
          onClose={() => setInstallTarget(null)}
          busy={installBusy}
          width={620}
          footer={
            <>
              <button className="btn" onClick={() => setInstallTarget(null)} disabled={installBusy}>
                Отмена
              </button>
              <button
                className="btn accent"
                onClick={() => void doInstall()}
                disabled={installBusy || planLoading || !installPlan || (riskNeeded(installPlan) && !confirmRisk)}
              >
                {installBusy ? <LoaderCircle size={15} className="spin" /> : <Download size={15} />}
                {installTarget.updateOf ? "Обновить" : "Установить"}
              </button>
            </>
          }
        >
          <div className="install-modal">
            <div className="scope-block">
              <span className="field-label">Куда установить</span>
              <div className="scope-row">
                <div className="filters">
                  <button
                    className={installScope === "global" ? "on" : ""}
                    onClick={() => setInstallScope("global")}
                    disabled={!!installTarget.updateOf}
                  >
                    Глобально
                  </button>
                  <button
                    className={installScope === "project" ? "on" : ""}
                    onClick={() => setInstallScope("project")}
                    disabled={!!installTarget.updateOf}
                  >
                    В проект
                  </button>
                </div>
                {installScope === "project" && (
                  <button className="btn small" onClick={() => void pickInstallProject()} disabled={!!installTarget.updateOf}>
                    <FolderOpen size={14} /> {installProject ? "Сменить папку" : "Выбрать папку проекта"}
                  </button>
                )}
              </div>
              {installScope === "project" && (
                <div className="project-path mono">{installProject || "Папка проекта не выбрана"}</div>
              )}
            </div>

            {planLoading && (
              <div className="inline-busy">
                <LoaderCircle size={15} className="spin" /> Строим план установки…
              </div>
            )}
            {planError && (
              <div className="notice danger">
                <AlertTriangle size={16} />
                <span>{planError}</span>
              </div>
            )}
            {installPlan && (
              <>
                <div className="plan-box">
                  <div className="kv">
                    <span>Источник</span>
                    <b className="mono">{installPlan.sourceId}</b>
                  </div>
                  <div className="kv">
                    <span>Коммит</span>
                    <b className="mono">{installPlan.commit.slice(0, 12)}</b>
                  </div>
                  <div className="kv">
                    <span>Цель</span>
                    <b className="mono break">{installPlan.targetDir}</b>
                  </div>
                  <div className="kv">
                    <span>Доверие</span>
                    <b>
                      <TrustBadge trust={installPlan.trust} small />
                    </b>
                  </div>
                </div>

                {installPlan.targetExists && installPlan.owned && !installPlan.modified && (
                  <div className="notice info">
                    <RotateCcw size={16} />
                    <span>Навык уже установлен. Текущая версия будет сохранена в резервной копии и заменена.</span>
                  </div>
                )}
                {installPlan.targetExists && !installPlan.owned && (
                  <div className="notice warning">
                    <AlertTriangle size={16} />
                    <span>
                      В целевой папке уже есть навык с таким ID, установленный не через приложение. Он будет сохранён в
                      резервной копии и заменён только после вашего подтверждения.
                    </span>
                  </div>
                )}
                {installPlan.modified && (
                  <div className="notice warning">
                    <AlertTriangle size={16} />
                    <span>
                      Файлы установленного навыка изменены вручную. При продолжении изменения будут сохранены в
                      резервной копии, а навык заменён версией из каталога.
                    </span>
                  </div>
                )}
                {installPlan.conflicts.length > 0 && (
                  <div className="notice warning">
                    <AlertTriangle size={16} />
                    <span>
                      Обнаружен тот же ID в другом месте, которое сканирует OpenCode:
                      <span className="mono block-list">{installPlan.conflicts.join("\n")}</span>
                      Возможен конфликт приоритетов. Продолжайте, только если понимаете последствия.
                    </span>
                  </div>
                )}
                {installPlan.warnings.length > 0 && (
                  <div className="notice warning">
                    <AlertTriangle size={16} />
                    <div>
                      <b>Сканер нашёл {installPlan.warnings.length} предупреждени(й):</b>
                      <ul className="warning-list">
                        {installPlan.warnings.slice(0, 6).map((w, i) => (
                          <li key={i}>
                            {w.message}
                            {w.file ? ` — ${w.file}${w.line ? `:${w.line}` : ""}` : ""}
                          </li>
                        ))}
                        {installPlan.warnings.length > 6 && <li>…и ещё {installPlan.warnings.length - 6}</li>}
                      </ul>
                    </div>
                  </div>
                )}
                {riskNeeded(installPlan) && (
                  <label className="check-confirm">
                    <input type="checkbox" checked={confirmRisk} onChange={(e) => setConfirmRisk(e.target.checked)} />
                    <span>Я ознакомился с предупреждениями и подтверждаю установку</span>
                  </label>
                )}
                {installError && (
                  <div className="notice danger">
                    <AlertTriangle size={16} />
                    <span>{installError}</span>
                  </div>
                )}
              </>
            )}
          </div>
        </Modal>
      )}

      {/* ---------------- Uninstall modal ---------------- */}
      {uninstallTarget && (
        <Modal
          title={`Удалить ${uninstallTarget.installed.id}?`}
          subtitle="Перед удалением папка навыка будет перемещена в резервные копии."
          onClose={() => setUninstallTarget(null)}
          busy={uninstallBusy}
          width={520}
          footer={
            <>
              <button className="btn" onClick={() => setUninstallTarget(null)} disabled={uninstallBusy}>
                Отмена
              </button>
              <button
                className="btn danger"
                onClick={() => void doUninstall()}
                disabled={uninstallBusy || (uninstallTarget.modified && !uninstallForce)}
              >
                {uninstallBusy ? <LoaderCircle size={15} className="spin" /> : <Trash2 size={15} />}
                Удалить
              </button>
            </>
          }
        >
          <div className="confirm-body">
            <p>
              Навык <b>{uninstallTarget.installed.id}</b> будет удалён из{" "}
              {uninstallTarget.installed.scope === "project" ? "проекта" : "глобальной папки навыков"}.
            </p>
            <div className="plan-box">
              <div className="kv">
                <span>Папка</span>
                <b className="mono break">{uninstallTarget.installed.target_dir}</b>
              </div>
              <div className="kv">
                <span>Источник</span>
                <b className="mono">{uninstallTarget.installed.source.repo}</b>
              </div>
            </div>
            {uninstallTarget.modified && (
              <>
                <div className="notice warning">
                  <AlertTriangle size={16} />
                  <span>Файлы навыка изменены вручную. Подтвердите, что их можно убрать из OpenCode — копия сохранится в резервных копиях.</span>
                </div>
                <label className="check-confirm">
                  <input type="checkbox" checked={uninstallForce} onChange={(e) => setUninstallForce(e.target.checked)} />
                  <span>Удалить, несмотря на ручные изменения</span>
                </label>
              </>
            )}
          </div>
        </Modal>
      )}

      {/* ---------------- Export prompt modal ---------------- */}
      {exportOpen && (
        <Modal
          title="Экспорт промпта для OpenCode"
          subtitle={`${promptIds.length} навык(ов) · промпт, манифест и PowerShell-скрипт для самостоятельной установки`}
          onClose={() => setExportOpen(false)}
          width={800}
          footer={
            <>
              <button className="btn" onClick={() => setExportOpen(false)}>
                Закрыть
              </button>
              <button className="btn" onClick={() => void copyExport()} disabled={!exportBundle}>
                {copiedTab === exportTab ? <Check size={15} /> : <Copy size={15} />}
                {copiedTab === exportTab ? "Скопировано" : "Копировать"}
              </button>
              <button className="btn dark" onClick={() => void saveExport()} disabled={!exportBundle}>
                <Save size={15} /> Сохранить {exportContent().filename}
              </button>
            </>
          }
        >
          <div className="export-modal">
            <div className="scope-row">
              <div className="filters">
                <button className={exportScope === "global" ? "on" : ""} onClick={() => setExportScope("global")}>
                  Глобально
                </button>
                <button className={exportScope === "project" ? "on" : ""} onClick={() => setExportScope("project")}>
                  В проект
                </button>
              </div>
              {exportScope === "project" && (
                <button className="btn small" onClick={() => void pickExportProject()}>
                  <FolderOpen size={14} /> {exportProject ? "Сменить папку" : "Выбрать папку проекта"}
                </button>
              )}
              {exportScope === "project" && <span className="mono muted small-path">{exportProject || "папка не выбрана"}</span>}
            </div>
            <div className="chips-row">
              {promptIds.map((id) => (
                <span className="tag selected-tag" key={id}>
                  {id}
                  <button onClick={() => togglePrompt(id)} aria-label={`Убрать ${id}`}>
                    <X size={11} />
                  </button>
                </span>
              ))}
            </div>
            <div className="tabs">
              {(
                [
                  ["prompt", "Промпт", "open-code-install-prompt.md"],
                  ["manifest", "Манифест", "manifest.json"],
                  ["powershell", "PowerShell", "install.ps1"],
                ] as const
              ).map(([id, label]) => (
                <button key={id} className={exportTab === id ? "on" : ""} onClick={() => setExportTab(id)}>
                  {label}
                </button>
              ))}
              <span className="tabs-info">
                {exportBundle ? `${exportBundle.skill_count} навык(ов) · цель: ${exportBundle.target}` : "—"}
              </span>
            </div>
            {exportScope === "project" && !exportProject.trim() ? (
              <div className="notice info">
                <Info size={16} />
                <span>Выберите папку проекта, чтобы сформировать манифест с правильным целевым путём.</span>
              </div>
            ) : exportLoading ? (
              <div className="inline-busy">
                <LoaderCircle size={15} className="spin" /> Формируем манифест…
              </div>
            ) : exportError ? (
              <div className="notice danger">
                <AlertTriangle size={16} />
                <span>{exportError}</span>
              </div>
            ) : exportBundle ? (
              <pre className="code-preview">{exportContent().text}</pre>
            ) : null}
            <p className="hint-line">
              Промпт требует сначала показать план, скачивать только файлы из манифеста, проверять SHA-256 и ничего не
              запускать. PowerShell-скрипт делает то же самое без участия LLM.
            </p>
          </div>
        </Modal>
      )}

      {/* ---------------- Restore backup modal ---------------- */}
      {restoreTarget && (
        <Modal
          title={`Восстановить ${restoreTarget.id}`}
          subtitle="Файлы навыка будут заменены содержимым резервной копии. Текущая версия, если она есть, сначала сохранится в резервных копиях."
          onClose={() => setRestoreTarget(null)}
          busy={restoreBusy}
          width={620}
          footer={
            <>
              <button className="btn" onClick={() => setRestoreTarget(null)} disabled={restoreBusy}>
                Отмена
              </button>
              <button
                className="btn accent"
                onClick={() => void doRestore()}
                disabled={restoreBusy || (restoreScope === "project" && !restoreProject.trim())}
              >
                {restoreBusy ? <LoaderCircle size={15} className="spin" /> : <RotateCcw size={15} />}
                Восстановить
              </button>
            </>
          }
        >
          <div className="confirm-body restore-modal">
            <div className="plan-box">
              <div className="kv">
                <span>Навык</span>
                <b className="mono">{restoreTarget.id}</b>
              </div>
              <div className="kv">
                <span>Копия создана</span>
                <b>
                  {formatDate(restoreTarget.createdAt)} · {backupReasonLabel(restoreTarget.reason)}
                </b>
              </div>
              <div className="kv">
                <span>Содержимое</span>
                <b>
                  {restoreTarget.fileCount} {filesWord(restoreTarget.fileCount)} ·{" "}
                  {formatBytes(restoreTarget.sizeBytes)}
                </b>
              </div>
              {restoreTarget.source && (
                <div className="kv">
                  <span>Источник копии</span>
                  <b className="mono">{restoreTarget.source}</b>
                </div>
              )}
            </div>

            <div className="scope-block">
              <span className="field-label">Куда восстановить</span>
              <div className="scope-row">
                <div className="filters">
                  <button className={restoreScope === "global" ? "on" : ""} onClick={() => setRestoreScope("global")}>
                    Глобально
                  </button>
                  <button className={restoreScope === "project" ? "on" : ""} onClick={() => setRestoreScope("project")}>
                    В проект
                  </button>
                </div>
                {restoreScope === "project" && (
                  <button className="btn small" onClick={() => void pickRestoreProject()}>
                    <FolderOpen size={14} /> {restoreProject ? "Сменить папку" : "Выбрать папку проекта"}
                  </button>
                )}
              </div>
              {restoreScope === "project" && (
                <div className="project-path mono">{restoreProject || "Папка проекта не выбрана"}</div>
              )}
              {restoreScope === "global" ? (
                <p className="hint-line">
                  Навык будет восстановлен в <code>{appInfo.paths.globalSkillsDir}</code>.
                </p>
              ) : restoreProject.trim() ? (
                <p className="hint-line">
                  Навык будет восстановлен в{" "}
                  <code>{restoreProject.trim()}\.opencode\skills\{restoreTarget.id}</code>.
                </p>
              ) : null}
            </div>

            {restoreTarget.preview && (
              <details className="restore-preview">
                <summary>Посмотреть содержимое SKILL.md из копии</summary>
                <pre className="backup-preview" tabIndex={0} aria-label={`Содержимое SKILL.md из копии ${restoreTarget.id}`}>
                  {restoreTarget.preview}
                </pre>
              </details>
            )}

            {restoreError && (
              <div className="notice danger" role="alert">
                <AlertTriangle size={16} />
                <span>{restoreError}</span>
              </div>
            )}

            <p className="hint-line">
              Исходная резервная копия останется на месте. Если по этому пути уже установлен навык, его текущая
              версия также будет сохранена в резервных копиях.
            </p>
          </div>
        </Modal>
      )}

      {/* ---------------- MCP catalog / editor modal ---------------- */}
      {mcpEditor && (
        <Modal
          title={mcpEditor.mode === "catalog" ? "Каталог MCP-серверов" : mcpEditor.originalName ? `MCP: ${mcpEditor.originalName}` : "Новый MCP-сервер"}
          subtitle={
            mcpEditor.mode === "catalog"
              ? "Известные MCP-серверы с репозиторием, лицензией и числом звёзд. Настройка создаёт запись mcp.servers с резервной копией."
              : "Изменяется только раздел mcp.servers в opencode.json(c); резервная копия создаётся автоматически."
          }
          onClose={() => {
            if (!mcpEditor.busy) setMcpEditor(null);
          }}
          busy={mcpEditor.busy}
          width={880}
          footer={
            mcpEditor.mode === "catalog" ? (
              <button className="btn" onClick={() => setMcpEditor(null)}>
                Закрыть
              </button>
            ) : (
              <>
                <button className="btn" onClick={() => setMcpEditor(null)} disabled={mcpEditor.busy}>
                  Отмена
                </button>
                <button className="btn accent" onClick={() => void saveMcp()} disabled={mcpEditor.loading || mcpEditor.busy}>
                  {mcpEditor.busy ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />}
                  Сохранить MCP
                </button>
              </>
            )
          }
        >
          <div className="editor-modal mcp-editor">
            {mcpEditor.mode === "catalog" ? (
              <>
                <div className="scope-row">
                  <span className="field-label">Куда добавить</span>
                  <div className="filters">
                    <button
                      className={mcpEditor.scope === "global" ? "on" : ""}
                      onClick={() => setMcpEditor((prev) => (prev ? { ...prev, scope: "global" } : prev))}
                    >
                      Глобально
                    </button>
                    <button
                      className={mcpEditor.scope === "project" ? "on" : ""}
                      disabled={!inventoryProject.trim()}
                      onClick={() => setMcpEditor((prev) => (prev ? { ...prev, scope: "project" } : prev))}
                    >
                      В проект
                    </button>
                  </div>
                  {mcpEditor.scope === "project" && <span className="mono muted small-path">{inventoryProject}</span>}
                </div>
                {mcpEditor.error && (
                  <div className="notice danger" role="alert">
                    <AlertTriangle size={16} />
                    <span>{mcpEditor.error}</span>
                  </div>
                )}
                <div className="check-list">
                  {(mcpCatalog?.servers ?? []).map((s) => (
                    <article className="check-item" key={s.id}>
                      <div className="check-item-head">
                        <h4>{s.name}</h4>
                        <span className="tag">{s.kind === "local" ? "локальный" : "удалённый"}</span>
                        <StarsBadge stars={s.stars} compact />
                        <span className="tag">{s.license}</span>
                      </div>
                      <p>{s.description}</p>
                      <div className="check-meta">
                        <span className="mono">{s.repo}</span>
                        {s.env.map((e) => (
                          <span key={e.name} className="tag mono">
                            {e.name}
                          </span>
                        ))}
                      </div>
                      {s.notes && <div className="check-meta">{s.notes}</div>}
                      <div className="check-item-actions">
                        <button className="btn small" onClick={() => void openExternal(s.repoUrl)}>
                          <ExternalLink size={14} /> Репозиторий
                        </button>
                        <button className="btn accent small" onClick={() => void configureFromCatalog(s.id)}>
                          <Plus size={14} /> Настроить
                        </button>
                      </div>
                    </article>
                  ))}
                </div>
              </>
            ) : mcpEditor.loading ? (
              <div className="inline-busy">
                <LoaderCircle size={15} className="spin" /> Читаем MCP-сервер из конфигурации…
              </div>
            ) : (
              <>
                {mcpEditor.error && (
                  <div className="notice danger" role="alert">
                    <AlertTriangle size={16} />
                    <span>{mcpEditor.error}</span>
                  </div>
                )}
                <div className="mcp-form-grid">
                  <label className="field">
                    Имя сервера
                    <input
                      className="input mono"
                      value={mcpEditor.input.name}
                      onChange={(e) => patchMcpInput({ name: e.target.value })}
                      placeholder="context7"
                    />
                  </label>
                  <div className="field">
                    <span className="field-label">Тип подключения</span>
                    <div className="filters">
                      <button
                        className={mcpEditor.input.kind === "local" ? "on" : ""}
                        onClick={() => patchMcpInput({ kind: "local" })}
                      >
                        Локальный (stdio)
                      </button>
                      <button
                        className={mcpEditor.input.kind === "remote" ? "on" : ""}
                        onClick={() =>
                          patchMcpInput({
                            kind: "remote",
                            oauth: mcpEditor.input.oauth,
                          })
                        }
                      >
                        Удалённый (HTTP)
                      </button>
                    </div>
                  </div>
                </div>
                {mcpEditor.input.kind === "local" ? (
                  <>
                    <label className="field">
                      Команда и аргументы (по одному в строке)
                      <textarea
                        className="input mono mcp-small-textarea"
                        rows={4}
                        value={mcpEditor.input.command.join("\n")}
                        onChange={(e) => patchMcpInput({ command: e.target.value.split("\n") })}
                        placeholder={"npx\n-y\n@playwright/mcp@latest"}
                      />
                    </label>
                    <label className="field">
                      Рабочая папка (cwd, необязательно)
                      <input
                        className="input mono"
                        value={mcpEditor.input.cwd ?? ""}
                        onChange={(e) => patchMcpInput({ cwd: e.target.value })}
                        placeholder="."
                      />
                    </label>
                    <div className="kv-editor">
                      <div className="kv-editor-head">
                        <span className="field-label">Переменные окружения</span>
                        <button className="btn small" type="button" onClick={() => addMcpKv("env")}>
                          <Plus size={13} /> Добавить
                        </button>
                      </div>
                      {mcpEditor.input.env.map((kv, i) => (
                        <div className="kv-row" key={i}>
                          <input
                            className="input mono"
                            placeholder="API_KEY"
                            aria-label={`Имя переменной ${i + 1}`}
                            value={kv.name}
                            onChange={(e) => patchMcpKv("env", i, "name", e.target.value)}
                          />
                          <input
                            className="input mono"
                            placeholder="{env:API_KEY}"
                            aria-label={`Значение переменной ${i + 1}`}
                            value={kv.value}
                            onChange={(e) => patchMcpKv("env", i, "value", e.target.value)}
                          />
                          <button
                            className="icon-plain danger"
                            type="button"
                            aria-label={`Удалить переменную ${i + 1}`}
                            onClick={() => removeMcpKv("env", i)}
                          >
                            <Trash2 size={14} />
                          </button>
                        </div>
                      ))}
                      {mcpEditor.input.env.length === 0 && <p className="hint-line">Переменные окружения не заданы.</p>}
                    </div>
                  </>
                ) : (
                  <>
                    <label className="field">
                      URL сервера (Streamable HTTP)
                      <input
                        className="input mono"
                        value={mcpEditor.input.url ?? ""}
                        onChange={(e) => patchMcpInput({ url: e.target.value })}
                        placeholder="https://mcp.example.com/mcp"
                      />
                    </label>
                    <label className="check-inline">
                      <input
                        type="checkbox"
                        checked={mcpEditor.input.oauth}
                        onChange={(e) => patchMcpInput({ oauth: e.target.checked })}
                      />
                      <span>Использовать OAuth (по умолчанию для удалённых серверов). Снимите флажок для API-ключа в заголовке.</span>
                    </label>
                    <div className="kv-editor">
                      <div className="kv-editor-head">
                        <span className="field-label">HTTP-заголовки</span>
                        <button className="btn small" type="button" onClick={() => addMcpKv("headers")}>
                          <Plus size={13} /> Добавить
                        </button>
                      </div>
                      {mcpEditor.input.headers.map((kv, i) => (
                        <div className="kv-row" key={i}>
                          <input
                            className="input mono"
                            placeholder="Authorization"
                            aria-label={`Имя заголовка ${i + 1}`}
                            value={kv.name}
                            onChange={(e) => patchMcpKv("headers", i, "name", e.target.value)}
                          />
                          <input
                            className="input mono"
                            placeholder="Bearer {env:TOKEN}"
                            aria-label={`Значение заголовка ${i + 1}`}
                            value={kv.value}
                            onChange={(e) => patchMcpKv("headers", i, "value", e.target.value)}
                          />
                          <button
                            className="icon-plain danger"
                            type="button"
                            aria-label={`Удалить заголовок ${i + 1}`}
                            onClick={() => removeMcpKv("headers", i)}
                          >
                            <Trash2 size={14} />
                          </button>
                        </div>
                      ))}
                      {mcpEditor.input.headers.length === 0 && <p className="hint-line">Заголовки не заданы.</p>}
                    </div>
                  </>
                )}
                <div className="mcp-flags">
                  <label className="check-inline">
                    <input
                      type="checkbox"
                      checked={!mcpEditor.input.disabled}
                      onChange={(e) => patchMcpInput({ disabled: !e.target.checked })}
                    />
                    <span>Сервер включён (не disabled)</span>
                  </label>
                  <label className="check-inline">
                    <input
                      type="checkbox"
                      checked={mcpEditor.input.codemode}
                      onChange={(e) => patchMcpInput({ codemode: e.target.checked })}
                    />
                    <span>Code Mode</span>
                  </label>
                </div>
                <details className="restore-preview">
                  <summary>Предпросмотр JSON, который будет записан</summary>
                  <pre className="backup-preview" tabIndex={0} aria-label="Предпросмотр MCP-сервера">
                    {mcpInputPreview(mcpEditor.input)}
                  </pre>
                </details>
                <p className="hint-line">
                  Область: {mcpEditor.scope === "project" ? `проект ${inventoryProject}` : "глобально"} ·{" "}
                  <code>opencode.json(c)</code>. Секретные значения указывайте только как{" "}
                  <code>{"{env:ИМЯ}"}</code> или <code>{"{file:путь}"}</code>; литеральные секреты отклоняются.
                </p>
              </>
            )}
          </div>
        </Modal>
      )}

      {/* ---------------- Agent / rule editor modal ---------------- */}
      {editor && (
        <Modal
          title={editor.title}
          subtitle={
            editor.kind === "agent"
              ? "Файловый Markdown-агент OpenCode. Перед сохранением проверяются frontmatter и permissions."
              : "Правила OpenCode (AGENTS.md). Перед сохранением создаётся резервная копия."
          }
          onClose={() => {
            if (!editor.busy) setEditor(null);
          }}
          busy={editor.busy}
          width={860}
          footer={
            <>
              <button className="btn" onClick={() => setEditor(null)} disabled={editor.busy}>
                Отмена
              </button>
              <button
                className="btn accent"
                onClick={() => void saveEditor()}
                disabled={
                  editor.loading ||
                  editor.busy ||
                  !editor.content.trim() ||
                  (editor.kind === "agent" && editor.mode === "create" && !agentNewId.trim())
                }
              >
                {editor.busy ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />}
                Сохранить
              </button>
            </>
          }
        >
          <div className="editor-modal">
            {editor.loading ? (
              <div className="inline-busy">
                <LoaderCircle size={15} className="spin" /> Читаем файл…
              </div>
            ) : (
              <>
                {editor.error && (
                  <div className="notice danger" role="alert">
                    <AlertTriangle size={16} />
                    <span>{editor.error}</span>
                  </div>
                )}
                {editor.kind === "agent" && editor.mode === "create" && (
                  <div className="editor-row">
                    <label className="field">
                      ID агента
                      <input
                        className="input mono"
                        placeholder="reviewer или team/reviewer"
                        value={agentNewId}
                        onChange={(e) => setAgentNewId(e.target.value)}
                      />
                    </label>
                    <span className="hint-line">
                      Файл:{" "}
                      <code className="mono">
                        {editor.scope === "project" ? "<проект>/.opencode/agents/" : "~/.config/opencode/agents/"}
                        {agentNewId.trim() || "<id>"}.md
                      </code>
                    </span>
                  </div>
                )}
                {editor.kind === "agent" && editor.mode === "edit" && editor.path && (
                  <div className="check-project">
                    <FileText size={14} />
                    <span className="mono">{editor.path}</span>
                  </div>
                )}
                {editor.kind === "rule" && (
                  <div className="editor-templates">
                    <span className="field-label">Шаблон правил</span>
                    <div className="button-row">
                      {RULE_TEMPLATES.map((t) => (
                        <button
                          key={t.id}
                          type="button"
                          className="btn small"
                          onClick={() => setEditor((prev) => (prev ? { ...prev, content: t.text } : prev))}
                        >
                          {t.label}
                        </button>
                      ))}
                    </div>
                    <p className="hint-line">
                      Вставка шаблона заменит текст в редакторе; изменения можно посмотреть ниже и отменить до
                      сохранения.
                    </p>
                  </div>
                )}
                <label className="field editor-field">
                  Содержимое Markdown
                  <textarea
                    className="input mono editor-textarea"
                    value={editor.content}
                    onChange={(e) => setEditor((prev) => (prev ? { ...prev, content: e.target.value } : prev))}
                    spellCheck={false}
                    rows={18}
                    aria-label="Содержимое Markdown"
                  />
                </label>
                {(() => {
                  const diff = buildLineDiff(editor.original, editor.content);
                  const changed = diff.filter((l) => l.kind !== "same").length;
                  return (
                    <details className="restore-preview editor-diff">
                      <summary>Предпросмотр изменений ({changed} строк)</summary>
                      <pre className="diff-preview" tabIndex={0} aria-label="Предпросмотр изменений">
                        {diff.map((l, i) => (
                          <span key={i} className={`diff-line ${l.kind}`}>
                            {l.kind === "add" ? "+ " : l.kind === "del" ? "- " : "  "}
                            {l.text}
                            {"\n"}
                          </span>
                        ))}
                      </pre>
                    </details>
                  );
                })()}
                <p className="hint-line">
                  Перед сохранением создаётся резервная копия.{" "}
                  {editor.kind === "agent"
                    ? "Агент должен содержать корректный frontmatter с description и mode; поддерживаются permissions, model, disabled, hidden."
                    : "AGENTS.md загружается OpenCode как инструкции; изменения вступят в силу после перезапуска или новой сессии."}
                </p>
              </>
            )}
          </div>
        </Modal>
      )}

      {/* ---------------- Profile editor modal ---------------- */}
      {profileEditor && (
        <Modal
          title={profileEditor.id ? "Изменить профиль" : "Новый профиль из текущего состояния"}
          subtitle="Профиль сохраняет выбранные Skills, файловых агентов, AGENTS.md и MCP. Применение покажет список изменений и создаст резервные копии."
          onClose={() => !profileEditor.busy && setProfileEditor(null)}
          busy={profileEditor.busy}
          width={760}
          footer={
            <>
              <button className="btn" onClick={() => setProfileEditor(null)} disabled={profileEditor.busy}>Отмена</button>
              <button className="btn accent" onClick={() => void saveProfileEditor()} disabled={profileEditor.busy || !profileEditor.name.trim()}>
                {profileEditor.busy ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Сохранить профиль
              </button>
            </>
          }
        >
          <div className="editor-modal">
            {profileEditor.error && <div className="notice danger" role="alert"><AlertTriangle size={16} /><span>{profileEditor.error}</span></div>}
            <div className="mcp-form-grid">
              <label className="field">Название профиля<input className="input" value={profileEditor.name} onChange={(e) => setProfileEditor((p) => (p ? { ...p, name: e.target.value } : p))} placeholder="Например, 1С разработка" /></label>
              <div className="field"><span className="field-label">Область применения</span><div className="filters"><button className={profileEditor.targetScope === "global" ? "on" : ""} onClick={() => setProfileEditor((p) => (p ? { ...p, targetScope: "global" } : p))}>Глобально</button><button className={profileEditor.targetScope === "project" ? "on" : ""} onClick={() => setProfileEditor((p) => (p ? { ...p, targetScope: "project" } : p))}>В проект</button></div></div>
            </div>
            <label className="field">Описание<input className="input" value={profileEditor.description} onChange={(e) => setProfileEditor((p) => (p ? { ...p, description: e.target.value } : p))} placeholder="Для каких задач этот профиль" /></label>
            <div className="panel">
              <div className="panel-head"><div><h3>Состав профиля</h3><p>Снимок текущего состояния для выбранной области. Для другого состава сначала примените нужные компоненты, затем создайте новый профиль.</p></div></div>
              <div className="check-meta"><span>Навыков: {profileEditor.skills.length}</span><span>Агентов: {profileEditor.agents.length}</span><span>AGENTS.md: {profileEditor.agentsMd.trim() ? "есть" : "нет"}</span><span>MCP: {profileEditor.mcp.length}</span></div>
              <div className="chip-list">
                {profileEditor.skills.map((id) => <span className="tag" key={id}>{id}</span>)}
                {profileEditor.agents.map((a) => <span className="tag" key={a.id}>Агент: {a.id}</span>)}
                {profileEditor.mcp.map((m) => <span className="tag" key={m.name}>MCP: {m.name}</span>)}
              </div>
            </div>
          </div>
        </Modal>
      )}

      {/* ---------------- Apply profile modal ---------------- */}
      {profileApply && (
        <Modal
          title={`Применить профиль «${profileApply.name}»`}
          subtitle="Предпросмотр изменений. Перед каждым изменением создаётся резервная копия; запуск можно откатить в истории профилей."
          onClose={() => !profileApplyBusy && setProfileApply(null)}
          busy={profileApplyBusy}
          width={680}
          footer={
            <>
              <button className="btn" onClick={() => setProfileApply(null)} disabled={profileApplyBusy}>Отмена</button>
              <button className="btn accent" onClick={() => void applyProfileNow(profileApply)} disabled={profileApplyBusy}>
                {profileApplyBusy ? <LoaderCircle size={15} className="spin" /> : <Check size={15} />} Применить профиль
              </button>
            </>
          }
        >
          <div className="confirm-body">
            <div className="plan-box">
              <div className="kv"><span>Область</span><b>{inventoryScopeLabel(profileApply.targetScope)}</b></div>
              {profileApply.targetScope === "project" && <div className="kv"><span>Проект</span><b className="mono break">{inventoryProject || "не выбран"}</b></div>}
              <div className="kv"><span>Навыки</span><b>{profileApply.skills.length ? profileApply.skills.join(", ") : "—"}</b></div>
              <div className="kv"><span>Агенты</span><b>{profileApply.agents.length ? profileApply.agents.map((a) => a.id).join(", ") : "—"}</b></div>
              <div className="kv"><span>AGENTS.md</span><b>{profileApply.agentsMd?.trim() ? `будет записан (${profileApply.agentsMd.length} символов)` : "—"}</b></div>
              <div className="kv"><span>MCP</span><b>{profileApply.mcp.length ? profileApply.mcp.map((m) => m.name).join(", ") : "—"}</b></div>
            </div>
            {profileApply.targetScope === "project" && !inventoryProject.trim() && (
              <div className="notice warning"><AlertTriangle size={16} /><span>Для проектного профиля сначала выберите папку проекта. Глобальные файлы не будут изменены.</span></div>
            )}
            {profileApply.targetScope === "project" && (
              <div className="notice info"><Info size={16} /><span>Проектный профиль изменяет только файлы выбранного проекта и не затрагивает глобальную конфигурацию.</span></div>
            )}
            <p className="hint-line">Уже установленные актуальные навыки пропускаются. Навыки из каталога скачиваются по закреплённым коммитам. Если компонент изменён вручную, его замена требует подтверждения и может быть пропущена с сообщением об ошибке.</p>
          </div>
        </Modal>
      )}

      {/* ---------------- Library meta modal ---------------- */}
      {libraryEdit && (
        <Modal
          title={`Заметки и теги: ${libraryEdit.id}`}
          onClose={() => !libraryEdit.busy && setLibraryEdit(null)}
          busy={libraryEdit.busy}
          width={620}
          footer={
            <>
              <button className="btn" onClick={() => setLibraryEdit(null)} disabled={libraryEdit.busy}>Отмена</button>
              <button className="btn accent" onClick={() => void saveLibraryEdit()} disabled={libraryEdit.busy}>
                {libraryEdit.busy ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Сохранить
              </button>
            </>
          }
        >
          <div className="confirm-body">
            {libraryEdit.error && <div className="notice danger" role="alert"><AlertTriangle size={16} /><span>{libraryEdit.error}</span></div>}
            <label className="field">Теги (через запятую)<input className="input" value={libraryEdit.tags} onChange={(e) => setLibraryEdit((p) => (p ? { ...p, tags: e.target.value } : p))} placeholder="1с, формы, запросы" /></label>
            <label className="field">Заметки<textarea className="input mono editor-textarea" rows={6} value={libraryEdit.notes} onChange={(e) => setLibraryEdit((p) => (p ? { ...p, notes: e.target.value } : p))} placeholder="Когда использовать, ограничения, проверки" /></label>
          </div>
        </Modal>
      )}

      {/* ---------------- Import installed to library modal ---------------- */}
      {installedPickerOpen && (
        <Modal
          title="Сохранить установленный навык в библиотеку"
          subtitle="Копия будет доступна офлайн; исходный навык не изменится."
          onClose={() => setInstalledPickerOpen(false)}
          width={640}
          footer={<button className="btn" onClick={() => setInstalledPickerOpen(false)}>Закрыть</button>}
        >
          {installed.length === 0 ? (
            <p className="hint-line">Установленных навыков пока нет.</p>
          ) : (
            <div className="check-list">
              {installed.map((v) => (
                <div className="check-item" key={`${v.installed.id}:${v.installed.scope}:${v.installed.target_dir}`}>
                  <div className="check-item-head">
                    <h4 className="check-rule-kind">{v.installed.id}</h4>
                    <span className="tag">{inventoryScopeLabel(v.installed.scope)}</span>
                    {libraryItems.some((x) => x.id === v.installed.id) && <span className="badge verified small">Уже в библиотеке</span>}
                  </div>
                  <div className="check-item-actions">
                    <button className="btn accent small" disabled={libraryItems.some((x) => x.id === v.installed.id)} onClick={() => void importInstalledPick(v)}>
                      <Download size={14} /> В библиотеку
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </Modal>
      )}

      {/* ---------------- OpenCode bridge modal ---------------- */}
      {bridgeOpen && (
        <Modal
          title="Подключить OpenCode к Skills Manager"
          subtitle="В OpenCode устанавливается навык opencode-skills-manager с помощником scripts/ocsm.ps1: агент сможет искать навыки в каталоге и устанавливать нужные глобально или в текущий проект."
          onClose={() => !bridgeBusy && setBridgeOpen(false)}
          busy={bridgeBusy}
          width={640}
          footer={<button className="btn" onClick={() => setBridgeOpen(false)} disabled={bridgeBusy}>Закрыть</button>}
        >
          <div className="confirm-body">
            <div className="plan-box">
              <div className="kv"><span>ID навыка</span><b className="mono">opencode-skills-manager</b></div>
              <div className="kv"><span>Файлы</span><b className="mono">SKILL.md, scripts/ocsm.ps1</b></div>
              <div className="kv"><span>Безопасность</span><b>только каталог OCSM, закреплённый коммит, SHA-256, без запуска кода</b></div>
            </div>
            <p>
              После установки начните новую сессию OpenCode и попросите, например: «Найди и установи в проект навыки для 1С». Помощник
              умеет: <code className="mono">search</code>, <code className="mono">list-categories</code>,{" "}
              <code className="mono">install -Scope project|global</code>, <code className="mono">list-installed</code>.
            </p>
            <div className="button-row">
              <button className="btn accent" onClick={() => void installBridge("global")} disabled={bridgeBusy}>
                {bridgeBusy ? <LoaderCircle size={15} className="spin" /> : <Download size={15} />} Установить глобально
              </button>
              <button className="btn" onClick={() => void installBridge("project")} disabled={bridgeBusy || !inventoryProject.trim()} title={!inventoryProject.trim() ? "Сначала выберите проект" : undefined}>
                <Download size={15} /> Установить в проект
              </button>
            </div>
            <p className="hint-line">Установка создаёт резервную копию, если навык уже был установлен, и отмечает помощника в разделе «Установленные».</p>
          </div>
        </Modal>
      )}

      {/* ---------------- Confirm modal ---------------- */}
      {confirmState && (
        <Modal
          title={confirmState.title}
          onClose={closeConfirm}
          busy={confirmBusy}
          width={560}
          footer={
            <>
              <button className="btn" onClick={closeConfirm} disabled={confirmBusy}>
                Отмена
              </button>
              <button
                className={`btn ${confirmState.danger ? "danger" : "accent"}`}
                onClick={() => void runConfirm()}
                disabled={confirmBusy}
              >
                {confirmBusy ? <LoaderCircle size={15} className="spin" /> : <Check size={15} />}
                {confirmBusy ? "Выполняется…" : confirmState.confirmLabel}
              </button>
            </>
          }
        >
          {confirmState.body}
          {confirmProgress && (
            <div className="confirm-progress" role="status" aria-live="polite">
              <div className="confirm-progress-head">
                <span>{confirmProgress.label}</span>
                <b>
                  {confirmProgress.done} / {confirmProgress.total}
                </b>
              </div>
              <div
                className="confirm-progress-bar"
                role="progressbar"
                aria-valuemin={0}
                aria-valuemax={confirmProgress.total}
                aria-valuenow={confirmProgress.done}
                aria-label="Ход выполнения"
              >
                <i
                  style={{
                    width: `${confirmProgress.total ? Math.round((confirmProgress.done / confirmProgress.total) * 100) : 0}%`,
                  }}
                />
              </div>
            </div>
          )}
        </Modal>
      )}

      {/* ---------------- Toasts ---------------- */}
      <div className="toast-stack" aria-live="polite">
        {toasts.map((t) => (
          <div className={`toast ${t.kind}`} key={t.id}>
            {t.kind === "success" ? <CheckCircle2 size={17} /> : t.kind === "error" ? <ShieldAlert size={17} /> : <Info size={17} />}
            <span>{t.message}</span>
            <button onClick={() => dismissToast(t.id)} aria-label="Закрыть уведомление">
              <X size={14} />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Small presentational components
// ---------------------------------------------------------------------------

async function openFolderSafe(path: string, pushToast: (kind: ToastKind, message: string) => void) {
  try {
    await api.openFolder(path);
  } catch (e) {
    pushToast("error", String(e));
  }
}

function PageHead({
  kicker,
  title,
  lead,
  actions,
}: {
  kicker: string;
  title: string;
  lead: string;
  actions?: ReactNode;
}) {
  return (
    <div className="page-head">
      <div>
        <div className="kicker">{kicker}</div>
        <h1>{title}</h1>
        <p className="lead">{lead}</p>
      </div>
      {actions && <div className="page-actions">{actions}</div>}
    </div>
  );
}

function SkillCard({
  entry,
  installed,
  selected,
  promptSelected,
  onOpen,
  onInstall,
  onTogglePrompt,
}: {
  entry: SkillEntry;
  installed?: InstalledView;
  selected: boolean;
  promptSelected: boolean;
  onOpen: () => void;
  onInstall: () => void;
  onTogglePrompt: () => void;
}) {
  const cat = categoryById(entry.category);
  const isCurrent = !!installed && installed.installed.manifest_hash === entry.manifest_hash;
  return (
    <article className={`card${selected ? " selected" : ""}`} onClick={onOpen}>
      <div className="c-head">
        <div className="c-ico" style={{ background: cat.soft, color: cat.color }}>
          <CategoryIcon name={cat.icon} size={18} />
        </div>
        <div className="c-title">
          <h3>
            <button
              type="button"
              className="title-link"
              onClick={(e) => {
                e.stopPropagation();
                onOpen();
              }}
            >
              {entry.display_name}
            </button>
          </h3>
          <small>{entry.source.repo}</small>
        </div>
        <button
          className={`select-btn${promptSelected ? " on" : ""}`}
          aria-label={promptSelected ? `Убрать ${entry.id} из экспорта промпта` : `Добавить ${entry.id} в экспорт промпта`}
          title={promptSelected ? "Убрать из экспорта промпта" : "Добавить в экспорт промпта"}
          onClick={(e) => {
            e.stopPropagation();
            onTogglePrompt();
          }}
        >
          {promptSelected ? <Check size={13} /> : <Plus size={13} />}
        </button>
        <TrustBadge trust={entry.trust} small />
      </div>
      <p>{entry.summary_ru ?? entry.description}</p>
      <div className="c-foot">
        <div className="tagrow">
          {entry.tags.slice(0, 3).map((t) => (
            <span className="tag" key={t}>
              {t}
            </span>
          ))}
        </div>
        <StarsBadge stars={starsOf(entry)} compact />
        <span className="meta">
          {entry.files.length} {entry.files.length === 1 ? "файл" : entry.files.length < 5 ? "файла" : "файлов"} ·{" "}
          {formatBytes(entry.total_size)}
        </span>
        {isCurrent ? (
          <span className="install done">
            <Check size={13} /> Установлен
          </span>
        ) : (
          <button
            className="install"
            onClick={(e) => {
              e.stopPropagation();
              onInstall();
            }}
          >
            <Download size={13} /> {installed ? "Обновить" : "Установить"}
          </button>
        )}
      </div>
    </article>
  );
}

function FeaturedCard({
  entry,
  installed,
  onOpen,
  onInstall,
  promptSelected,
  onTogglePrompt,
}: {
  entry: SkillEntry;
  installed?: InstalledView;
  onOpen: () => void;
  onInstall: () => void;
  promptSelected: boolean;
  onTogglePrompt: () => void;
}) {
  const warnings = entry.scan.findings.filter((f) => f.severity === "warning");
  const critical = entry.scan.findings.filter((f) => f.severity === "critical");
  const isCurrent = !!installed && installed.installed.manifest_hash === entry.manifest_hash;
  const hasScripts = entry.files.some((f) => /\.(py|js|ts|sh|ps1|bat|cmd|rb|php|go|rs|java)$/i.test(f.path));
  return (
    <article className="featured">
      <div className="feat-main">
        <div className="feat-top">
          <TrustBadge trust={entry.trust} />
          <StarsBadge stars={starsOf(entry)} />
          <span className="feat-src">
            {entry.source.repo} · {entry.license ?? entry.source.license}
          </span>
          <button
            className={`select-btn push${promptSelected ? " on" : ""}`}
            aria-label={promptSelected ? `Убрать ${entry.id} из экспорта промпта` : `Добавить ${entry.id} в экспорт промпта`}
            title={promptSelected ? "Убрать из экспорта промпта" : "Добавить в экспорт промпта"}
            onClick={(e) => {
              e.stopPropagation();
              onTogglePrompt();
            }}
          >
            {promptSelected ? <Check size={13} /> : <Plus size={13} />}
          </button>
        </div>
        <h2>
          <button type="button" className="title-link featured-title" onClick={onOpen}>
            {entry.id}
          </button>
        </h2>
        <p>{entry.summary_ru ?? entry.description}</p>
        <div className="feat-meta">
          <div className="tagrow">
            {entry.tags.slice(0, 4).map((t) => (
              <span className="tag" key={t}>
                {t}
              </span>
            ))}
          </div>
          <span className="meta">
            {entry.files.length} файлов · {formatBytes(entry.total_size)}
          </span>
        </div>
        <div className="feat-foot">
          <button className="link-btn" onClick={onOpen}>
            Подробнее о навыке <ArrowRight size={14} />
          </button>
          {isCurrent ? (
            <button className="btn dark" disabled>
              <Check size={15} /> Установлен
            </button>
          ) : (
            <button className="btn dark" onClick={onInstall}>
              <Download size={15} /> {installed ? "Обновить глобально" : "Установить глобально"}
            </button>
          )}
        </div>
      </div>
      <div className="feat-side">
        <div>
          <div className="side-label">Результат сканирования</div>
          <div className="checkrow">
            <b>{critical.length}</b>
            <span>критичных находок</span>
          </div>
          <ul className="side-checks">
            <li>Структура SKILL.md корректна</li>
            <li>Исполняемых файлов не найдено</li>
            {hasScripts ? (
              <li className="warn">Навык содержит скрипты — проверьте перед запуском</li>
            ) : (
              <li>Скриптов в составе нет</li>
            )}
            {warnings.length > 0 ? (
              <li className="warn">Предупреждений сканера: {warnings.length}</li>
            ) : (
              <li>Предупреждений сканера нет</li>
            )}
          </ul>
        </div>
        <div className="side-license">
          Лицензия {entry.license ?? entry.source.license} · источник закреплён на коммите {entry.source.commit.slice(0, 10)}
        </div>
      </div>
    </article>
  );
}

function ScanList({ entry }: { entry: SkillEntry }) {
  const warnings = entry.scan.findings.filter((f) => f.severity === "warning" || f.severity === "critical");
  const critical = warnings.filter((f) => f.severity === "critical");
  return (
    <div>
      <div className="scan-summary">
        <span className={`scan-pill ${critical.length ? "danger" : warnings.length ? "warn" : "ok"}`}>
          {critical.length ? <ShieldAlert size={12} /> : warnings.length ? <AlertTriangle size={12} /> : <CheckCircle2 size={12} />}
          {critical.length ? `${critical.length} критичных` : warnings.length ? `${warnings.length} предупреждений` : "Без замечаний"}
        </span>
        {entry.scan.findings.some((f) => f.severity === "info") && (
          <span className="scan-info">информационных ссылок: {entry.scan.findings.filter((f) => f.severity === "info").length}</span>
        )}
      </div>
      {warnings.length > 0 && (
        <ul className="scan-list">
          {warnings.slice(0, 12).map((f: ScanFinding, i: number) => (
            <li key={i} className={f.severity}>
              {f.severity === "critical" ? <ShieldAlert size={13} /> : <AlertTriangle size={13} />}
              <span>
                {f.message}
                {f.file && (
                  <small className="mono">
                    {f.file}
                    {f.line ? `:${f.line}` : ""}
                  </small>
                )}
              </span>
            </li>
          ))}
          {warnings.length > 12 && <li className="muted">…и ещё {warnings.length - 12}</li>}
        </ul>
      )}
    </div>
  );
}

function InstalledRow({
  view,
  primary,
  onUpdate,
  onUninstall,
  onOpenFolder,
}: {
  view: InstalledView;
  primary?: SkillEntry;
  onUpdate: () => void;
  onUninstall: () => void;
  onOpenFolder: () => void;
}) {
  const inst = view.installed;
  const cat = categoryById(inst.category);
  return (
    <div className="installed-card">
      <div className="c-ico" style={{ background: cat.soft, color: cat.color }}>
        <CategoryIcon name={cat.icon} size={19} />
      </div>
      <div className="installed-main">
        <div className="installed-title">
          <h3>{inst.display_name}</h3>
          <span className="tag mono">{inst.id}</span>
          <span className="badge neutral">{inst.scope === "project" ? "Проект" : "Глобально"}</span>
          <TrustBadge trust={inst.trust} small />
          {view.updateAvailable && (
            <span className="badge scanned small">
              <Download size={10} /> Есть обновление
            </span>
          )}
          {view.modified && (
            <span className="badge warn small">
              <AlertTriangle size={10} /> Файлы изменены
            </span>
          )}
          {!view.exists && (
            <span className="badge warn small">
              <AlertTriangle size={10} /> Папка не найдена
            </span>
          )}
        </div>
        <p>{inst.summary_ru ?? inst.description}</p>
        <div className="installed-meta">
          <span className="mono">{inst.source.repo}</span>
          <span className="mono muted">{inst.source.commit.slice(0, 8)}</span>
          <span>· установлен {formatDate(inst.installed_at)}</span>
          <StarsBadge stars={starsOf(primary)} compact />
          {inst.scope === "project" && inst.project_path && <span>· проект: {inst.project_path}</span>}
          {primary && view.updateAvailable && (
            <span>
              · доступно: <span className="mono">{primary.source.commit.slice(0, 8)}</span>
            </span>
          )}
        </div>
        <div className="installed-path mono">{inst.target_dir}</div>
      </div>
      <div className="installed-actions">
        {view.updateAvailable && (
          <button className="btn accent small" onClick={onUpdate}>
            <Download size={14} /> Обновить
          </button>
        )}
        <button className="btn small" onClick={onOpenFolder} disabled={!view.exists}>
          <FolderOpen size={14} /> Папка
        </button>
        <button className="btn small danger-ghost" onClick={onUninstall}>
          <Trash2 size={14} /> Удалить
        </button>
      </div>
    </div>
  );
}
