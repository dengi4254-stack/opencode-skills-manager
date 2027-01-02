export type TrustLevel = "verified" | "scanned" | "community";
export type ScanStatus = "clean" | "warn" | "blocked";
export type Severity = "info" | "warning" | "critical";
export type ViewId = "catalog" | "list" | "installed" | "updates" | "profiles" | "sources" | "mcp" | "backups" | "check" | "activity" | "settings";

export interface FileEntry {
  path: string;
  size: number;
  sha256: string;
}

export interface ScanFinding {
  severity: Severity;
  code: string;
  message: string;
  file?: string;
  line?: number;
}

export interface ScanReport {
  status: ScanStatus;
  findings: ScanFinding[];
}

export interface Dependencies {
  runtimes: string[];
  env: string[];
  os: string[];
}

export interface SourceRef {
  source_id: string;
  repo: string;
  commit: string;
  path: string;
  license: string;
  trust: TrustLevel;
  url: string;
  stars?: number;
}

export interface SkillEntry {
  id: string;
  display_name: string;
  description: string;
  summary_ru?: string;
  category: string;
  tags: string[];
  trust: TrustLevel;
  primary: boolean;
  source: SourceRef;
  files: FileEntry[];
  manifest_hash: string;
  scan: ScanReport;
  deps: Dependencies;
  total_size: number;
  context_chars: number;
  license?: string;
}

export interface CatalogSource {
  id: string;
  repo: string;
  commit: string;
  license: string;
  trust: TrustLevel;
  url: string;
  skill_count: number;
  stars?: number;
}

export interface CatalogStats {
  entries: number;
  unique_ids: number;
  verified: number;
  scanned: number;
  community: number;
  blocked_excluded: number;
  invalid_excluded: number;
  duplicate_variants: number;
  with_scripts: number;
}

export interface Catalog {
  schema_version: number;
  version: string;
  generated_at: string;
  min_app_version?: string;
  stats: CatalogStats;
  sources: CatalogSource[];
  skills: SkillEntry[];
}

export interface CustomSourceMeta {
  repo: string;
  git_ref: string;
  commit: string;
  license: string;
  updated_at: string;
  skill_count: number;
}

export interface CatalogPayload {
  catalog: Catalog;
  customSources: CustomSourceMeta[];
}

export interface OpenCodeInfo {
  detected: boolean;
  version?: string;
  cliPath?: string;
  configDir: string;
  skillsDir: string;
  configExists: boolean;
  skillsDirExists: boolean;
  source: string;
}

export interface PathsInfo {
  dataDir: string;
  globalConfigDir: string;
  globalSkillsDir: string;
  backupDir: string;
  cacheDir: string;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  opencode: OpenCodeInfo;
  paths: PathsInfo;
}

export interface InstalledSkill {
  id: string;
  display_name: string;
  description: string;
  summary_ru?: string;
  category: string;
  trust: TrustLevel;
  scope: "global" | "project" | string;
  project_path?: string;
  target_dir: string;
  source: SourceRef;
  manifest_hash: string;
  files: FileEntry[];
  installed_at: string;
  license?: string;
}

export interface ModificationReport {
  modified: boolean;
  missing: string[];
  changed: string[];
  extra: string[];
}

export interface InstalledView {
  installed: InstalledSkill;
  exists: boolean;
  modified: boolean;
  modification: ModificationReport;
  updateAvailable: boolean;
  primaryHash?: string;
}

export interface Settings {
  catalogBaseUrl: string;
  repo: string;
  autoRefreshCatalog: boolean;
  showCommunity: boolean;
  lastCatalogCheck?: string;
}

export interface InstallPlan {
  id: string;
  displayName: string;
  sourceId: string;
  commit: string;
  scope: string;
  targetDir: string;
  targetExists: boolean;
  owned: boolean;
  modified: boolean;
  modification: ModificationReport;
  conflicts: string[];
  warnings: ScanFinding[];
  requiresConfirmation: boolean;
  trust: TrustLevel;
}

export interface InstallOutcome {
  installed: InstalledSkill;
  backupDir?: string;
  targetDir: string;
  warningsAccepted: boolean;
}

export interface RemoveOutcome {
  removed: boolean;
  backupDir?: string;
}

export interface RefreshOutcome {
  version: string;
  entries: number;
  uniqueIds: number;
  verified: number;
  scanned: number;
  community: number;
  signatureVerified: boolean;
}

export interface CustomSourceOutcome {
  repo: string;
  commit: string;
  added: number;
  rejected: number;
}

export interface ActivityEntry {
  time: string;
  kind: string;
  message: string;
  skillId?: string;
}

export interface AppUpdateInfo {
  available: boolean;
  current: string;
  latest?: string;
  url?: string;
}

export interface BackupFileView {
  path: string;
  size: number;
}

