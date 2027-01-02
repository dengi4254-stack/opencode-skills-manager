//! MCP catalog and safe editing of `mcp.servers` in opencode.json(c).
//! Only the `mcp.servers` value is normalized; comments and formatting outside
//! that value are preserved. Every write is backed up and atomic.

use crate::jsonc::parse_jsonc;
use crate::manage::{create_file_backup, SavedFileOutcome};
use ocsm_core::paths::resolve_global_config_dir;
use ocsm_core::util::atomic_write_string;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const MCP_CATALOG_JSON: &str = include_str!("../mcp-catalog.json");

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct McpCatalog {
    pub schema_version: u32,
    pub generated_at: String,
    pub servers: Vec<McpCatalogEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct McpCatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub repo: String,
    pub repo_url: String,
    pub stars: Option<u32>,
    pub license: String,
    pub kind: String,
    #[serde(default)]
    pub command: Vec<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub oauth: bool,
    #[serde(default)]
    pub env: Vec<McpCatalogEnv>,
    pub docs_url: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub category: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct McpCatalogEnv {
    pub name: String,
    pub description: String,
    pub required: bool,
}

pub fn mcp_catalog() -> McpCatalog {
    serde_json::from_str(MCP_CATALOG_JSON).expect("bundled MCP catalog must be valid")
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct KeyValue {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInput {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub codemode: bool,
    #[serde(default)]
    pub pool: Option<bool>,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub command: Vec<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub oauth: bool,
    #[serde(default)]
    pub env: Vec<KeyValue>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Users/Default"))
}

fn config_dir() -> PathBuf {
    let home = home_dir();
    let xdg = std::env::var("XDG_CONFIG_HOME").ok();
    let occ = std::env::var("OPENCODE_CONFIG_DIR").ok();
    resolve_global_config_dir(&home, xdg.as_deref(), occ.as_deref())
}

fn project_root(project_path: Option<&str>) -> Result<Option<PathBuf>, String> {
    match project_path.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(p) => {
            let path = PathBuf::from(p);
            if !path.is_dir() {
                return Err(format!("папка проекта не найдена: {}", path.display()));
            }
            Ok(Some(fs::canonicalize(&path).unwrap_or(path)))
        }
    }
}

/// Pick the effective existing config file, or the path for a new one.
fn config_target(project: Option<&Path>, scope: &str) -> Result<PathBuf, String> {
    let mut existing: Vec<PathBuf> = Vec::new();
    match scope {
        "global" => {
            let cfg = config_dir();
            existing.push(cfg.join("opencode.json"));
            existing.push(cfg.join("opencode.jsonc"));
            for p in &existing {
                if p.is_file() {
                    return Ok(p.clone());
                }
            }
            Ok(existing[0].clone())
        }
        "project" => {
            let p = project.ok_or_else(|| "для проектного MCP выберите папку проекта".to_string())?;
            existing.push(p.join(".opencode").join("opencode.json"));
            existing.push(p.join(".opencode").join("opencode.jsonc"));
            existing.push(p.join("opencode.json"));
            existing.push(p.join("opencode.jsonc"));
            for path in &existing {
                if path.is_file() {
                    return Ok(path.clone());
                }
            }
            Ok(p.join("opencode.json"))
        }
        _ => Err("область должна быть global или project".into()),
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["token", "secret", "password", "passwd", "api_key", "api-key", "apikey", "authorization", "cookie", "credential", "access_key", "private_key"]
        .iter()
        .any(|w| k.contains(w))
}

fn validate_kv_list(list: &[KeyValue], what: &str, valid_name: fn(&str) -> bool) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for (i, kv) in list.iter().enumerate() {
        let name = kv.name.trim();
        if name.is_empty() {
            return Err(format!("{what}[{i}]: укажите имя"));
        }
        if !valid_name(name) {
            return Err(format!("{what}[{i}]: некорректное имя «{name}»"));
        }
        if !seen.insert(name.to_string()) {
            return Err(format!("{what}: имя «{name}» указано дважды"));
        }
        let value = kv.value.trim();
        if is_sensitive_key(name) && !value.is_empty() && !value.contains("{env:") && !value.contains("{file:") {
            return Err(format!(
                "{what} «{name}»: не храните секрет в JSON. Укажите {{env:ИМЯ_ПЕРЕМЕННОЙ}} или {{file:путь_к_файлу}}."
            ));
        }
        if value.contains('\n') || value.contains('\r') {
            return Err(format!("{what} «{name}»: значение не должно содержать переводы строк"));
        }
    }
    Ok(())
}

fn env_name_ok(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else { return false };
    (first.is_ascii_alphabetic() || first == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn header_name_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '#'))
}

fn validate_input(input: &McpServerInput) -> Result<(), String> {
    let name = input.name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err("имя MCP-сервера должно быть от 1 до 64 символов".into());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
        return Err("имя MCP-сервера: допустимы латинские буквы, цифры, _, -, .".into());
    }
    if input.kind == "local" {
        if input.command.iter().all(|c| c.trim().is_empty()) || input.command.is_empty() {
            return Err("для локального MCP укажите команду и аргументы".into());
        }
        if input.command[0].trim().is_empty() {
            return Err("первый элемент команды не должен быть пустым".into());
        }
        validate_kv_list(&input.env, "environment", env_name_ok)?;
    } else if input.kind == "remote" {
        let url = input.url.as_deref().unwrap_or("").trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("URL удалённого MCP должен начинаться с https:// или http://".into());
        }
        if url.chars().any(|c| c.is_whitespace()) {
            return Err("URL не должен содержать пробелы".into());
        }
        validate_kv_list(&input.headers, "headers", header_name_ok)?;
    } else {
        return Err("тип MCP должен быть local или remote".into());
    }
    if let Some(p) = input.protocol.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if !matches!(p, "auto" | "legacy" | "2026-07-28") {
            return Err("protocol должен быть auto, legacy или 2026-07-28".into());
        }
    }
    Ok(())
}

