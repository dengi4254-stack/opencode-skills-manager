use crate::jsonc::load_jsonc;
use ocsm_core::frontmatter::parse_skill_md;
use ocsm_core::paths::resolve_global_config_dir;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct InventoryReport {
    pub project_path: Option<String>,
    pub global_config_dir: String,
    pub config_files: Vec<ConfigFileInfo>,
    pub skills: Vec<SkillInfo>,
    pub agents: Vec<AgentInfo>,
    pub mcp: Vec<McpInfo>,
    pub rules: Vec<RuleInfo>,
    pub issues: Vec<Issue>,
    pub stats: InventoryStats,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFileInfo {
    pub path: String,
    pub scope: String,
    pub valid: bool,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SkillInfo {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub scope: String,
    pub origin: String,
    pub path: String,
    pub kind: String,
    pub valid: bool,
    pub auto_invoke: bool,
    pub precedence: u32,
    pub winner: bool,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub mode: String,
    pub scope: String,
    pub path: String,
    pub origin: String,
    pub legacy: bool,
    pub model: Option<String>,
    pub disabled: bool,
    pub hidden: bool,
    pub permissions_count: usize,
    pub has_system: bool,
    pub valid: bool,
    pub builtin: bool,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct McpInfo {
    pub name: String,
    pub kind: String,
    pub scope: String,
    pub config_path: String,
    pub disabled: bool,
    pub codemode: bool,
    pub command: Option<Vec<String>>,
    pub cwd: Option<String>,
    pub env_names: Vec<String>,
    pub url: Option<String>,
    pub header_names: Vec<String>,
    pub oauth: String,
    pub pool: Option<bool>,
    pub protocol: Option<String>,
    pub legacy: bool,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuleInfo {
    pub path: String,
    pub scope: String,
    pub kind: String,
    pub source: String,
    pub exists: Option<bool>,
    pub detail: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: String,
    pub code: String,
    pub message: String,
    pub files: Vec<String>,
    pub suggestion: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct InventoryStats {
    pub skills: usize,
    pub agents: usize,
    pub mcp: usize,
    pub rules: usize,
    pub critical: usize,
    pub warnings: usize,
    pub info: usize,
}

#[derive(Clone, Debug)]
struct LoadedConfig {
    path: PathBuf,
    scope: String,
    value: Value,
}

struct IssueSink(Vec<Issue>);

impl IssueSink {
    fn push(&mut self, severity: &str, code: &str, message: impl Into<String>, files: Vec<String>, suggestion: Option<&str>) {
        self.0.push(Issue {
            severity: severity.to_string(),
            code: code.to_string(),
            message: message.into(),
            files,
            suggestion: suggestion.map(|s| s.to_string()),
        });
    }
    fn info(&mut self, code: &str, message: impl Into<String>, files: Vec<String>) {
        self.push("info", code, message, files, None);
    }
    fn warn(&mut self, code: &str, message: impl Into<String>, files: Vec<String>, suggestion: Option<&str>) {
        self.push("warning", code, message, files, suggestion);
    }
    fn critical(&mut self, code: &str, message: impl Into<String>, files: Vec<String>, suggestion: Option<&str>) {
        self.push("critical", code, message, files, suggestion);
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Users/Default"))
}

fn program_data() -> Option<PathBuf> {
    std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn expand_tilde(raw: &str) -> PathBuf {
    let home = home_dir();
    if raw == "~" {
        home
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    }
}

fn sanitize_url(raw: &str) -> String {
    let without_fragment = raw.split('#').next().unwrap_or(raw);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
    if let Some(pos) = without_query.find("://") {
        let scheme = &without_query[..pos + 3];
        let rest = &without_query[pos + 3..];
        let authority_end = rest.find('/').unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        let clean_authority = authority.rsplit('@').next().unwrap_or(authority);
        format!("{scheme}{clean_authority}{}", &rest[authority_end..])
    } else {
        without_query.to_string()
    }
}

fn env_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{env:([A-Za-z_][A-Za-z0-9_]*)\}").expect("env regex"))
}

fn file_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{file:([^}]+)\}").expect("file regex"))
}

fn push_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| push_strings(x, out)),
        Value::Object(m) => m.values().for_each(|x| push_strings(x, out)),
        _ => {}
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["token", "secret", "password", "passwd", "api_key", "api-key", "apikey", "authorization", "cookie", "credential", "access_key", "private_key"]
        .iter()
        .any(|w| k.contains(w))
}

fn mask_command(cmd: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(cmd.len());
    let mut prev_sensitive = false;
    for arg in cmd {
        let trimmed = arg.trim();
        if prev_sensitive && !trimmed.starts_with('-') {
            out.push("***".to_string());
            prev_sensitive = false;
            continue;
        }
        if let Some(eq) = trimmed.find('=') {
            let (k, _) = trimmed.split_at(eq);
            if is_sensitive_key(k) {
                out.push(format!("{k}=***"));
                prev_sensitive = false;
                continue;
            }
        }
        out.push(arg.clone());
        prev_sensitive = trimmed.starts_with('-') && is_sensitive_key(trimmed.trim_start_matches('-'));
    }
    out
}

fn format_model(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Object(m) => {
            let p = m.get("providerID").and_then(|x| x.as_str());
            let model = m.get("model").and_then(|x| x.as_str());
            match (p, model) {
                (Some(p), Some(md)) => {
                    let variant = m.get("variant").and_then(|x| x.as_str());
                    Some(match variant {
                        Some(var) if !var.is_empty() => format!("{p}/{md}#{var}"),
                        _ => format!("{p}/{md}"),
                    })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn build_inventory(project_path: Option<&Path>) -> Result<InventoryReport, String> {
    let home = home_dir();
    let xdg = std::env::var("XDG_CONFIG_HOME").ok();
    let occ = std::env::var("OPENCODE_CONFIG_DIR").ok();
    let config_dir = resolve_global_config_dir(&home, xdg.as_deref(), occ.as_deref());
    build_inventory_at(project_path, &home, &config_dir, program_data().as_deref())
}

fn build_inventory_at(
    project_path: Option<&Path>,
    home: &Path,
    config_dir: &Path,
    program_data: Option<&Path>,
) -> Result<InventoryReport, String> {
    let home = home.to_path_buf();
    let config_dir = config_dir.to_path_buf();
    let project = match project_path {
        Some(p) => {
            let p = p.to_path_buf();
            if !p.is_dir() {
                return Err(format!("папка проекта не найдена: {}", p.display()));
            }
            Some(p)
        }
        None => None,
    };
    let mut issues = IssueSink(Vec::new());

    // ---- Config files --------------------------------------------------------
    let mut candidates: Vec<(PathBuf, &str)> = Vec::new();
    if let Some(pd) = program_data {
        for name in ["opencode.json", "opencode.jsonc"] {
            candidates.push((pd.join("opencode").join(name), "system"));
        }
    }
    for name in ["opencode.json", "opencode.jsonc"] {
        candidates.push((config_dir.join(name), "global"));
    }
    if let Some(proj) = &project {
        for name in ["opencode.json", "opencode.jsonc"] {
            candidates.push((proj.join(name), "project"));
        }
        for name in ["opencode.json", "opencode.jsonc"] {
            candidates.push((proj.join(".opencode").join(name), "project"));
        }
    }
    let mut configs: Vec<LoadedConfig> = Vec::new();
    let mut config_files: Vec<ConfigFileInfo> = Vec::new();
    let mut by_dir_count: BTreeMap<PathBuf, usize> = BTreeMap::new();
    for (path, scope) in candidates {
        if !path.is_file() {
            continue;
        }
        *by_dir_count.entry(path.parent().map(|p| p.to_path_buf()).unwrap_or_default()).or_default() += 1;
        match load_jsonc(&path) {
            Ok(value) => {
                if !value.is_object() {
                    let err = "корень файла должен быть JSON-объектом".to_string();
                    config_files.push(ConfigFileInfo {
                        path: path.to_string_lossy().to_string(),
                        scope: scope.to_string(),
                        valid: false,
                        error: Some(err.clone()),
                    });
                    issues.critical("CONFIG_INVALID", format!("Конфигурация {} некорректна: {err}", path.display()), vec![path.to_string_lossy().to_string()], Some("Исправьте JSON/JSONC; OpenCode может игнорировать этот файл."));
                    continue;
                }
                config_files.push(ConfigFileInfo {
                    path: path.to_string_lossy().to_string(),
                    scope: scope.to_string(),
                    valid: true,
                    error: None,
                });
                configs.push(LoadedConfig {
                    path,
                    scope: scope.to_string(),
                    value,
                });
            }
            Err(e) => {
                config_files.push(ConfigFileInfo {
                    path: path.to_string_lossy().to_string(),
                    scope: scope.to_string(),
                    valid: false,
                    error: Some(e.clone()),
                });
                issues.critical(
                    "CONFIG_INVALID",
                    format!("Не удалось разобрать {}: {e}", path.display()),
                    vec![path.to_string_lossy().to_string()],
                    Some("Проверьте синтаксис JSON/JSONC. Приложение ничего не изменяло."),
                );
            }
        }
    }
    for (dir, count) in &by_dir_count {
        if *count > 1 {
            issues.info(
                "CONFIG_BOTH_FILES",
                format!("В папке {} найдены и opencode.json, и opencode.jsonc — рекомендуется оставить один файл.", dir.display()),
                vec![dir.to_string_lossy().to_string()],
            );
        }
    }

    // ---- Skills --------------------------------------------------------------
    let mut skills: Vec<SkillInfo> = Vec::new();
    struct SkillRoot {
        path: PathBuf,
        scope: &'static str,
        origin: &'static str,
        precedence: u32,
    }
    let mut skill_roots: Vec<SkillRoot> = vec![
        SkillRoot { path: config_dir.join("skills"), scope: "global", origin: "opencode", precedence: 30 },
        SkillRoot { path: config_dir.join("skill"), scope: "global", origin: "opencode", precedence: 29 },
        SkillRoot { path: home.join(".claude").join("skills"), scope: "global", origin: "claude", precedence: 10 },
        SkillRoot { path: home.join(".agents").join("skills"), scope: "global", origin: "agents", precedence: 20 },
    ];
    if let Some(pd) = program_data {
        skill_roots.push(SkillRoot { path: pd.join("opencode").join("skills"), scope: "system", origin: "system", precedence: 5 });
    }
    if let Some(proj) = &project {
        skill_roots.push(SkillRoot { path: proj.join(".opencode").join("skills"), scope: "project", origin: "opencode", precedence: 60 });
        skill_roots.push(SkillRoot { path: proj.join(".opencode").join("skill"), scope: "project", origin: "opencode", precedence: 59 });
        skill_roots.push(SkillRoot { path: proj.join(".claude").join("skills"), scope: "project", origin: "claude", precedence: 40 });
        skill_roots.push(SkillRoot { path: proj.join(".agents").join("skills"), scope: "project", origin: "agents", precedence: 50 });
    }
    for root in &skill_roots {
        if root.path.is_dir() {
            scan_skill_root(&root.path, root.scope, root.origin, root.precedence, &mut skills, &mut issues);
        }
    }

    // Explicit `skills` arrays in configs.
    for cfg in &configs {
        if let Some(v) = cfg.value.get("skills") {
            let mut entries: Vec<String> = Vec::new();
            match v {
                Value::Array(items) => {
                    for item in items {
                        if let Some(s) = item.as_str() {
                            entries.push(s.to_string());
                        } else {
                            issues.warn("SKILLS_CONFIG_ENTRY", "Элемент массива skills не является строкой.", vec![cfg.path.to_string_lossy().to_string()], Some("Используйте строки путей или URL."));
                        }
                    }
                }
                Value::Object(map) => {
                    for key in ["paths", "urls"] {
                        if let Some(Value::Array(items)) = map.get(key) {
                            for item in items {
                                if let Some(s) = item.as_str() {
                                    entries.push(s.to_string());
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            for (idx, raw) in entries.iter().enumerate() {
                let path_str = cfg.path.to_string_lossy().to_string();
                if raw.starts_with("http://") || raw.starts_with("https://") {
                    issues.info("SKILLS_CONFIG_URL", format!("Внешний каталог навыков из конфигурации не проверяется офлайн: {}", sanitize_url(raw)), vec![path_str]);
                    continue;
                }
                let resolved = if raw.starts_with("~/") || raw.starts_with("~\\") || raw == "~" {
                    expand_tilde(raw)
                } else {
                    let p = PathBuf::from(raw);
                    if p.is_absolute() {
                        p
                    } else if let Some(proj) = &project {
                        proj.join(p)
                    } else {
                        cfg.path.parent().unwrap_or(&config_dir).join(p)
                    }
                };
                if resolved.is_dir() {
                    let scope: &'static str = if cfg.scope == "project" { "project" } else { "global" };
                    scan_skill_root(&resolved, scope, "config", 70 + idx as u32, &mut skills, &mut issues);
                } else {
                    issues.info("SKILLS_CONFIG_MISSING", format!("Путь навыков из конфигурации не найден: {}", resolved.display()), vec![path_str]);
                }
            }
        }
    }

    // Group by ID, mark winner and duplicates.
    let mut skill_groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, s) in skills.iter().enumerate() {
        skill_groups.entry(s.id.clone()).or_default().push(i);
    }
    for (id, idxs) in &skill_groups {
        if idxs.len() <= 1 {
            continue;
        }
        let winner = *idxs.iter().max_by_key(|&&i| skills[i].precedence).unwrap();
        for &i in idxs {
            skills[i].winner = i == winner;
        }
        let files: Vec<String> = idxs.iter().map(|&i| skills[i].path.clone()).collect();
        issues.warn(
            "SKILL_DUPLICATE",
            format!("Навык «{id}» найден в {} местах. OpenCode загрузит вариант с наибольшим приоритетом: {}", idxs.len(), skills[winner].path),
            files,
            Some(&format!("Удалите или переименуйте лишние копии; приоритет: .claude < .agents < глобальная конфигурация < проект < явные пути skills из конфигурации.")),
        );
    }
    for s in &mut skills {
        if skill_groups.get(&s.id).map(|g| g.len() == 1).unwrap_or(false) {
            s.winner = true;
        }
    }

    // ---- Agents --------------------------------------------------------------
    let mut agents: Vec<AgentInfo> = Vec::new();
    struct AgentRoot {
        path: PathBuf,
        scope: &'static str,
        legacy: bool,
        origin: &'static str,
    }
    let mut agent_roots: Vec<AgentRoot> = vec![
        AgentRoot { path: config_dir.join("agents"), scope: "global", legacy: false, origin: "file" },
        AgentRoot { path: config_dir.join("agent"), scope: "global", legacy: true, origin: "legacy" },
        AgentRoot { path: config_dir.join("mode"), scope: "global", legacy: true, origin: "legacy" },
        AgentRoot { path: config_dir.join("modes"), scope: "global", legacy: true, origin: "legacy" },
    ];
    if let Some(pd) = program_data {
        agent_roots.push(AgentRoot { path: pd.join("opencode").join("agents"), scope: "system", legacy: false, origin: "file" });
    }
    if let Some(proj) = &project {
        agent_roots.push(AgentRoot { path: proj.join(".opencode").join("agents"), scope: "project", legacy: false, origin: "file" });
        agent_roots.push(AgentRoot { path: proj.join(".opencode").join("agent"), scope: "project", legacy: true, origin: "legacy" });
        agent_roots.push(AgentRoot { path: proj.join(".opencode").join("mode"), scope: "project", legacy: true, origin: "legacy" });
        agent_roots.push(AgentRoot { path: proj.join(".opencode").join("modes"), scope: "project", legacy: true, origin: "legacy" });
    }
    for root in &agent_roots {
        if root.path.is_dir() {
            scan_agent_root(&root.path, root.scope, root.legacy, root.origin, &mut agents, &mut issues);
        }
    }
    for cfg in &configs {
        if let Some(Value::Object(map)) = cfg.value.get("agents") {
            for (id, val) in map {
                match parse_config_agent(id, val, &cfg.scope, &cfg.path, &mut issues) {
                    Some(a) => agents.push(a),
                    None => {}
                }
            }
        }
    }
    let builtins: BTreeSet<&str> = ["build", "plan", "general", "explore", "compaction", "summary", "title"].into_iter().collect();
    let mut agent_groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, a) in agents.iter().enumerate() {
        agent_groups.entry(a.id.clone()).or_default().push(i);
    }
    for a in &mut agents {
        if builtins.contains(a.id.as_str()) {
            a.builtin = true;
        }
    }
    for (id, idxs) in &agent_groups {
        if builtins.contains(id.as_str()) {
            issues.info(
                "AGENT_BUILTIN_OVERRIDE",
                format!("Агент «{id}» переопределяет встроенного агента OpenCode."),
                idxs.iter().map(|&i| agents[i].path.clone()).collect(),
            );
        }
        let file_count = idxs.iter().filter(|&&i| agents[i].origin != "config").count();
        if file_count > 1 {
            let files: Vec<String> = idxs.iter().map(|&i| agents[i].path.clone()).collect();
            issues.warn(
                "AGENT_DUPLICATE",
                format!("Агент «{id}» задан несколькими файлами; итоговый вариант зависит от порядка загрузки."),
                files,
                Some("Оставьте одно определение агента с таким ID."),
            );
        } else if idxs.len() > 1 && file_count > 0 {
            issues.info(
                "AGENT_MERGED",
                format!("Агент «{id}» задан файлом и в opencode.json(c) — OpenCode объединит определения (значения из конфигурации имеют приоритет)."),
                idxs.iter().map(|&i| agents[i].path.clone()).collect(),
            );
        }
    }
    if agents.iter().any(|a| a.legacy) {
        let legacy: Vec<String> = agents.iter().filter(|a| a.legacy).map(|a| a.path.clone()).collect();
        issues.info(
            "AGENT_LEGACY_DIR",
            "Найдены агенты в устаревших каталогах agent/, mode/ или modes/. OpenCode V2 ещё читает их, но предпочтителен agents/.",
            legacy,
        );
    }

    // ---- MCP -----------------------------------------------------------------
    let mut mcp: Vec<McpInfo> = Vec::new();
    for cfg in &configs {
        scan_mcp_config(cfg, &mut mcp, &mut issues);
    }
    let mut mcp_groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, m) in mcp.iter().enumerate() {
        mcp_groups.entry(m.name.clone()).or_default().push(i);
    }
    for (name, idxs) in &mcp_groups {
        if idxs.len() > 1 {
            let files: Vec<String> = idxs.iter().map(|&i| mcp[i].config_path.clone()).collect();
            issues.info(
                "MCP_OVERRIDE",
                format!("MCP-сервер «{name}» настроен в нескольких конфигурациях. Проектная конфигурация заменяет глобальную; disabled: true отключает унаследованный сервер."),
                files,
            );
        }
    }

    // ---- Rules / instructions ------------------------------------------------
    let mut rules: Vec<RuleInfo> = Vec::new();
    let mut rule_contents: Vec<(String, String)> = Vec::new();
    let global_agents_md = config_dir.join("AGENTS.md");
    let global_claude_md = home.join(".claude").join("CLAUDE.md");
    let has_global_agents = add_rule_file(&global_agents_md, "global", "agents_md", "auto", None, &mut rules, &mut rule_contents);
    if global_claude_md.is_file() {
        if has_global_agents {
            issues.info("RULE_SHADOWED", "Глобальный ~/.claude/CLAUDE.md игнорируется, потому что существует ~/.config/opencode/AGENTS.md.", vec![global_claude_md.to_string_lossy().to_string()]);
        } else {
            add_rule_file(&global_claude_md, "global", "claude_md", "auto", Some("fallback: глобальный AGENTS.md отсутствует".into()), &mut rules, &mut rule_contents);
        }
    }
    if let Some(proj) = &project {
        let proj_agents = proj.join("AGENTS.md");
        let proj_claude = proj.join("CLAUDE.md");
        let has_agents = add_rule_file(&proj_agents, "project", "agents_md", "auto", None, &mut rules, &mut rule_contents);
        if proj_claude.is_file() {
            if has_agents {
                issues.info("RULE_SHADOWED", "CLAUDE.md в корне проекта игнорируется, потому что рядом есть AGENTS.md.", vec![proj_claude.to_string_lossy().to_string()]);
            } else {
                add_rule_file(&proj_claude, "project", "claude_md", "auto", Some("fallback: AGENTS.md отсутствует".into()), &mut rules, &mut rule_contents);
            }
        }
    }
    for cfg in &configs {
        if let Some(v) = cfg.value.get("instructions") {
            match v {
                Value::Array(items) => {
                    for item in items {
                        if let Some(raw) = item.as_str() {
                            add_instruction_entry(raw, cfg, project.as_deref(), &config_dir, &mut rules, &mut rule_contents);
                        } else {
                            issues.warn("INSTRUCTION_ENTRY", "Элемент массива instructions не является строкой.", vec![cfg.path.to_string_lossy().to_string()], None);
                        }
                    }
                }
                _ => issues.warn("INSTRUCTION_ENTRY", "Поле instructions должно быть массивом строк.", vec![cfg.path.to_string_lossy().to_string()], None),
            }
        }
    }
    // Heuristic: duplicate non-trivial lines across rules files.
    let mut lines_map: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    for (path, content) in &rule_contents {
        for (idx, line) in content.lines().enumerate() {
            let norm = line.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
            if norm.chars().count() < 30 || norm.starts_with('#') || norm.starts_with("```") || norm == "---" {
                continue;
            }
            lines_map.entry(norm).or_default().push((path.clone(), idx + 1));
        }
    }
    let mut dup_count = 0usize;
    for occurrences in lines_map.values() {
        if occurrences.len() > 1 {
            dup_count += 1;
            if dup_count <= 20 {
                let files: Vec<String> = occurrences.iter().map(|(p, _)| p.clone()).collect();
                let lines: Vec<String> = occurrences.iter().map(|(_, n)| n.to_string()).collect();
                issues.info(
                    "RULE_DUPLICATE_LINE",
                    format!("Повторяющаяся инструкция (строки {}). Текст не приводится; проверьте файлы правил.", lines.join(", ")),
                    files,
                );
            }
        }
    }
    if dup_count > 20 {
        issues.info("RULE_DUPLICATE_MORE", format!("Найдено ещё {} повторяющихся инструкций (эвристика по строкам).", dup_count - 20), vec![]);
    }

    // ---- Stats ---------------------------------------------------------------
    let critical = issues.0.iter().filter(|i| i.severity == "critical").count();
    let warnings = issues.0.iter().filter(|i| i.severity == "warning").count();
    let info = issues.0.iter().filter(|i| i.severity == "info").count();
    let stats = InventoryStats {
        skills: skills.len(),
        agents: agents.len(),
        mcp: mcp.len(),
        rules: rules.len(),
        critical,
        warnings,
        info,
    };
    skills.sort_by(|a, b| a.id.cmp(&b.id).then(b.precedence.cmp(&a.precedence)));
    agents.sort_by(|a, b| a.id.cmp(&b.id).then(a.scope.cmp(&b.scope)).then(a.origin.cmp(&b.origin)));
    mcp.sort_by(|a, b| a.name.cmp(&b.name).then(a.config_path.cmp(&b.config_path)));
    rules.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(InventoryReport {
        project_path: project.map(|p| p.to_string_lossy().to_string()),
        global_config_dir: config_dir.to_string_lossy().to_string(),
        config_files,
        skills,
        agents,
        mcp,
        rules,
        issues: issues.0,
        stats,
    })
}

// ---- Skills scanning ---------------------------------------------------------

fn read_skill(path: &Path, id: &str, scope: &str, origin: &str, root_kind: &str, display_path: &Path, precedence: u32, is_dir: bool, issues: &mut IssueSink) -> SkillInfo {
    let mut info = SkillInfo {
        id: id.to_string(),
        display_name: id.to_string(),
        description: String::new(),
        scope: scope.to_string(),
        origin: origin.to_string(),
        path: display_path.to_string_lossy().to_string(),
        kind: if is_dir { "directory".into() } else { "flat".into() },
        valid: true,
        auto_invoke: true,
        precedence,
        winner: false,
        error: None,
    };
    if root_kind == "config" {
        info.kind = format!("config:{}", info.kind);
    }
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            info.valid = false;
            info.error = Some(format!("нет доступа: {e}"));
            issues.warn("SKILL_INVALID", format!("Навык «{id}»: не удалось прочитать {}: {e}", path.display()), vec![path.to_string_lossy().to_string()], None);
            return info;
        }
    };
    if meta.len() > 2 * 1024 * 1024 {
        info.valid = false;
        info.error = Some("файл больше 2 МБ".into());
        issues.warn("SKILL_INVALID", format!("Навык «{id}»: файл больше 2 МБ, не проанализирован."), vec![path.to_string_lossy().to_string()], None);
        return info;
    }
    match fs::read_to_string(path) {
        Ok(raw) => match parse_skill_md(&raw) {
            Ok(parsed) => {
                info.display_name = parsed.name.unwrap_or_else(|| id.to_string());
                info.description = parsed.description.unwrap_or_default();
                info.auto_invoke = !parsed.disable_model_invocation;
                if info.description.trim().is_empty() {
                    info.valid = false;
                    info.error = Some("не указан description — модель не увидит навык".into());
                    issues.warn("SKILL_INVALID", format!("Навык «{id}»: отсутствует description во frontmatter — OpenCode не будет показывать его модели."), vec![path.to_string_lossy().to_string()], Some("Добавьте description во frontmatter SKILL.md."));
                }
            }
            Err(e) => {
                info.valid = false;
                info.error = Some(e.to_string());
                issues.warn("SKILL_INVALID", format!("Навык «{id}»: некорректный frontmatter ({e})."), vec![path.to_string_lossy().to_string()], None);
            }
        },
        Err(e) => {
            info.valid = false;
            info.error = Some(format!("не удалось прочитать: {e}"));
            issues.warn("SKILL_INVALID", format!("Навык «{id}»: не удалось прочитать файл ({e})."), vec![path.to_string_lossy().to_string()], None);
        }
    }
    info
}

fn scan_skill_root(root: &Path, scope: &str, origin: &str, base_precedence: u32, out: &mut Vec<SkillInfo>, issues: &mut IssueSink) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if ft.is_file() {
            let p = Path::new(&name);
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext != "md" || name == "SKILL.md" {
                continue;
            }
            let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            if id.is_empty() {
                continue;
            }
            let info = read_skill(&path, &id, scope, origin, "auto", &path, base_precedence + 8, false, issues);
            out.push(info);
        } else if ft.is_dir() {
            if name == "node_modules" {
                continue;
            }
            scan_skill_group(&path, 1, scope, origin, base_precedence, out, issues);
        }
    }
}

fn scan_skill_group(dir: &Path, depth: usize, scope: &str, origin: &str, base_precedence: u32, out: &mut Vec<SkillInfo>, issues: &mut IssueSink) {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else { return };
    if name.starts_with('.') {
        return;
    }
    let skill_md = dir.join("SKILL.md");
    if skill_md.is_file() {
        let info = read_skill(&skill_md, name, scope, origin, "auto", &skill_md, base_precedence, true, issues);
        out.push(info);
        return; // OpenCode does not search inside a skill directory for more skills.
    }
    if depth >= 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        let child_name = entry.file_name().to_string_lossy().to_string();
        if !ft.is_dir() || child_name.starts_with('.') || child_name == "node_modules" {
            continue;
        }
        scan_skill_group(&entry.path(), depth + 1, scope, origin, base_precedence, out, issues);
    }
}

// ---- Agents scanning ---------------------------------------------------------

fn split_frontmatter(raw: &str) -> Result<(Option<String>, String), String> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut lines = raw.lines();
    let Some(first) = lines.next() else {
        return Ok((None, raw.to_string()));
    };
    if first.trim() != "---" {
        return Ok((None, raw.to_string()));
    }
    let mut yaml = String::new();
    let mut body = String::new();
    let mut closed = false;
    let mut body_lines: Vec<&str> = Vec::new();
    for line in raw.lines().skip(1) {
        if !closed {
            if line.trim() == "---" || line.trim() == "..." {
                closed = true;
                continue;
            }
            yaml.push_str(line);
            yaml.push('\n');
        } else {
            body_lines.push(line);
        }
    }
    if !closed {
        return Err("незакрытый frontmatter (---)".into());
    }
    body.push_str(&body_lines.join("\n"));
    Ok((Some(yaml), body))
}

fn yaml_str(map: &serde_yaml::Mapping, key: &str) -> Option<String> {
    map.get(serde_yaml::Value::String(key.to_string()))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn yaml_bool(map: &serde_yaml::Mapping, key: &str) -> Option<bool> {
    map.get(serde_yaml::Value::String(key.to_string())).and_then(|v| v.as_bool())
}

fn parse_agent_markdown(path: &Path, root: &Path, scope: &str, legacy: bool, origin: &str, issues: &mut IssueSink) -> Option<AgentInfo> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > 2 * 1024 * 1024 {
        issues.warn("AGENT_INVALID", format!("Файл агента больше 2 МБ: {}", path.display()), vec![path.to_string_lossy().to_string()], None);
        return None;
    }
    let raw = match fs::read_to_string(path) {
        Ok(r) => r,
        Err(e) => {
            issues.warn("AGENT_INVALID", format!("Не удалось прочитать агента {}: {e}", path.display()), vec![path.to_string_lossy().to_string()], None);
            return None;
        }
    };
    let (yaml, body) = match split_frontmatter(&raw) {
        Ok(v) => v,
        Err(e) => {
            issues.warn("AGENT_INVALID", format!("Агент {}: {e}", path.display()), vec![path.to_string_lossy().to_string()], Some("Исправьте frontmatter агента."));
            return None;
        }
    };
    let rel = path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    let derived_id = rel.trim_end_matches(".md").to_string();
    let mut info = AgentInfo {
        id: derived_id.clone(),
        name: derived_id.clone(),
        description: String::new(),
        mode: if matches!(root.file_name().and_then(|n| n.to_str()), Some("mode") | Some("modes")) { "primary".into() } else { "primary".into() },
        scope: scope.to_string(),
        path: path.to_string_lossy().to_string(),
        origin: origin.to_string(),
        legacy,
        model: None,
        disabled: false,
        hidden: false,
        permissions_count: 0,
        has_system: !body.trim().is_empty(),
        valid: true,
        builtin: false,
        error: None,
    };
    if let Some(y) = yaml {
        let parsed: Result<serde_yaml::Value, _> = serde_yaml::from_str(&y);
        match parsed {
            Ok(serde_yaml::Value::Mapping(map)) => {
                if let Some(name) = yaml_str(&map, "name") {
                    info.id = name;
                    info.name = info.id.clone();
                }
                info.description = yaml_str(&map, "description").unwrap_or_default();
                if let Some(mode) = yaml_str(&map, "mode") {
                    info.mode = mode;
                }
                info.model = map
                    .get(serde_yaml::Value::String("model".into()))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                info.disabled = yaml_bool(&map, "disabled").or_else(|| yaml_bool(&map, "disable")).unwrap_or(false);
                info.hidden = yaml_bool(&map, "hidden").unwrap_or(false);
                if let Some(serde_yaml::Value::Sequence(seq)) =
                    map.get(serde_yaml::Value::String("permissions".into()))
                {
                    info.permissions_count = seq.len();
                }
                if legacy && (map.contains_key("permission") || map.contains_key("tools") || map.contains_key("temperature")) {
                    issues.info("AGENT_LEGACY_FIELDS", format!("Агент «{}» использует V1-поля (permission/tools/temperature); OpenCode V2 может игнорировать их. Рекомендуется перейти на permissions.", info.id), vec![info.path.clone()]);
                }
            }
            Ok(_) => {
                info.valid = false;
                info.error = Some("frontmatter должен быть объектом".into());
                issues.warn("AGENT_INVALID", format!("Агент {}: frontmatter должен быть объектом.", info.path), vec![info.path.clone()], None);
            }
            Err(e) => {
                info.valid = false;
                info.error = Some(format!("ошибка YAML: {e}"));
                issues.warn("AGENT_INVALID", format!("Агент {}: ошибка YAML frontmatter: {e}", info.path), vec![info.path.clone()], None);
            }
        }
    } else {
        issues.info("AGENT_NO_FRONTMATTER", format!("Агент «{}» без frontmatter: используются значения по умолчанию (mode: primary, ID из пути).", info.id), vec![info.path.clone()]);
    }
    Some(info)
}

fn scan_agent_root(root: &Path, scope: &str, legacy: bool, origin: &str, out: &mut Vec<AgentInfo>, issues: &mut IssueSink) {
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .min_depth(1)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(name.starts_with('.') || name == "node_modules")
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false) {
            if let Some(info) = parse_agent_markdown(path, root, scope, legacy, origin, issues) {
                out.push(info);
            }
        }
    }
}

fn parse_config_agent(id: &str, val: &Value, scope: &str, path: &Path, issues: &mut IssueSink) -> Option<AgentInfo> {
    let Some(obj) = val.as_object() else {
        issues.warn("AGENT_INVALID", format!("Агент «{id}» в {} должен быть объектом.", path.display()), vec![path.to_string_lossy().to_string()], None);
        return None;
    };
    let model = obj.get("model").and_then(format_model);
    let permissions_count = obj.get("permissions").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if obj.contains_key("permission") || obj.contains_key("tools") || obj.contains_key("prompt") {
        issues.info("AGENT_LEGACY_FIELDS", format!("Агент «{id}» в {} использует V1-поля (permission/tools/prompt); рекомендуется перейти на permissions/system.", path.display()), vec![path.to_string_lossy().to_string()]);
    }
    Some(AgentInfo {
        id: id.to_string(),
        name: id.to_string(),
        description: obj.get("description").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
        mode: obj.get("mode").and_then(|v| v.as_str()).unwrap_or("primary").to_string(),
        scope: scope.to_string(),
        path: path.to_string_lossy().to_string(),
        origin: "config".into(),
        legacy: false,
        model,
        disabled: obj.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false),
        hidden: obj.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false),
        permissions_count,
        has_system: obj.get("system").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false),
        valid: true,
        builtin: false,
        error: None,
    })
}

