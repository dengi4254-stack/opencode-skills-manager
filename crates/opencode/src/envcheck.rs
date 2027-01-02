//! Safe, explicit environment diagnostics. Only a fixed allowlist of version
//! commands is ever executed; no shell and no dependency installation.

use serde::Serialize;
use std::process::Command;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub id: String,
    pub name: String,
    pub found: bool,
    pub version: Option<String>,
}

fn probe(id: &str, name: &str, program: &str, args: &[&str]) -> ToolStatus {
    let output = Command::new(program).args(args).output();
    match output {
        Ok(out) if out.status.success() => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            if text.trim().is_empty() {
                text = String::from_utf8_lossy(&out.stderr).to_string();
            }
            let version = text
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|l| l.chars().take(160).collect::<String>());
            ToolStatus {
                id: id.to_string(),
                name: name.to_string(),
                found: true,
                version,
            }
        }
        _ => ToolStatus {
            id: id.to_string(),
            name: name.to_string(),
            found: false,
            version: None,
        },
    }
}

pub fn check_environment() -> Vec<ToolStatus> {
    let mut out = vec![
        probe("git", "Git", "git", &["--version"]),
        probe("node", "Node.js", "node", &["--version"]),
        probe("python", "Python", "python", &["--version"]),
        probe("uv", "uv", "uv", &["--version"]),
        probe("cargo", "Cargo", "cargo", &["--version"]),
        probe("rustc", "Rust", "rustc", &["--version"]),
    ];
    #[cfg(windows)]
    {
        out.push(probe("pwsh", "PowerShell 7", "pwsh", &["--version"]));
        out.push(probe(
            "powershell",
            "Windows PowerShell",
            "powershell",
            &["-NoProfile", "-Command", "$PSVersionTable.PSVersion.ToString()"],
        ));
    }
    #[cfg(not(windows))]
    {
        out.push(probe("bash", "Bash", "bash", &["--version"]));
    }
    out.push(probe("docker", "Docker", "docker", &["--version"]));
    out.push(probe("gh", "GitHub CLI", "gh", &["--version"]));
    out.push(probe("opencode", "OpenCode", "opencode", &["--version"]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_probe_returns_known_tools() {
        let list = check_environment();
        assert!(list.iter().any(|t| t.id == "git"));
        assert!(list.iter().any(|t| t.id == "node"));
        assert!(list.iter().all(|t| !t.name.is_empty()));
    }
}