export interface BackupView {
  name: string;
  id: string;
  createdAt: string;
  reason: string;
  scope?: string;
  projectPath?: string;
  source?: string;
  sizeBytes: number;
  fileCount: number;
  files: BackupFileView[];
  preview?: string;
}

export interface RestoreBackupOutcome {
  id: string;
  targetDir: string;
  replacedBackup?: string;
}

export interface PromptBundle {
  prompt: string;
  manifest_json: string;
  powershell: string;
  target: string;
  skill_count: number;
}

export interface InventoryConfigFile {
  path: string;
  scope: string;
  valid: boolean;
  error?: string;
}

export interface InventorySkill {
  id: string;
  displayName: string;
  description: string;
  scope: string;
  origin: string;
  path: string;
  kind: string;
  valid: boolean;
  autoInvoke: boolean;
  precedence: number;
  winner: boolean;
  error?: string;
}

export interface InventoryAgent {
  id: string;
  name: string;
  description: string;
  mode: string;
  scope: string;
  path: string;
  origin: string;
  legacy: boolean;
  model?: string;
  disabled: boolean;
  hidden: boolean;
  permissionsCount: number;
  hasSystem: boolean;
  valid: boolean;
  builtin: boolean;
  error?: string;
}

export interface InventoryMcp {
  name: string;
  kind: string;
  scope: string;
  configPath: string;
  disabled: boolean;
  codemode: boolean;
  command?: string[];
  cwd?: string;
  envNames: string[];
  url?: string;
  headerNames: string[];
  oauth: string;
  pool?: boolean;
  protocol?: string;
  legacy: boolean;
  warnings: string[];
}

export interface InventoryRule {
  path: string;
  scope: string;
  kind: string;
  source: string;
  exists?: boolean;
  detail?: string;
  sizeBytes?: number;
}

export interface InventoryIssue {
  severity: "critical" | "warning" | "info" | string;
  code: string;
  message: string;
  files: string[];
  suggestion?: string;
}

export interface InventoryStats {
  skills: number;
  agents: number;
  mcp: number;
  rules: number;
  critical: number;
  warnings: number;
  info: number;
}

export interface InventoryReport {
  projectPath?: string;
  globalConfigDir: string;
  configFiles: InventoryConfigFile[];
  skills: InventorySkill[];
  agents: InventoryAgent[];
  mcp: InventoryMcp[];
  rules: InventoryRule[];
  issues: InventoryIssue[];
  stats: InventoryStats;
}

export interface ToolStatus {
  id: string;
  name: string;
  found: boolean;
  version?: string;
}

export interface McpCatalogEnv {
  name: string;
  description: string;
  required: boolean;
}

export interface McpCatalogEntry {
  id: string;
  name: string;
  description: string;
  repo: string;
  repoUrl: string;
  stars?: number;
  license: string;
  kind: string;
  command: string[];
  url?: string;
  oauth: boolean;
  env: McpCatalogEnv[];
  docsUrl: string;
  notes?: string;
  category: string;
}

export interface McpCatalog {
  schemaVersion: number;
  generatedAt: string;
  servers: McpCatalogEntry[];
}

export interface McpKeyValue {
  name: string;
  value: string;
}

export interface McpServerInput {
  name: string;
  kind: string;
  disabled: boolean;
  codemode: boolean;
  pool?: boolean;
  protocol?: string;
  command: string[];
  cwd?: string;
  url?: string;
  oauth: boolean;
  env: McpKeyValue[];
  headers: McpKeyValue[];
}

export interface ProfileAgent {
  id: string;
  content: string;
}

export interface ProfileMcp {
  name: string;
  input: McpServerInput;
}

export interface Profile {
  id: string;
  name: string;
  description: string;
  targetScope: "global" | "project" | string;
  skills: string[];
  agents: ProfileAgent[];
  agentsMd?: string;
  mcp: ProfileMcp[];
  createdAt: string;
  updatedAt: string;
}

export interface SkillInstallRef {
  id: string;
  scope: string;
  projectPath?: string;
}

export interface UpdatedSkillRef extends SkillInstallRef {
  backupName: string;
}

export interface ProfileRunInput {
  profileId: string;
  profileName: string;
  fileBackups: string[];
  installedSkills: SkillInstallRef[];
  updatedSkills: UpdatedSkillRef[];
}

export interface ProfileRun extends ProfileRunInput {
  id: string;
  appliedAt: string;
  rolledBack: boolean;
  rolledBackAt?: string;
}

export interface LibraryFile {
  path: string;
  size: number;
  sha256: string;
}

export interface LibraryItem {
  id: string;
  displayName: string;
  description: string;
  category: string;
  tags: string[];
  notes: string;
  source: string;
  license: string;
  importedAt: string;
  updatedAt: string;
  files: LibraryFile[];
  totalSize: number;
  scanStatus: string;
  scanWarnings: number;
}

export interface LibraryImportOutcome {
  imported: number;
  skipped: number;
}