fn kv_to_object(list: &[KeyValue]) -> Value {
    let mut map = Map::new();
    for kv in list {
        map.insert(kv.name.trim().to_string(), Value::String(kv.value.clone()));
    }
    Value::Object(map)
}

fn kv_from_object(obj: &Map<String, Value>) -> Vec<KeyValue> {
    obj.iter()
        .map(|(k, v)| KeyValue {
            name: k.clone(),
            value: match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            },
        })
        .collect()
}

fn build_server_value(input: &McpServerInput, existing: Option<&Value>) -> Value {
    let mut obj = existing.and_then(|v| v.as_object()).cloned().unwrap_or_default();
    obj.insert("type".into(), Value::String(input.kind.clone()));
    obj.insert("disabled".into(), Value::Bool(input.disabled));
    obj.insert("codemode".into(), Value::Bool(input.codemode));
    if let Some(pool) = input.pool {
        obj.insert("pool".into(), Value::Bool(pool));
    } else {
        obj.remove("pool");
    }
    match input.protocol.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => {
            obj.insert("protocol".into(), Value::String(p.to_string()));
        }
        None => {
            obj.remove("protocol");
        }
    }
    if input.kind == "local" {
        obj.insert(
            "command".into(),
            Value::Array(
                input
                    .command
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| Value::String(s.to_string()))
                    .collect(),
            ),
        );
        match input.cwd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => {
                obj.insert("cwd".into(), Value::String(c.to_string()));
            }
            None => {
                obj.remove("cwd");
            }
        }
        if input.env.is_empty() {
            obj.remove("environment");
        } else {
            obj.insert("environment".into(), kv_to_object(&input.env));
        }
        obj.remove("url");
        obj.remove("headers");
        obj.remove("oauth");
    } else {
        obj.insert("url".into(), Value::String(input.url.as_deref().unwrap_or("").trim().to_string()));
        if input.headers.is_empty() {
            obj.remove("headers");
        } else {
            obj.insert("headers".into(), kv_to_object(&input.headers));
        }
        obj.remove("command");
        obj.remove("cwd");
        obj.remove("environment");
        if input.oauth {
            obj.remove("oauth");
        } else {
            obj.insert("oauth".into(), Value::Bool(false));
        }
    }
    Value::Object(obj)
}

