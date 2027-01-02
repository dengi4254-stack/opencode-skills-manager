use std::path::{Path, PathBuf};

/// Resolve OpenCode's user-level config directory without touching the disk.
/// Order: OPENCODE_CONFIG_DIR, XDG_CONFIG_HOME/opencode, ~/.config/opencode.
pub fn resolve_global_config_dir(
    home: &Path,
    xdg_config_home: Option<&str>,
    opencode_config_dir: Option<&str>,
) -> PathBuf {
    if let Some(dir) = opencode_config_dir.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(xdg) = xdg_config_home.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(xdg).join("opencode");
    }
    home.join(".config").join("opencode")
}

pub fn global_skills_dir(global_config_dir: &Path) -> PathBuf {
    global_config_dir.join("skills")
}

/// All roots OpenCode scans globally (including compatibility paths), in discovery order.
pub fn global_skill_roots(home: &Path, global_config_dir: &Path) -> Vec<PathBuf> {
    vec![
        global_config_dir.join("skills"),
        global_config_dir.join("skill"),
        home.join(".claude").join("skills"),
        home.join(".agents").join("skills"),
        home.join(".opencode").join("skills"),
    ]
}

/// All roots OpenCode scans for a project (global roots are handled separately).
/// V2 discovers both `.opencode/skills` and the legacy-compatible `.opencode/skill`.
pub fn project_skill_roots(project: &Path) -> Vec<PathBuf> {
    vec![
        project.join(".opencode").join("skills"),
        project.join(".opencode").join("skill"),
        project.join(".claude").join("skills"),
        project.join(".agents").join("skills"),
    ]
}

/// System-wide OpenCode config directory skills, when `%ProgramData%` is available.
pub fn system_skill_roots(program_data: Option<&Path>) -> Vec<PathBuf> {
    match program_data {
        Some(base) => vec![base.join("opencode").join("skills")],
        None => Vec::new(),
    }
}

/// Candidate locations of the OpenCode CLI on Windows, in priority order.
pub fn opencode_cli_candidates(home: &Path, local_app_data: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(local) = local_app_data {
        out.push(
            local
                .join("Programs")
                .join("ai.opencode.desktop")
                .join("opencode-cli.exe"),
        );
        out.push(local.join("Programs").join("opencode").join("opencode.exe"));
        out.push(
            local
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("opencode.exe"),
        );
    }
    out.push(
        home.join("AppData")
            .join("Roaming")
            .join("npm")
            .join("opencode.cmd"),
    );
    out.push(home.join(".bun").join("bin").join("opencode.exe"));
    out.push(home.join("scoop").join("shims").join("opencode.exe"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_dir_precedence() {
        let home = Path::new("C:/Users/Тест");
        assert_eq!(
            resolve_global_config_dir(home, None, None),
            home.join(".config").join("opencode")
        );
        assert_eq!(
            resolve_global_config_dir(home, Some("D:/xdg"), None),
            PathBuf::from("D:/xdg").join("opencode")
        );
        assert_eq!(
            resolve_global_config_dir(home, Some("D:/xdg"), Some("E:/oc")),
            PathBuf::from("E:/oc")
        );
    }

    #[test]
    fn roots_include_compat_and_project() {
        let home = Path::new("C:/Users/Тест");
        let cfg = home.join(".config").join("opencode");
        let roots = global_skill_roots(home, &cfg);
        assert!(roots.contains(&cfg.join("skills")));
        assert!(roots.contains(&home.join(".claude").join("skills")));
        let proj = project_skill_roots(Path::new("D:/project"));
        assert!(proj.contains(&PathBuf::from("D:/project/.opencode/skills")));
        assert!(proj.contains(&PathBuf::from("D:/project/.opencode/skill")));
        let sys = system_skill_roots(Some(Path::new("C:/ProgramData")));
        assert!(sys.contains(&PathBuf::from("C:/ProgramData/opencode/skills")));
    }
}