// ---- MCP ---------------------------------------------------------------------

fn parse_oauth(v: Option<&Value>) -> String {
    match v {
        None => "oauth".into(),
        Some(Value::Bool(false)) => "disabled".into(),
        Some(Value::Bool(true)) => "oauth".into(),
        Some(Value::Object(_)) => "configured".into(),
        _ => "unknown".into(),
    }
}

fn command_warning(cmd: &[String]) -> Option<String> {
    if cmd.is_empty() {
        return Some("не задана команда локального MCP-сервера".into());
    }
    let exe = cmd[0].rsplit(['/', '\\']).next().unwrap_or(&cmd[0]).to_ascii_lowercase();
    let shells = ["cmd", "cmd.exe", "powershell", "powershell.exe", "pwsh", "pwsh.exe", "bash", "bash.exe", "sh", "sh.exe", "wsl", "wsl.exe"];
    if shells.contains(&exe.as_str()) {
        let rest = cmd[1..].join(" ").to_ascii_lowercase();
        if rest.contains("-enc") || rest.contains("encodedcommand") || rest.contains(" -c ") || rest.starts_with("-c ") || rest.contains("/c ") || rest.contains("curl ") || rest.contains("wget ") {
            return Some("локальный сервер запускается через оболочку с динамической командой — проверьте аргументы перед подключением".into());
        }
    }
    if cmd.iter().any(|a| a.to_ascii_lowercase().contains("|")) {
        return Some("в команде есть символ конвейера — проверьте, что именно будет запущено".into());
    }
    None
}