fn input_from_value(name: &str, obj: &Map<String, Value>) -> McpServerInput {
    let kind = obj
        .get("type")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| if obj.contains_key("command") { "local".into() } else if obj.contains_key("url") { "remote".into() } else { "local".into() });
    McpServerInput {
        name: name.to_string(),
        kind,
        disabled: obj.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false),
        codemode: obj.get("codemode").and_then(|v| v.as_bool()).unwrap_or(true),
        pool: obj.get("pool").and_then(|v| v.as_bool()),
        protocol: obj.get("protocol").and_then(|v| v.as_str()).map(String::from),
        command: obj
            .get("command")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        cwd: obj.get("cwd").and_then(|v| v.as_str()).map(String::from),
        url: obj.get("url").and_then(|v| v.as_str()).map(String::from),
        oauth: !matches!(obj.get("oauth"), Some(Value::Bool(false))),
        env: obj.get("environment").and_then(|v| v.as_object()).map(kv_from_object).unwrap_or_default(),
        headers: obj.get("headers").and_then(|v| v.as_object()).map(kv_from_object).unwrap_or_default(),
    }
}

// ---- JSONC span helpers ------------------------------------------------------

fn skip_trivia(chars: &[char], mut i: usize) -> usize {
    loop {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        break;
    }
    i
}

fn scan_string_end(chars: &[char], start: usize) -> Result<usize, String> {
    if chars.get(start) != Some(&'"') {
        return Err("ожидалась строка JSON".into());
    }
    let mut i = start + 1;
    let mut escaped = false;
    while i < chars.len() {
        let c = chars[i];
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return Ok(i + 1);
        }
        i += 1;
    }
    Err("незакрытая строка JSON".into())
}

fn scan_value_end(chars: &[char], start: usize) -> Result<usize, String> {
    let i = skip_trivia(chars, start);
    match chars.get(i) {
        Some('"') => scan_string_end(chars, i),
        Some('{') | Some('[') => {
            let open = chars[i];
            let close = if open == '{' { '}' } else { ']' };
            let mut depth = 0usize;
            let mut j = i;
            while j < chars.len() {
                let c = chars[j];
                if c == '"' {
                    j = scan_string_end(chars, j)?;
                    continue;
                }
                if c == '/' && j + 1 < chars.len() && (chars[j + 1] == '/' || chars[j + 1] == '*') {
                    j = skip_trivia(chars, j);
                    continue;
                }
                if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(j + 1);
                    }
                }
                j += 1;
            }
            Err("незакрытый объект/массив JSON".into())
        }
        Some(_) => {
            let mut j = i;
            while j < chars.len() && !matches!(chars[j], ',' | '}' | ']' | ' ' | '\t' | '\r' | '\n') {
                j += 1;
            }
            Ok(j)
        }
        None => Err("неожиданный конец JSON".into()),
    }
}

struct PropSpan {
    value_start: usize,
    value_end: usize,
}

