use serde_yaml::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FrontmatterError {
    #[error("отсутствует YAML frontmatter (--- ... ---)")]
    Missing,
    #[error("некорректный YAML frontmatter: {0}")]
    Yaml(String),
}

#[derive(Debug, Clone)]
pub struct ParsedSkillMd {
    pub name: Option<String>,
    pub description: Option<String>,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    pub disable_model_invocation: bool,
    pub body: String,
    pub warnings: Vec<String>,
}

fn scalar_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn get_ci<'a>(map: &'a serde_yaml::Mapping, key: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(k, _)| k.as_str().map(|s| s.eq_ignore_ascii_case(key)).unwrap_or(false))
        .map(|(_, v)| v)
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "yes" | "1"),
        _ => false,
    }
}

pub fn parse_skill_md(raw: &str) -> Result<ParsedSkillMd, FrontmatterError> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut lines = raw.lines();
    let first = lines.next().ok_or(FrontmatterError::Missing)?;
    if first.trim() != "---" {
        return Err(FrontmatterError::Missing);
    }

    let mut yaml_lines: Vec<&str> = Vec::new();
    let mut closed = false;
    let mut body_start_line = 0usize; // number of lines consumed
    for (idx, line) in raw.lines().enumerate().skip(1) {
        if line.trim() == "---" || line.trim() == "..." {
            closed = true;
            body_start_line = idx + 1;
            break;
        }
        yaml_lines.push(line);
    }
    if !closed {
        return Err(FrontmatterError::Missing);
    }

    let yaml_text = yaml_lines.join("\n");
    let value: Value = serde_yaml::from_str(&yaml_text)
        .map_err(|e| FrontmatterError::Yaml(e.to_string()))?;
    let map = value
        .as_mapping()
        .ok_or_else(|| FrontmatterError::Yaml("frontmatter должен быть объектом".to_string()))?;

    let name = get_ci(map, "name").and_then(scalar_to_string);
    let description = get_ci(map, "description").and_then(scalar_to_string);
    let license = get_ci(map, "license").and_then(scalar_to_string);
    let compatibility = get_ci(map, "compatibility").and_then(scalar_to_string);

    let mut disable_model_invocation = false;
    if let Some(v) = get_ci(map, "disable-model-invocation") {
        disable_model_invocation = truthy(v);
    }
    if let Some(meta) = get_ci(map, "metadata").and_then(|v| v.as_mapping()) {
        // OpenCode V2: metadata.opencode/autoinvoke wins over disable-model-invocation.
        if let Some(v) = get_ci(meta, "opencode/autoinvoke") {
            disable_model_invocation = !truthy(v);
        }
    }

    let body = raw
        .lines()
        .skip(body_start_line)
        .collect::<Vec<_>>()
        .join("\n");

    let mut warnings = Vec::new();
    if name.is_none() {
        warnings.push("не указан name во frontmatter".to_string());
    }
    if description.is_none() {
        warnings.push("не указан description во frontmatter".to_string());
    }
    if let Some(d) = &description {
        if d.chars().count() > 1024 {
            warnings.push("description длиннее 1024 символов".to_string());
        }
    }

    Ok(ParsedSkillMd {
        name,
        description,
        license,
        compatibility,
        disable_model_invocation,
        body,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic() {
        let raw = "---\nname: My Skill\ndescription: Does things.\nlicense: MIT\n---\n\n# Body\nHello";
        let p = parse_skill_md(raw).unwrap();
        assert_eq!(p.name.as_deref(), Some("My Skill"));
        assert_eq!(p.description.as_deref(), Some("Does things."));
        assert_eq!(p.license.as_deref(), Some("MIT"));
        assert!(p.body.contains("# Body"));
        assert!(!p.disable_model_invocation);
    }

    #[test]
    fn parses_autoinvoke_and_crlf() {
        let raw = "---\r\nname: X\r\ndescription: Y\r\nmetadata:\r\n  opencode/autoinvoke: false\r\n---\r\nBody";
        let p = parse_skill_md(raw).unwrap();
        assert!(p.disable_model_invocation);
        assert_eq!(p.body.trim(), "Body");
    }

    #[test]
    fn autoinvoke_overrides_disable_model_invocation() {
        let raw = "---\nname: X\ndescription: Y\ndisable-model-invocation: true\nmetadata:\n  opencode/autoinvoke: true\n---\nBody";
        assert!(!parse_skill_md(raw).unwrap().disable_model_invocation);
        let raw = "---\nname: X\ndescription: Y\ndisable-model-invocation: true\nmetadata:\n  opencode/autoinvoke: false\n---\nBody";
        assert!(parse_skill_md(raw).unwrap().disable_model_invocation);
        let raw = "---\nname: X\ndescription: Y\ndisable-model-invocation: true\n---\nBody";
        assert!(parse_skill_md(raw).unwrap().disable_model_invocation);
    }

    #[test]
    fn missing_frontmatter_errors() {
        assert!(matches!(
            parse_skill_md("# no frontmatter"),
            Err(FrontmatterError::Missing)
        ));
        assert!(parse_skill_md("---\nname: x\n").is_err());
    }

    #[test]
    fn handles_colon_in_description() {
        let raw = "---\nname: x\ndescription: \"Use when: testing\"\n---\nbody";
        let p = parse_skill_md(raw).unwrap();
        assert_eq!(p.description.as_deref(), Some("Use when: testing"));
    }
}
