use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Strict OpenCode-compatible skill ID: lowercase kebab-case, 1..=64 chars.
pub fn is_valid_skill_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 64 {
        return false;
    }
    if id.starts_with('-') || id.ends_with('-') {
        return false;
    }
    let mut prev_hyphen = false;
    for ch in id.chars() {
        if ch == '-' {
            if prev_hyphen {
                return false;
            }
            prev_hyphen = true;
        } else if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            prev_hyphen = false;
        } else {
            return false;
        }
    }
    true
}

/// Turn arbitrary text into a safe skill ID.
pub fn sanitize_id(input: &str) -> String {
    let mut out = String::new();
    let mut prev_hyphen = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            let c = ch.to_ascii_lowercase();
            out.push(c);
            prev_hyphen = false;
        } else if !out.is_empty() && !prev_hyphen {
            out.push('-');
            prev_hyphen = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(64);
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Normalize a path relative to a skill directory into forward-slash form.
/// Rejects absolute paths, drive prefixes, traversal and Windows-reserved names.
pub fn normalize_rel_path(path: &Path) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                let s = part
                    .to_str()
                    .ok_or_else(|| "путь содержит не-UTF-8 символы".to_string())?;
                validate_component(s)?;
                parts.push(s.to_string());
            }
            Component::CurDir => {}
            Component::ParentDir => return Err("путь содержит '..'".to_string()),
            Component::RootDir | Component::Prefix(_) => {
                return Err("абсолютный путь запрещён".to_string())
            }
        }
    }
    if parts.is_empty() {
        return Err("пустой путь".to_string());
    }
    Ok(parts.join("/"))
}

pub fn normalize_rel_string(path: &str) -> Result<String, String> {
    let replaced = path.replace('\\', "/");
    let p = Path::new(&replaced);
    normalize_rel_path(p)
}

fn validate_component(s: &str) -> Result<(), String> {
    if s.is_empty() {
        return Err("пустой компонент пути".to_string());
    }
    if s == "." || s == ".." {
        return Err("недопустимый компонент пути".to_string());
    }
    if s.contains('\0') || s.contains('/') || s.contains('\\') || s.contains(':') {
        return Err(format!("недопустимые символы в пути: {s}"));
    }
    // Reserved device names on Windows.
    let base = s.split('.').next().unwrap_or(s).to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&base.as_str()) {
        return Err(format!("зарезервированное имя Windows: {s}"));
    }
    if s.ends_with(' ') || s.ends_with('.') {
        return Err(format!("недопустимое окончание имени: {s}"));
    }
    Ok(())
}

pub fn safe_join(base: &Path, rel: &str) -> Result<PathBuf, String> {
    let normalized = normalize_rel_string(rel)?;
    let mut out = base.to_path_buf();
    for part in normalized.split('/') {
        out.push(part);
    }
    Ok(out)
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_id_rules() {
        assert!(is_valid_skill_id("code-review"));
        assert!(is_valid_skill_id("a1-b2"));
        assert!(!is_valid_skill_id("Code-Review"));
        assert!(!is_valid_skill_id("code_review"));
        assert!(!is_valid_skill_id("-bad"));
        assert!(!is_valid_skill_id("bad-"));
        assert!(!is_valid_skill_id("bad--id"));
        assert!(!is_valid_skill_id(""));
    }

    #[test]
    fn sanitize_works() {
        assert_eq!(sanitize_id("My Skill Name"), "my-skill-name");
        assert_eq!(sanitize_id("  React/Next.js 15 "), "react-next-js-15");
    }

    #[test]
    fn path_rules() {
        assert_eq!(normalize_rel_path(Path::new("a/b/c.md")).unwrap(), "a/b/c.md");
        assert!(normalize_rel_path(Path::new("../evil")).is_err());
        assert!(normalize_rel_path(Path::new("/abs")).is_err());
        assert!(normalize_rel_path(Path::new("C:/abs")).is_err());
        assert!(normalize_rel_string("a\\b\\c.txt").is_ok());
        assert!(normalize_rel_string("a/CON.txt").is_err());
        let joined = safe_join(Path::new("C:/base"), "a/b.txt").unwrap();
        assert!(joined.ends_with("b.txt"));
        assert!(safe_join(Path::new("C:/base"), "../x").is_err());
    }
}