fn find_property_chars(chars: &[char], obj_open: usize, key: &str) -> Result<Option<PropSpan>, String> {
    if chars.get(obj_open) != Some(&'{') {
        return Err("ожидался JSON-объект".into());
    }
    let mut i = skip_trivia(chars, obj_open + 1);
    if chars.get(i) == Some(&'}') {
        return Ok(None);
    }
    loop {
        if chars.get(i) != Some(&'"') {
            return Err("повреждён JSON: ожидалось имя свойства".into());
        }
        let key_end = scan_string_end(chars, i)?;
        let key_str: String = chars[i..key_end].iter().collect();
        let parsed_key: String = serde_json::from_str(&key_str).map_err(|e| format!("повреждён JSON: {e}"))?;
        i = skip_trivia(chars, key_end);
        if chars.get(i) != Some(&':') {
            return Err("повреждён JSON: ожидалось ':'".into());
        }
        i = skip_trivia(chars, i + 1);
        let value_start = i;
        let value_end = scan_value_end(chars, i)?;
        if parsed_key == key {
            return Ok(Some(PropSpan { value_start, value_end }));
        }
        i = skip_trivia(chars, value_end);
        match chars.get(i) {
            Some(',') => {
                i = skip_trivia(chars, i + 1);
            }
            Some('}') => return Ok(None),
            _ => return Err("повреждён JSON: ожидалась ',' или '}'".into()),
        }
    }
}

fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn line_indent(text: &str, char_index: usize) -> usize {
    let byte = char_to_byte(text, char_index);
    let line_start = text[..byte].rfind('\n').map(|p| p + 1).unwrap_or(0);
    text[line_start..byte]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum()
}

fn pretty_indented(value: &Value, indent: usize) -> String {
    let raw = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    let pad = " ".repeat(indent);
    let mut out = String::new();
    for (idx, line) in raw.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
            out.push_str(&pad);
        }
        out.push_str(line);
    }
    out
}

fn insert_property_into_object(text: &str, obj_open_char: usize, key: &str, value_json: &str) -> Result<String, String> {
    let chars: Vec<char> = text.chars().collect();
    let end = scan_value_end(&chars, obj_open_char)?;
    let close_char = end - 1;
    if chars.get(close_char) != Some(&'}') {
        return Err("ожидался закрывающий '}'".into());
    }
    let after_open = skip_trivia(&chars, obj_open_char + 1);
    let empty = chars.get(after_open) == Some(&'}');
    let obj_indent = line_indent(text, obj_open_char);
    let inner_indent = obj_indent + 2;
    let key_json = serde_json::to_string(key).map_err(|e| e.to_string())?;
    let pad = " ".repeat(inner_indent);
    let obj_pad = " ".repeat(obj_indent);
    let snippet = if empty {
        format!("\n{pad}{key_json}: {value_json}\n{obj_pad}")
    } else {
        format!(",\n{pad}{key_json}: {value_json}\n{obj_pad}")
    };
    let close_byte = char_to_byte(text, close_char);
    Ok(format!("{}{}{}", &text[..close_byte], snippet, &text[close_byte..]))
}

fn root_object_open(text: &str) -> Result<usize, String> {
    let chars: Vec<char> = text.chars().collect();
    let i = skip_trivia(&chars, 0);
    if chars.get(i) != Some(&'{') {
        return Err("корень opencode.json(c) должен быть JSON-объектом".into());
    }
    Ok(i)
}