fn remote_url_warning(url: &str) -> Option<String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Some("URL удалённого MCP-сервера должен начинаться с http:// или https://".into());
    }
    if url.starts_with("http://") {
        let lower = url.to_ascii_lowercase();
        let host_ok = lower.starts_with("http://localhost") || lower.starts_with("http://127.0.0.1") || lower.starts_with("http://[::1]");
        if !host_ok {
            return Some("удалённый MCP-сервер использует незашифрованный http:// (кроме localhost)".into());
        }
    }
    None
}

fn inspect_placeholders(value: &Value, config_path: &Path, server_warnings: &mut Vec<String>, issues: &mut IssueSink) {
    let mut strings = Vec::new();
    push_strings(value, &mut strings);
    let mut env_names: BTreeSet<String> = BTreeSet::new();
    let mut file_paths: BTreeSet<String> = BTreeSet::new();
    for s in &strings {
        for cap in env_regex().captures_iter(s) {
            env_names.insert(cap[1].to_string());
        }
        for cap in file_regex().captures_iter(s) {
            file_paths.insert(cap[1].trim().to_string());
        }
    }
    let cfg_str = config_path.to_string_lossy().to_string();
    for name in env_names {
        if std::env::var_os(&name).is_none() {
            let msg = format!("переменная окружения {name} не задана в окружении приложения");
            server_warnings.push(msg.clone());
            issues.warn("MCP_ENV_MISSING", format!("MCP: {msg}. Проверьте, что она задана для OpenCode/сервиса."), vec![cfg_str.clone()], Some("Добавьте переменную окружения или измените ссылку {env:...}."));
        }
    }
    for raw in file_paths {
        let p = if raw.starts_with("~/") || raw.starts_with("~\\") || raw == "~" {
            expand_tilde(&raw)
        } else {
            let p = PathBuf::from(&raw);
            if p.is_absolute() {
                p
            } else {
                config_path.parent().unwrap_or(Path::new(".")).join(p)
            }
        };
        if !p.is_file() {
            let msg = format!("файл для {{file:...}} не найден: {}", p.display());
            server_warnings.push(msg.clone());
            issues.warn("MCP_FILE_MISSING", format!("MCP: {msg}"), vec![cfg_str.clone()], Some("Проверьте путь в ссылке {file:...}."));
        }
    }
}

