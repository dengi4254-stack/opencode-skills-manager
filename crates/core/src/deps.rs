use crate::model::{Dependencies, FileEntry};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

fn env_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?:\$env:|process\.env\.|process\.env\[["']|os\.environ\[["']|os\.environ\.get\(["']|os\.getenv\(["']|ENV\[["'])([A-Z][A-Z0-9_]{2,})"#,
        )
        .expect("env regex")
    })
}

fn ext(path: &str) -> String {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

/// Best-effort dependency hints. Purely informational; nothing is installed or executed.
pub fn analyze_deps(skill_dir: &Path, files: &[FileEntry], body: &str) -> Dependencies {
    let mut text = body.to_string();
    let mut exts: BTreeSet<String> = BTreeSet::new();
    for f in files {
        let e = ext(&f.path);
        if !e.is_empty() {
            exts.insert(e.clone());
        }
        // Only include text-like scripts and markdown into dependency detection.
        if matches!(
            e.as_str(),
            "md" | "txt" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "sh" | "bash"
                | "zsh" | "ps1" | "psm1" | "bat" | "cmd" | "rb" | "pl" | "php" | "go" | "rs"
                | "lua" | "r" | "dart" | "json" | "toml" | "yaml" | "yml"
        ) {
            if let Ok(p) = crate::util::safe_join(skill_dir, &f.path) {
                if let Ok(bytes) = fs::read(p) {
                    if bytes.len() <= 512 * 1024 && !bytes.contains(&0) {
                        if let Ok(s) = String::from_utf8(bytes) {
                            text.push('\n');
                            text.push_str(&s);
                        }
                    }
                }
            }
        }
    }
    let lower = text.to_ascii_lowercase();
    let mut runtimes: BTreeSet<String> = BTreeSet::new();

    if exts.contains("py") || contains_any(&lower, &["python", "pip install", "uv run", "poetry run"]) {
        runtimes.insert("python".into());
    }
    if exts.contains("js") || exts.contains("mjs") || exts.contains("cjs") || exts.contains("ts")
        || exts.contains("tsx") || exts.contains("jsx")
        || contains_any(&lower, &["npm ", "npx ", "pnpm ", "yarn ", "node ", "bun "])
    {
        runtimes.insert("node".into());
    }
    if contains_any(&lower, &["bun ", "bunx "]) {
        runtimes.insert("bun".into());
    }
    if contains_any(&lower, &["playwright"]) || exts.contains("spec.ts") {
        runtimes.insert("playwright".into());
    }
    if exts.contains("ps1") || exts.contains("psm1") || contains_any(&lower, &["powershell", "pwsh"]) {
        runtimes.insert("powershell".into());
    }
    if exts.contains("sh") || exts.contains("bash") || exts.contains("zsh") || contains_any(&lower, &["bash ", "chmod +x"]) {
        runtimes.insert("bash".into());
    }
    if exts.contains("bat") || exts.contains("cmd") || contains_any(&lower, &["cmd.exe"]) {
        runtimes.insert("cmd".into());
    }
    if contains_any(&lower, &["git ", "git\n"]) {
        runtimes.insert("git".into());
    }
    if contains_any(&lower, &["docker ", "docker-compose", "docker compose"]) {
        runtimes.insert("docker".into());
    }
    if contains_any(&lower, &["gh ", "gh api", "github cli"]) {
        runtimes.insert("gh".into());
    }
    if contains_any(&lower, &["jq "]) {
        runtimes.insert("jq".into());
    }
    if exts.contains("rb") || contains_any(&lower, &["ruby "]) {
        runtimes.insert("ruby".into());
    }
    if exts.contains("go") || contains_any(&lower, &["go run ", "go test "]) {
        runtimes.insert("go".into());
    }
    if exts.contains("rs") || contains_any(&lower, &["cargo "]) {
        runtimes.insert("rust".into());
    }
    if exts.contains("java") || contains_any(&lower, &["java -", "mvn ", "gradle "]) {
        runtimes.insert("java".into());
    }
    if exts.contains("php") || contains_any(&lower, &["php "]) {
        runtimes.insert("php".into());
    }

    let mut env: BTreeSet<String> = BTreeSet::new();
    for cap in env_regex().captures_iter(&text) {
        if let Some(m) = cap.get(1) {
            env.insert(m.as_str().to_string());
        }
    }
    // Common secret-like names mentioned in backticks, e.g. `OPENAI_API_KEY`.
    let mut env_extra: Vec<String> = Vec::new();
    for token in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if token.len() >= 6
            && token.len() <= 48
            && token.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            && token.chars().any(|c| c.is_ascii_uppercase())
            && (token.ends_with("_KEY") || token.ends_with("_TOKEN") || token.ends_with("_SECRET") || token.ends_with("_URL") || token.ends_with("_API_KEY") || token.ends_with("_ID"))
        {
            env_extra.push(token.to_string());
        }
    }
    for e in env_extra {
        if env.len() >= 12 {
            break;
        }
        env.insert(e);
    }

    let mut os: Vec<String> = Vec::new();
    let win = exts.contains("ps1") || exts.contains("psm1") || exts.contains("bat") || exts.contains("cmd") || runtimes.contains("powershell") || runtimes.contains("cmd");
    let unix = exts.contains("sh") || exts.contains("bash") || exts.contains("zsh") || runtimes.contains("bash");
    if win || !unix {
        os.push("win32".into());
    }
    if unix || !win {
        os.push("linux".into());
        os.push("darwin".into());
    }
    if os.is_empty() {
        os = vec!["win32".into(), "linux".into(), "darwin".into()];
    }

    Dependencies {
        runtimes: runtimes.into_iter().collect(),
        env: env.into_iter().take(12).collect(),
        os,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::sha256_hex;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn detects_python_node_and_env() {
        let d = tempdir().unwrap();
        fs::write(d.path().join("run.py"), b"import os\nx=os.environ['MY_API_KEY']\n").unwrap();
        let files = vec![FileEntry {
            path: "run.py".into(),
            size: 0,
            sha256: sha256_hex(b""),
        }];
        let deps = analyze_deps(d.path(), &files, "Run `python run.py` with `MY_API_KEY`.");
        assert!(deps.runtimes.contains(&"python".to_string()));
        assert!(deps.env.contains(&"MY_API_KEY".to_string()));
        assert!(deps.os.contains(&"win32".to_string()));
        assert!(deps.os.contains(&"linux".to_string()));
    }
}