/// Apply an edit to `mcp.servers` preserving all text outside that value.
fn edit_mcp_servers(text: &str, f: impl FnOnce(&mut Map<String, Value>) -> Result<(), String>) -> Result<String, String> {
    let value = parse_jsonc(text)?;
    if !value.is_object() {
        return Err("корень opencode.json(c) должен быть JSON-объектом".into());
    }
    let root_open = root_object_open(text)?;
    let chars: Vec<char> = text.chars().collect();
    let root_span = if text.trim().is_empty() {
        None
    } else {
        match find_property_chars(&chars, root_open, "mcp")? {
            Some(span) => Some(span),
            None => None,
        }
    };
    match root_span {
        Some(mcp_span) => {
            let mcp_open_byte = char_to_byte(text, mcp_span.value_start);
            let mcp_slice = &text[mcp_open_byte..char_to_byte(text, mcp_span.value_end)];
            if !mcp_slice.trim_start().starts_with('{') {
                return Err("поле mcp в opencode.json(c) должно быть объектом".into());
            }
            let servers_span = find_property_chars(&chars, mcp_span.value_start, "servers")?;
            if let Some(servers_span) = servers_span {
                let sv_byte = char_to_byte(text, servers_span.value_start);
                let se_byte = char_to_byte(text, servers_span.value_end);
                let mut servers_val = parse_jsonc(&text[sv_byte..se_byte])?;
                let obj = servers_val
                    .as_object_mut()
                    .ok_or_else(|| "mcp.servers должен быть объектом".to_string())?;
                f(obj)?;
                let indent = line_indent(text, servers_span.value_start);
                let formatted = pretty_indented(&Value::Object(obj.clone()), indent);
                Ok(format!("{}{}{}", &text[..sv_byte], formatted, &text[se_byte..]))
            } else {
                let mcp_val = parse_jsonc(mcp_slice)?;
                if let Some(obj) = mcp_val.as_object() {
                    if obj.keys().any(|k| k != "timeout") {
                        return Err("MCP настроен в старом формате V1 (напрямую в mcp). Автоматическое редактирование такого файла отключено — преобразуйте его в mcp.servers вручную.".into());
                    }
                }
                let mut map = Map::new();
                f(&mut map)?;
                let servers = Value::Object(map);
                let child_indent = line_indent(text, mcp_span.value_start) + 2;
                let formatted = pretty_indented(&servers, child_indent);
                insert_property_into_object(text, mcp_span.value_start, "servers", &formatted)
            }
        }
        None => {
            let mut map = Map::new();
            f(&mut map)?;
            let mut mcp = Map::new();
            mcp.insert("servers".into(), Value::Object(map));
            let child_indent = line_indent(text, root_open) + 2;
            let formatted = pretty_indented(&Value::Object(mcp), child_indent);
            insert_property_into_object(text, root_open, "mcp", &formatted)
        }
    }
}

fn write_config(
    data_dir: &Path,
    project: Option<&Path>,
    scope: &str,
    target: &Path,
    previous: Option<&str>,
    new_text: &str,
) -> Result<SavedFileOutcome, String> {
    let created = previous.is_none();
    let action = if created { "create" } else { "update" };
    let backup = create_file_backup(
        data_dir,
        "config",
        action,
        target,
        scope,
        project,
        previous,
        Some(new_text.len() as u64),
    )?;
    if let Err(e) = atomic_write_string(target, new_text) {
        let _ = fs::remove_dir_all(data_dir.join("file_backups").join(&backup.id));
        return Err(format!("не удалось сохранить opencode.json(c): {e}"));
    }
    Ok(SavedFileOutcome {
        path: target.to_string_lossy().to_string(),
        backup_id: backup.id,
        created,
    })
}

fn load_or_template(target: &Path) -> Result<(Option<String>, String), String> {
    if target.is_file() {
        let raw = fs::read_to_string(target).map_err(|e| format!("не удалось прочитать {}: {e}", target.display()))?;
        parse_jsonc(&raw).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok((Some(raw.clone()), raw))
    } else {
        Ok((None, "{\n  \"$schema\": \"https://opencode.ai/config.json\"\n}\n".to_string()))
    }
}

pub fn save_mcp_server(
    data_dir: &Path,
    project_path: Option<&str>,
    scope: &str,
    original_name: Option<&str>,
    input: &McpServerInput,
) -> Result<SavedFileOutcome, String> {
    validate_input(input)?;
    let project = project_root(project_path)?;
    let target = config_target(project.as_deref(), scope)?;
    let (previous, raw) = load_or_template(&target)?;
    let name = input.name.trim().to_string();
    let original = original_name.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let edited = edit_mcp_servers(&raw, |servers| {
        if original.is_none() && servers.contains_key(&name) {
            return Err(format!("MCP-сервер «{name}» уже настроен в этой области"));
        }
        if let Some(orig) = &original {
            if orig != &name && servers.contains_key(&name) {
                return Err(format!("MCP-сервер «{name}» уже существует"));
            }
            if !servers.contains_key(orig) {
                return Err(format!("MCP-сервер «{orig}» не найден в {}", target.display()));
            }
        }
        let existing = original.as_ref().and_then(|o| servers.get(o)).cloned();
        let value = build_server_value(input, existing.as_ref());
        if let Some(orig) = &original {
            if orig != &name {
                servers.remove(orig);
            }
        }
        servers.insert(name.clone(), value);
        Ok(())
    })?;
    write_config(data_dir, project.as_deref(), scope, &target, previous.as_deref(), &edited)
}