fn check_literal_secrets(name: &str, value: &Value, what: &str, config_path: &Path, server_warnings: &mut Vec<String>, issues: &mut IssueSink) {
    let Some(s) = value.as_str() else { return };
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.contains("{env:") || trimmed.contains("{file:") {
        return;
    }
    let bearer = trimmed.to_ascii_lowercase().starts_with("bearer ");
    if is_sensitive_key(name) || bearer {
        let msg = format!("значение {what} «{name}» похоже на секрет и хранится в JSON без {{env:...}}/{{file:...}}");
        server_warnings.push(msg.clone());
        issues.warn("MCP_SECRET_IN_CONFIG", format!("MCP: {msg}. Значение не показывается."), vec![config_path.to_string_lossy().to_string()], Some("Замените значение ссылкой {env:ИМЯ} или {file:путь}."));
    }
}

fn scan_mcp_config(cfg: &LoadedConfig, out: &mut Vec<McpInfo>, issues: &mut IssueSink) {
    let Some(mcp_val) = cfg.value.get("mcp") else { return };
    let Some(mcp_obj) = mcp_val.as_object() else {
        issues.warn("MCP_INVALID", "Поле mcp должно быть объектом.", vec![cfg.path.to_string_lossy().to_string()], None);
        return;
    };
    let cfg_str = cfg.path.to_string_lossy().to_string();
    let mut servers: Vec<(String, &Value, bool)> = Vec::new();
    let mut legacy = false;
    if let Some(Value::Object(map)) = mcp_obj.get("servers") {
        for (name, val) in map {
            servers.push((name.clone(), val, false));
        }
    }
    // V1 compatibility: direct entries under mcp (not "servers"/"timeout").
    if !mcp_obj.contains_key("servers") {
        for (name, val) in mcp_obj {
            if name == "timeout" || name == "servers" {
                continue;
            }
            if val.is_object() && (val.get("type").is_some() || val.get("command").is_some() || val.get("url").is_some()) {
                legacy = true;
                servers.push((name.clone(), val, true));
            }
        }
    }
    if legacy {
        issues.info("MCP_LEGACY_CONFIG", "MCP-серверы описаны в старом формате V1 (напрямую в mcp). OpenCode V2 читает его, но предпочтителен mcp.servers и disabled вместо enabled.", vec![cfg_str.clone()]);
    }
    for (name, val, is_legacy) in servers {
        let Some(obj) = val.as_object() else {
            issues.warn("MCP_INVALID", format!("MCP-сервер «{name}» должен быть объектом."), vec![cfg_str.clone()], None);
            continue;
        };
        let kind = obj
            .get("type")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| if obj.contains_key("command") { "local".into() } else if obj.contains_key("url") { "remote".into() } else { "unknown".into() });
        let disabled = obj.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false)
            || (is_legacy && obj.get("enabled").and_then(|v| v.as_bool()) == Some(false));
        let codemode = obj.get("codemode").and_then(|v| v.as_bool()).unwrap_or(true);
        let mut warnings: Vec<String> = Vec::new();
        let mut command = None;
        let mut cwd = None;
        let mut env_names: Vec<String> = Vec::new();
        let mut url = None;
        let mut header_names: Vec<String> = Vec::new();

        if kind == "local" {
            let raw_cmd: Vec<String> = obj
                .get("command")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if let Some(w) = command_warning(&raw_cmd) {
                warnings.push(w.clone());
                issues.warn("MCP_COMMAND_RISK", format!("MCP «{name}»: {w}."), vec![cfg_str.clone()], Some("Проверьте команду и аргументы; сервер не запускается при просмотре."));
            }
            command = Some(mask_command(&raw_cmd));
            cwd = obj.get("cwd").and_then(|v| v.as_str()).map(String::from);
            if let Some(Value::Object(env)) = obj.get("environment") {
                for (k, v) in env {
                    env_names.push(k.clone());
                    check_literal_secrets(k, v, "переменной окружения", &cfg.path, &mut warnings, issues);
                }
            }
        } else if kind == "remote" {
            let raw_url = obj.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if raw_url.is_empty() {
                warnings.push("не указан URL удалённого MCP-сервера".into());
                issues.warn("MCP_INVALID", format!("MCP «{name}»: не указан url."), vec![cfg_str.clone()], None);
            } else {
                if let Some(w) = remote_url_warning(raw_url) {
                    warnings.push(w.clone());
                    issues.warn("MCP_INSECURE_URL", format!("MCP «{name}»: {w}."), vec![cfg_str.clone()], None);
                }
                url = Some(sanitize_url(raw_url));
            }
            if let Some(Value::Object(headers)) = obj.get("headers") {
                for (k, v) in headers {
                    header_names.push(k.clone());
                    check_literal_secrets(k, v, "заголовка", &cfg.path, &mut warnings, issues);
                }
            }
        } else {
            warnings.push("не указан тип сервера (local/remote)".into());
            issues.warn("MCP_INVALID", format!("MCP «{name}»: не указан тип type (local или remote)."), vec![cfg_str.clone()], None);
        }
        if kind == "local" && command.as_ref().map(|c| c.is_empty()).unwrap_or(true) && !obj.contains_key("command") {
            // already reported by command_warning
        }
        inspect_placeholders(val, &cfg.path, &mut warnings, issues);
        if is_legacy {
            warnings.push("используется устаревший формат V1".into());
        }
        out.push(McpInfo {
            name: name.clone(),
            kind,
            scope: cfg.scope.clone(),
            config_path: cfg_str.clone(),
            disabled,
            codemode,
            command,
            cwd,
            env_names,
            url,
            header_names,
            oauth: parse_oauth(obj.get("oauth")),
            pool: obj.get("pool").and_then(|v| v.as_bool()),
            protocol: obj.get("protocol").and_then(|v| v.as_str()).map(String::from),
            legacy: is_legacy,
            warnings,
        });
    }
}

