use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

/// Write a file via a temporary file in the same directory and an atomic rename.
/// Never leaves a half-written destination if the process is interrupted.
pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp = path.with_file_name(format!(".{file_name}.tmp-{}", unique_suffix()));
    let result = (|| -> io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        match fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(first) => {
                // Some Windows configurations refuse rename over an existing file.
                if path.exists() {
                    fs::remove_file(path)?;
                    fs::rename(&tmp, path)
                } else {
                    Err(first)
                }
            }
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn atomic_write_string(path: &Path, text: &str) -> io::Result<()> {
    atomic_write(path, text.as_bytes())
}

fn copy_tree_inner(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("символическая ссылка не поддерживается: {}", from.display()),
            ));
        }
        if ty.is_dir() {
            copy_tree_inner(&from, &to)?;
        } else if ty.is_file() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Copy a file or directory tree without following symlinks.
pub fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("символическая ссылка не поддерживается: {}", src.display()),
        ));
    }
    if meta.is_dir() {
        copy_tree_inner(src, dst)
    } else if meta.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst).map(|_| ())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("неподдерживаемый тип файла: {}", src.display()),
        ))
    }
}

/// Move a file or directory. Uses rename when possible (same volume) and falls back
/// to verified copy + delete across volumes (for example, C: backups and a D: project).
pub fn move_path(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            if dst.exists() {
                return Err(rename_err);
            }
            let meta = fs::symlink_metadata(src)?;
            if meta.file_type().is_symlink() {
                return Err(rename_err);
            }
            copy_tree(src, dst)?;
            let removed = if meta.is_dir() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            };
            if let Err(e) = removed {
                let _ = if meta.is_dir() {
                    fs::remove_dir_all(dst)
                } else {
                    fs::remove_file(dst)
                };
                return Err(e);
            }
            Ok(())
        }
    }
}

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

    #[test]
    fn atomic_write_replaces_without_temp_leftovers() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.json");
        atomic_write_string(&p, "first").unwrap();
        atomic_write_string(&p, "second").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "second");
        let leftovers: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn move_path_moves_directory_and_falls_back_to_copy() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("skill");
        fs::create_dir_all(src.join("references")).unwrap();
        fs::write(src.join("SKILL.md"), "body").unwrap();
        fs::write(src.join("references").join("guide.md"), "guide").unwrap();
        let dst = d.path().join("moved");
        move_path(&src, &dst).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(dst.join("SKILL.md")).unwrap(), "body");

        // copy_tree is the fallback used when rename fails across volumes.
        let fallback_dst = d.path().join("fallback");
        copy_tree(&dst, &fallback_dst).unwrap();
        assert_eq!(
            fs::read_to_string(fallback_dst.join("references").join("guide.md")).unwrap(),
            "guide"
        );
        fs::remove_dir_all(&fallback_dst).unwrap();
    }

    #[test]
    #[ignore = "requires a second volume; set OCSM_TEST_ALT_ROOT to a writable folder on it"]
    fn move_path_across_volumes_falls_back_to_copy() {
        let alt = std::env::var("OCSM_TEST_ALT_ROOT").expect("OCSM_TEST_ALT_ROOT is required");
        let alt = PathBuf::from(alt);
        assert!(alt.is_dir(), "alternate root must exist");
        let src = tempfile::tempdir().unwrap();
        let skill = src.path().join("skill");
        fs::create_dir_all(skill.join("references")).unwrap();
        fs::write(skill.join("SKILL.md"), "body").unwrap();
        fs::write(skill.join("references").join("guide.md"), "guide").unwrap();
        let dst_parent = tempfile::tempdir_in(&alt).unwrap();
        let dst = dst_parent.path().join("moved-skill");
        move_path(&skill, &dst).unwrap();
        assert!(!skill.exists());
        assert_eq!(fs::read_to_string(dst.join("SKILL.md")).unwrap(), "body");
        assert_eq!(
            fs::read_to_string(dst.join("references").join("guide.md")).unwrap(),
            "guide"
        );
    }
}