pub fn delete_mcp_server(
    data_dir: &Path,
    project_path: Option<&str>,
    scope: &str,
    name: &str,
) -> Result<SavedFileOutcome, String> {
    let project = project_root(project_path)?;
    let target = config_target(project.as_deref(), scope)?;
    let (previous, raw) = load_or_template(&target)?;
    if previous.is_none() {
        return Err("конфигурация OpenCode не найдена".into());
    }
    let edited = edit_mcp_servers(&raw, |servers| {
        if servers.remove(name).is_none() {
            return Err(format!("MCP-сервер «{name}» не найден в {}", target.display()));
        }
        Ok(())
    })?;
    write_config(data_dir, project.as_deref(), scope, &target, previous.as_deref(), &edited)
}

pub fn set_mcp_disabled(
    data_dir: &Path,
    project_path: Option<&str>,
    scope: &str,
    name: &str,
    disabled: bool,
) -> Result<SavedFileOutcome, String> {
    let project = project_root(project_path)?;
    let target = config_target(project.as_deref(), scope)?;
    let (previous, raw) = load_or_template(&target)?;
    if previous.is_none() {
        return Err("конфигурация OpenCode не найдена".into());
    }
    let edited = edit_mcp_servers(&raw, |servers| {
        let Some(val) = servers.get_mut(name) else {
            return Err(format!("MCP-сервер «{name}» не найден"));
        };
        let obj = val.as_object_mut().ok_or_else(|| "запись MCP повреждена".to_string())?;
        obj.insert("disabled".into(), Value::Bool(disabled));
        Ok(())
    })?;
    write_config(data_dir, project.as_deref(), scope, &target, previous.as_deref(), &edited)
}

pub fn read_mcp_server(project_path: Option<&str>, scope: &str, name: &str) -> Result<McpServerInput, String> {
    let project = project_root(project_path)?;
    let target = config_target(project.as_deref(), scope)?;
    let raw = fs::read_to_string(&target).map_err(|_| "конфигурация OpenCode не найдена".to_string())?;
    let value = parse_jsonc(&raw)?;
    let server = value
        .get("mcp")
        .and_then(|m| m.get("servers"))
        .and_then(|s| s.get(name))
        .or_else(|| value.get("mcp").and_then(|m| m.get(name)))
        .ok_or_else(|| format!("MCP-сервер «{name}» не найден в {}", target.display()))?;
    let obj = server.as_object().ok_or_else(|| "запись MCP повреждена".to_string())?;
    Ok(input_from_value(name, obj))
}

fn output_char_limit(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(limit).collect();
        out.push_str("\n… (вывод обрезан)");
        out
    }
}