// ---- Rules -------------------------------------------------------------------

fn add_rule_file(path: &Path, scope: &str, kind: &str, source: &str, detail: Option<String>, rules: &mut Vec<RuleInfo>, contents: &mut Vec<(String, String)>) -> bool {
    if !path.is_file() {
        return false;
    }
    let meta = fs::metadata(path).ok();
    let size_bytes = meta.as_ref().map(|m| m.len());
    rules.push(RuleInfo {
        path: path.to_string_lossy().to_string(),
        scope: scope.to_string(),
        kind: kind.to_string(),
        source: source.to_string(),
        exists: Some(true),
        detail,
        size_bytes,
    });
    if let Some(size) = size_bytes {
        if size <= 512 * 1024 {
            if let Ok(raw) = fs::read_to_string(path) {
                contents.push((path.to_string_lossy().to_string(), raw));
            }
        }
    }
    true
}

fn add_instruction_entry(raw: &str, cfg: &LoadedConfig, project: Option<&Path>, config_dir: &Path, rules: &mut Vec<RuleInfo>, contents: &mut Vec<(String, String)>) {
    let cfg_str = cfg.path.to_string_lossy().to_string();
    if raw.starts_with("http://") || raw.starts_with("https://") {
        rules.push(RuleInfo {
            path: sanitize_url(raw),
            scope: cfg.scope.clone(),
            kind: "instruction".into(),
            source: "config".into(),
            exists: None,
            detail: Some("URL-инструкция не проверяется офлайн".into()),
            size_bytes: None,
        });
        return;
    }
    let has_glob = raw.contains('*') || raw.contains('?') || raw.contains('[');
    let resolved = if raw.starts_with("~/") || raw.starts_with("~\\") || raw == "~" {
        expand_tilde(raw)
    } else {
        let p = PathBuf::from(raw);
        if p.is_absolute() {
            p
        } else if let Some(proj) = project {
            proj.join(p)
        } else {
            config_dir.join(p)
        }
    };
    if has_glob {
        rules.push(RuleInfo {
            path: resolved.to_string_lossy().to_string(),
            scope: cfg.scope.clone(),
            kind: "instruction".into(),
            source: "config".into(),
            exists: None,
            detail: Some(format!("glob-шаблон из {} (не раскрывается в отчёте)", cfg.path.display())),
            size_bytes: None,
        });
        return;
    }
    let exists = resolved.is_file();
    let size_bytes = fs::metadata(&resolved).ok().filter(|m| m.is_file()).map(|m| m.len());
    rules.push(RuleInfo {
        path: resolved.to_string_lossy().to_string(),
        scope: cfg.scope.clone(),
        kind: "instruction".into(),
        source: "config".into(),
        exists: Some(exists),
        detail: Some(format!("из {}", cfg_str)),
        size_bytes,
    });
    if exists {
        if let Some(size) = size_bytes {
            if size <= 512 * 1024 {
                if let Ok(raw) = fs::read_to_string(&resolved) {
                    contents.push((resolved.to_string_lossy().to_string(), raw));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn inventory_detects_skills_agents_mcp_and_conflicts() {
        let d = tempfile::tempdir().unwrap();
        let global = d.path().join("global");
        let project = d.path().join("project");
        let home = d.path().join("home");
        fs::create_dir_all(&home).unwrap();
        write(
            &global.join("skills/demo/SKILL.md"),
            "---\nname: Demo\ndescription: Global demo\n---\nbody",
        );
        write(
            &project.join(".opencode/skills/demo/SKILL.md"),
            "---\nname: Demo Project\ndescription: Project demo\n---\nbody",
        );
        write(&project.join(".opencode/skills/flat-skill.md"), "---\nname: Flat\ndescription: Flat skill\n---\nbody");
        write(
            &global.join("agents/reviewer.md"),
            "---\ndescription: Reviews code\nmode: subagent\npermissions:\n  - action: edit\n    resource: '*'\n    effect: deny\n---\nReview carefully.",
        );
        write(
            &global.join("opencode.jsonc"),
            r#"{
                // comment
                "mcp": {
                    "servers": {
                        "docs": { "type": "remote", "url": "https://example.com/mcp?token=secret", "headers": { "Authorization": "Bearer plain-secret" } }
                    }
                },
                "instructions": ["INSTRUCTIONS.md", "https://example.com/rules.md"],
            }"#,
        );
        write(&project.join("INSTRUCTIONS.md"), "Always run the tests before committing changes.\n");
        write(&global.join("AGENTS.md"), "Always run the tests before committing changes.\n");
        let report = build_inventory_at(Some(&project), &home, &global, None).unwrap();

        assert_eq!(report.skills.len(), 3);
        let demo: Vec<_> = report.skills.iter().filter(|s| s.id == "demo").collect();
        assert_eq!(demo.len(), 2);
        assert!(demo.iter().any(|s| s.scope == "project" && s.winner));
        assert!(demo.iter().any(|s| s.scope == "global" && !s.winner));
        assert!(report.skills.iter().any(|s| s.id == "flat-skill"));
        assert!(report.issues.iter().any(|i| i.code == "SKILL_DUPLICATE"));
        assert_eq!(report.agents.len(), 1);
        assert_eq!(report.agents[0].id, "reviewer");
        assert_eq!(report.agents[0].permissions_count, 1);
        assert_eq!(report.mcp.len(), 1);
        let mcp = &report.mcp[0];
        assert_eq!(mcp.name, "docs");
        assert!(mcp.url.as_deref().unwrap_or_default().find("token=").is_none());
        assert!(mcp.warnings.iter().any(|w| w.contains("секрет")));
        assert!(report.issues.iter().any(|i| i.code == "MCP_SECRET_IN_CONFIG"));
        assert!(report.rules.iter().any(|r| r.kind == "agents_md"));
        assert!(report.rules.iter().any(|r| r.kind == "claude_md") == false);
        assert!(report.rules.iter().any(|r| r.path.ends_with("INSTRUCTIONS.md") && r.exists == Some(true)));
        assert!(report.issues.iter().any(|i| i.code == "RULE_DUPLICATE_LINE"));
    }

    #[test]
    #[ignore = "reads the current user's real OpenCode configuration; read-only smoke test"]
    fn real_config_readonly_smoke() {
        let report = build_inventory(None).expect("inventory of real config");
        println!(
            "configs={} skills={} agents={} mcp={} rules={} issues={}",
            report.config_files.len(),
            report.skills.len(),
            report.agents.len(),
            report.mcp.len(),
            report.rules.len(),
            report.issues.len()
        );
        assert!(!report.global_config_dir.is_empty());
        assert!(!report.config_files.is_empty(), "expected at least global opencode.json");
        assert!(report.mcp.iter().any(|m| m.name == "browse"));
    }

    #[test]
    fn reports_invalid_config_and_autoinvoke_flag() {
        let d = tempfile::tempdir().unwrap();
        let global = d.path().join("global");
        let home = d.path().join("home");
        fs::create_dir_all(&home).unwrap();
        write(&global.join("opencode.json"), "{ \"mcp\": ");
        write(
            &global.join("skills/auto/SKILL.md"),
            "---\nname: Auto\ndescription: Demo\nmetadata:\n  opencode/autoinvoke: false\n---\nbody",
        );
        let report = build_inventory_at(None, &home, &global, None).unwrap();
        assert!(report.issues.iter().any(|i| i.code == "CONFIG_INVALID" && i.severity == "critical"));
        let auto = report.skills.iter().find(|s| s.id == "auto").unwrap();
        assert!(!auto.auto_invoke);
    }
}