export interface FileBackupInfo {
  id: string;
  kind: string;
  action: string;
  targetPath: string;
  scope: string;
  projectPath?: string;
  createdAt: string;
  existed: boolean;
  sizeBefore?: number;
  sizeAfter?: number;
  hasPrevious: boolean;
}

export interface RestoreFileOutcome {
  targetPath: string;
  backupId?: string;
  removed: boolean;
}

export interface SavedFileOutcome {
  path: string;
  backupId: string;
  created: boolean;
}

export interface CategoryDef {
  id: string;
  title: string;
  description: string;
  icon: string;
  color: string;
  soft: string;
}

export const CATEGORIES: CategoryDef[] = [
  { id: "dev", title: "Разработка", description: "Планирование, спецификации, TDD, отладка, ревью, архитектура.", icon: "code", color: "#5b3fc4", soft: "#ece7fb" },
  { id: "languages", title: "Языки и фреймворки", description: "Python, JS/TS, React, Next.js, Angular, Django, FastAPI, .NET, Go, Rust, C++.", icon: "braces", color: "#3657c9", soft: "#e4eafb" },
  { id: "infra", title: "Инфраструктура", description: "Docker, Kubernetes, CI/CD, облака, сети, SRE, базы данных.", icon: "server", color: "#2f6b4f", soft: "#e2efe7" },
  { id: "security", title: "Безопасность", description: "Аудит кода, AppSec, тестирование, доступность, compliance.", icon: "shield", color: "#a55b12", soft: "#f7ead9" },
  { id: "data-ai", title: "Данные и AI", description: "Data engineering, ML, LLM, evals, LLMOps, наблюдаемость.", icon: "cpu", color: "#5b3fc4", soft: "#ece7fb" },
  { id: "planning", title: "Планирование", description: "Декомпозиция, субагенты, контекст, память, оркестрация.", icon: "workflow", color: "#b8432a", soft: "#fbe4de" },
  { id: "office", title: "Документы", description: "Word, Excel, PowerPoint, PDF, OCR, презентации.", icon: "doc", color: "#3657c9", soft: "#e4eafb" },
  { id: "design", title: "Дизайн и медиа", description: "UI/UX, дизайн-системы, диаграммы, изображения, видео.", icon: "palette", color: "#b8432a", soft: "#fbe4de" },
  { id: "writing", title: "Тексты", description: "Редактура, контент, письма, резюме, обучение, переводы.", icon: "pen", color: "#2f6b4f", soft: "#e2efe7" },
  { id: "research", title: "Исследования", description: "Deep research, рыночные исследования, академия, статистика.", icon: "searchDoc", color: "#a55b12", soft: "#f7ead9" },
  { id: "product", title: "Продукт и бизнес", description: "PM, PRD, growth, SEO, реклама, продажи, финансы, HR.", icon: "briefcase", color: "#5b3fc4", soft: "#ece7fb" },
  { id: "integrations", title: "Интеграции", description: "SaaS, MCP, браузер, GitHub, мессенджеры, соцсети.", icon: "plug", color: "#3657c9", soft: "#e4eafb" },
  { id: "1c", title: "1С:Предприятие", description: "Разработка, доработка и эксплуатация 1С: BSL, метаданные, формы, СКД, расширения, БСП, тестирование.", icon: "database", color: "#b45309", soft: "#fdebd3" },
  { id: "specialized", title: "Специальные домены", description: "Игры, embedded, blockchain, fintech, медицина, IoT, CAD.", icon: "puzzle", color: "#a55b12", soft: "#f7ead9" },
  { id: "meta", title: "Мета и AI governance", description: "Создание навыков, поиск, политики, guardrails, аудит.", icon: "spark", color: "#b8432a", soft: "#fbe4de" },
  { id: "all", title: "Все навыки", description: "Полный каталог навыков.", icon: "grid", color: "#1c1917", soft: "#ece6da" },
];

export function categoryById(id: string): CategoryDef {
  return CATEGORIES.find((c) => c.id === id) ?? CATEGORIES[CATEGORIES.length - 1];
}

export function trustLabel(t: TrustLevel): string {
  if (t === "verified") return "Проверен";
  if (t === "scanned") return "Просканирован";
  return "Сообщество";
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} Б`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10240 ? 1 : 0)} КБ`;
  return `${(bytes / 1024 / 1024).toFixed(1)} МБ`;
}

export function formatNumber(n: number): string {
  return n.toLocaleString("ru-RU").replace(/\u00a0/g, " ");
}

export function formatDate(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("ru-RU", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
}

export function formatShortDate(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString("ru-RU", { day: "2-digit", month: "short", year: "numeric" });
}

export function entryKey(e: SkillEntry): string {
  return `${e.id}::${e.source.source_id}::${e.source.commit}`;
}

export function variantKey(id: string, sourceId: string, commit: string): string {
  return `${id}::${sourceId}::${commit}`;
}