/// Explicit MCP diagnostic: runs `opencode mcp list --standalone` with timeout.
/// Never called automatically by inventory/card views.
pub fn run_mcp_diagnostics(project_path: Option<&str>) -> Result<String, String> {
    let home = home_dir();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let mut candidates = ocsm_core::paths::opencode_cli_candidates(&home, local.as_deref());
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["opencode.exe", "opencode-cli.exe", "opencode.cmd", "opencode.bat"] {
                let p = dir.join(name);
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    let binaries: Vec<(PathBuf, bool)> = candidates
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| {
            let is_cmd = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
                .unwrap_or(false);
            (p, is_cmd)
        })
        .collect();
    let Some((cli, is_cmd)) = binaries.first().cloned() else {
        return Err("OpenCode CLI не найден. Диагностика доступна только при установленном OpenCode.".into());
    };
    let mut cmd = if is_cmd {
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(&cli).args(["mcp", "list", "--standalone"]);
        c
    } else {
        let mut c = std::process::Command::new(&cli);
        c.args(["mcp", "list", "--standalone"]);
        c
    };
    if let Some(p) = project_path.map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(p);
        if path.is_dir() {
            cmd.current_dir(path);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("не удалось запустить OpenCode CLI: {e}"))?;
    let started = std::time::Instant::now();
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if started.elapsed() > std::time::Duration::from_secs(25) {
                    let _ = child.kill();
                    timed_out = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(format!("ошибка ожидания OpenCode CLI: {e}")),
        }
    }
    let output = child.wait_with_output().map_err(|e| format!("не удалось получить вывод OpenCode CLI: {e}"))?;
    let mut text = String::new();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    let err = String::from_utf8_lossy(&output.stderr);
    if !err.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&err);
    }
    let mut text = output_char_limit(text.trim(), 24_000);
    if timed_out {
        text.push_str("\n\nПревышено время ожидания (25 с): OpenCode мог запускать MCP-серверы. Проверьте список вручную.");
    } else if text.trim().is_empty() {
        text = format!("OpenCode CLI завершился без вывода (код {:?}).", output.status.code());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input_for(name: &str) -> McpServerInput {
        McpServerInput {
            name: name.into(),
            kind: "local".into(),
            disabled: false,
            codemode: true,
            pool: None,
            protocol: None,
            command: vec!["npx".into(), "-y".into(), "example-mcp".into()],
            cwd: None,
            url: None,
            oauth: false,
            env: vec![KeyValue { name: "API_KEY".into(), value: "{env:MY_API_KEY}".into() }],
            headers: vec![],
        }
    }

    #[test]
    fn edits_mcp_servers_preserving_comments_and_other_keys() {
        let raw = r#"{
  // my provider config stays intact
  "model": "opencode/gpt-5",
  "mcp": {
    "timeout": { "startup": 30000 },
    "servers": {
      // existing server comment
      "old": { "type": "remote", "url": "https://example.com/mcp" }
    }
  },
  "instructions": ["AGENTS.md"]
}"#;
        let edited = edit_mcp_servers(raw, |servers| {
            servers.insert("demo".into(), build_server_value(&input_for("demo"), None));
            servers.remove("old");
            Ok(())
        })
        .unwrap();
        assert!(edited.contains("// my provider config stays intact"));
        assert!(edited.contains("\"timeout\""));
        assert!(edited.contains("\"model\": \"opencode/gpt-5\""));
        assert!(edited.contains("\"demo\""));
        assert!(!edited.contains("\"old\""));
        let parsed = parse_jsonc(&edited).unwrap();
        assert_eq!(parsed["mcp"]["servers"]["demo"]["type"], "local");
        assert_eq!(parsed["mcp"]["servers"]["demo"]["environment"]["API_KEY"], "{env:MY_API_KEY}");
    }

    #[test]
    fn creates_mcp_and_servers_objects_when_missing() {
        let raw = "{\n  \"model\": \"opencode/gpt-5\"\n}\n";
        let edited = edit_mcp_servers(raw, |servers| {
            servers.insert("demo".into(), build_server_value(&input_for("demo"), None));
            Ok(())
        })
        .unwrap();
        let parsed = parse_jsonc(&edited).unwrap();
        assert_eq!(parsed["mcp"]["servers"]["demo"]["type"], "local");
        assert_eq!(parsed["model"], "opencode/gpt-5");
        // Existing mcp without servers gets servers inserted.
        let raw2 = "{\n  \"mcp\": { \"timeout\": { \"startup\": 1000 } }\n}";
        let edited2 = edit_mcp_servers(raw2, |servers| {
            servers.insert("demo".into(), build_server_value(&input_for("demo"), None));
            Ok(())
        })
        .unwrap();
        let parsed2 = parse_jsonc(&edited2).unwrap();
        assert_eq!(parsed2["mcp"]["servers"]["demo"]["type"], "local");
        assert_eq!(parsed2["mcp"]["timeout"]["startup"], 1000);
    }

    #[test]
    fn rejects_v1_mcp_layout_and_plaintext_secrets() {
        let raw = r#"{"mcp":{"playwright":{"type":"local","command":["npx","x"]}}}"#;
        assert!(edit_mcp_servers(raw, |_| Ok(())).is_err());
        let mut bad = input_for("demo");
        bad.env[0].value = "plain-secret".into();
        assert!(validate_input(&bad).is_err());
        let mut remote = input_for("docs");
        remote.kind = "remote".into();
        remote.url = Some("https://example.com/mcp".into());
        remote.headers = vec![KeyValue { name: "Authorization".into(), value: "Bearer literal".into() }];
        assert!(validate_input(&remote).is_err());
        remote.headers[0].value = "Bearer {env:DOCS_TOKEN}".into();
        assert!(validate_input(&remote).is_ok());
    }

    #[test]
    fn project_mcp_crud_with_config_backups() {
        let d = tempfile::tempdir().unwrap();
        let project = d.path().join("project");
        fs::create_dir_all(&project).unwrap();
        let data = d.path().join("appdata");
        let project_str = project.to_string_lossy().to_string();
        let input = input_for("demo");
        let saved = save_mcp_server(&data, Some(&project_str), "project", None, &input).unwrap();
        assert!(saved.created);
        assert!(project.join("opencode.json").is_file());
        let config = fs::read_to_string(project.join("opencode.json")).unwrap();
        assert!(config.contains("\"servers\""));
        assert!(config.contains("\"demo\""));
        assert_eq!(read_mcp_server(Some(&project_str), "project", "demo").unwrap().command, vec!["npx", "-y", "example-mcp"]);
        // Duplicate create fails.
        assert!(save_mcp_server(&data, Some(&project_str), "project", None, &input).is_err());
        // Update preserves other top-level fields and adds a comment manually.
        let with_comment = config.replacen("{", "{\n  // keep this comment", 1);
        fs::write(project.join("opencode.json"), &with_comment).unwrap();
        let mut renamed = input.clone();
        renamed.name = "demo2".into();
        renamed.command.push("--flag".into());
        let updated = save_mcp_server(&data, Some(&project_str), "project", Some("demo"), &renamed).unwrap();
        assert!(!updated.created);
        let after = fs::read_to_string(project.join("opencode.json")).unwrap();
        assert!(after.contains("// keep this comment"));
        assert!(after.contains("\"demo2\""));
        assert!(!after.contains("\"demo\":"));
        // Toggle disabled.
        set_mcp_disabled(&data, Some(&project_str), "project", "demo2", true).unwrap();
        assert!(read_mcp_server(Some(&project_str), "project", "demo2").unwrap().disabled);
        // Delete.
        delete_mcp_server(&data, Some(&project_str), "project", "demo2").unwrap();
        assert!(read_mcp_server(Some(&project_str), "project", "demo2").is_err());
        // Config backups exist and can be restored.
        let backups = crate::manage::list_file_backups(&data);
        assert!(backups.len() >= 4);
        assert!(backups.iter().all(|b| b.kind == "config"));
        let last = backups.first().unwrap();
        crate::manage::restore_file_backup(&data, &last.id).unwrap();
    }

    #[test]
    fn catalog_contains_stars_and_known_servers() {
        let cat = mcp_catalog();
        assert!(cat.servers.len() >= 5);
        assert!(cat.servers.iter().all(|s| s.stars.is_some()));
        assert!(cat.servers.iter().any(|s| s.id == "context7" && s.kind == "remote"));
        assert!(cat.servers.iter().all(|s| s.repo.contains('/')));
    }
}
