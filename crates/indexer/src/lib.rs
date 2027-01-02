use anyhow::{anyhow, bail, Context, Result};
use ocsm_core::model::{SkillEntry, TrustLevel};
use ocsm_core::{discover_skills, DiscoveryOptions};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_EXTRACT_FILE_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_EXTRACT_FILES: usize = 50_000;
pub const MAX_EXTRACT_TOTAL_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CustomSourceResult {
    pub repo: String,
    pub git_ref: String,
    pub commit: String,
    pub license: String,
    pub skills: Vec<SkillEntry>,
    pub rejected: usize,
}

pub fn normalize_repo(input: &str) -> Result<String> {
    let mut s = input.trim();
    for prefix in ["https://github.com/", "http://github.com/", "github.com/"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    s = s.trim_end_matches('/');
    s = s.trim_end_matches(".git");
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        bail!("укажите репозиторий в формате owner/repo или https://github.com/owner/repo");
    }
    let ok = |p: &str| {
        p.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !ok(parts[0]) || !ok(parts[1]) {
        bail!("некорректное имя репозитория");
    }
    Ok(format!("{}/{}", parts[0], parts[1]))
}

fn git_ls_remote(repo: &str, git_ref: &str) -> Option<String> {
    let url = format!("https://github.com/{repo}.git");
    let patterns = [
        format!("refs/heads/{git_ref}"),
        format!("refs/tags/{git_ref}^{{}}"),
        format!("refs/tags/{git_ref}"),
        git_ref.to_string(),
        "HEAD".to_string(),
    ];
    let mut args: Vec<&str> = vec!["ls-remote", &url];
    for p in &patterns {
        args.push(p);
    }
    let out = Command::new("git").args(&args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut found = std::collections::BTreeMap::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if let (Some(sha), Some(name)) = (it.next(), it.next()) {
            if sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()) {
                found.insert(name.to_string(), sha.to_ascii_lowercase());
            }
        }
    }
    for p in &patterns {
        if let Some(sha) = found.get(p) {
            return Some(sha.clone());
        }
    }
    None
}

fn resolve_commit_http(agent: &ureq::Agent, repo: &str, git_ref: &str) -> Option<String> {
    let mut r = git_ref.trim().to_string();
    if r.is_empty() {
        r = "HEAD".into();
    }
    let url = format!("https://api.github.com/repos/{repo}/commits/{r}");
    let resp = agent
        .get(&url)
        .set("User-Agent", "ocsm-manager/0.1")
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()?;
    let mut s = String::new();
    resp.into_reader().read_to_string(&mut s).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let sha = v.get("sha")?.as_str()?.to_string();
    if sha.len() == 40 {
        Some(sha)
    } else {
        None
    }
}

/// GitHub stars for a repository. Returns None on network/rate-limit errors;
/// callers fall back to the previous catalog value or show "—".
pub fn fetch_repo_stars(agent: &ureq::Agent, repo: &str) -> Option<u32> {
    let url = format!("https://api.github.com/repos/{repo}");
    let token = std::env::var("GITHUB_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("GH_TOKEN").ok().filter(|s| !s.trim().is_empty()));
    let mut req = agent
        .get(&url)
        .set("User-Agent", "ocsm-manager/0.5")
        .set("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.set("Authorization", &format!("Bearer {}", t.trim()));
    }
    let resp = req.call().ok()?;
    let mut body = String::new();
    resp.into_reader()
        .take(256 * 1024)
        .read_to_string(&mut body)
        .ok()?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v.get("stargazers_count").and_then(|x| x.as_u64()).map(|n| n.min(u32::MAX as u64) as u32)
}

pub fn resolve_commit_for_app(agent: &ureq::Agent, repo: &str, git_ref: &str) -> Result<String> {
    if git_ref.len() == 40 && git_ref.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(git_ref.to_ascii_lowercase());
    }
    if let Some(sha) = resolve_commit_http(agent, repo, git_ref) {
        return Ok(sha);
    }
    if let Some(sha) = git_ls_remote(repo, git_ref) {
        return Ok(sha);
    }
    bail!("не удалось определить commit для {repo}@{git_ref}. Проверьте имя репозитория, ветку и доступ к GitHub.");
}

pub fn download_tarball(agent: &ureq::Agent, repo: &str, commit: &str, dest: &Path) -> Result<u64> {
    let url = format!("https://codeload.github.com/{repo}/tar.gz/{commit}");
    let resp = agent
        .get(&url)
        .set("User-Agent", "ocsm-manager/0.1")
        .call()
        .with_context(|| format!("скачивание {url}"))?;
    let mut reader = resp.into_reader().take(MAX_DOWNLOAD_BYTES + 1);
    let mut file = fs::File::create(dest)?;
    let n = std::io::copy(&mut reader, &mut file)?;
    if n > MAX_DOWNLOAD_BYTES {
        let _ = fs::remove_file(dest);
        bail!(
            "архив {repo}@{commit} больше {} МБ",
            MAX_DOWNLOAD_BYTES / 1024 / 1024
        );
    }
    Ok(n)
}

pub fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<usize> {
    let file = fs::File::open(archive)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);
    fs::create_dir_all(dest)?;
    let mut count = 0usize;
    let mut total_bytes: u64 = 0;
    for entry in tar.entries()? {
        let mut entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path()?.into_owned();
        let mut comps = path.components();
        if comps.next().is_none() {
            continue;
        }
        let rest: PathBuf = comps.collect();
        if rest.as_os_str().is_empty() {
            continue;
        }
        let rel = match ocsm_core::util::normalize_rel_string(&rest.to_string_lossy()) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let out = ocsm_core::util::safe_join(dest, &rel).map_err(|e| anyhow!(e))?;
        let etype = entry.header().entry_type();
        if etype.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if !etype.is_file() || entry.size() > MAX_EXTRACT_FILE_BYTES {
            continue;
        }
        if count >= MAX_EXTRACT_FILES {
            bail!("архив содержит больше {MAX_EXTRACT_FILES} файлов");
        }
        total_bytes = total_bytes.saturating_add(entry.size());
        if total_bytes > MAX_EXTRACT_TOTAL_BYTES {
            bail!(
                "распакованный архив больше {} МБ",
                MAX_EXTRACT_TOTAL_BYTES / 1024 / 1024
            );
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        entry.unpack(&out)?;
        count += 1;
    }
    Ok(count)
}

pub fn detect_license(root: &Path) -> String {
    let candidates = [
        "LICENSE",
        "LICENSE.md",
        "LICENSE.txt",
        "COPYING",
        "COPYING.md",
        "LICENSE-APACHE",
        "LICENSE-MIT",
    ];
    for name in candidates {
        if let Ok(raw) = fs::read_to_string(root.join(name)) {
            let head = raw.chars().take(4000).collect::<String>().to_ascii_lowercase();
            if head.contains("apache license") || head.contains("apache-2.0") {
                return "Apache-2.0".into();
            }
            if head.contains("gnu general public license") && head.contains("version 3") {
                return "GPL-3.0".into();
            }
            if head.contains("gnu general public license") && head.contains("version 2") {
                return "GPL-2.0".into();
            }
            if head.contains("mozilla public license") {
                return "MPL-2.0".into();
            }
            if head.contains("mit license")
                || (head.contains("permission is hereby granted, free of charge")
                    && head.contains("the software is provided \"as is\""))
            {
                return "MIT".into();
            }
            if head.contains("redistribution and use in source and binary forms") {
                if head.contains("neither the name") {
                    return "BSD-3-Clause".into();
                }
                return "BSD-2-Clause".into();
            }
            if head.contains("unlicense") {
                return "Unlicense".into();
            }
            if head.contains("creative commons") {
                return "CC".into();
            }
            return "custom".into();
        }
    }
    "unknown".into()
}

/// Download (with cache) and index an arbitrary public GitHub repository as a custom source.
pub fn index_github_source(
    repo_input: &str,
    git_ref: &str,
    cache_dir: &Path,
) -> Result<CustomSourceResult> {
    let repo = normalize_repo(repo_input)?;
    let agent = ureq::AgentBuilder::new()
        .timeout_read(std::time::Duration::from_secs(120))
        .timeout_connect(std::time::Duration::from_secs(30))
        .build();
    let commit = resolve_commit_for_app(&agent, &repo, git_ref)?;
    let source_slug: String = repo
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let root = cache_dir.join("custom").join(&source_slug).join(&commit);
    let marker = root.join(".ocsm-extracted");
    if !marker.exists() {
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        fs::create_dir_all(&root)?;
        let tar_path = cache_dir
            .join("custom")
            .join(&source_slug)
            .join(format!("{commit}.tar.gz"));
        download_tarball(&agent, &repo, &commit, &tar_path)?;
        let files = extract_tar_gz(&tar_path, &root)?;
        let _ = fs::remove_file(&tar_path);
        fs::write(&marker, format!("{commit}\n{files}\n"))?;
    }
    let license = detect_license(&root);
    let stars = fetch_repo_stars(&agent, &repo);
    let opts = DiscoveryOptions {
        source_id: "custom".into(),
        repo: repo.clone(),
        commit: commit.clone(),
        include: vec![],
        exclude: vec![],
        trust: TrustLevel::Community,
        default_category: None,
        tags: vec!["custom".into()],
        license: if license == "unknown" {
            None
        } else {
            Some(license.clone())
        },
        stars,
    };
    let outcome = discover_skills(&root, &opts);
    let rejected = outcome.rejected.len();
    let mut skills = outcome.skills;
    for s in &mut skills {
        s.primary = true;
        s.source.source_id = format!("custom:{repo}");
        s.trust = TrustLevel::Community;
        s.source.trust = TrustLevel::Community;
    }
    if skills.is_empty() {
        if let Some(first) = outcome.rejected.first() {
            bail!("в репозитории не найдено подходящих навыков (например, {}: {})", first.path, first.reason);
        }
        bail!("в репозитории не найдено подходящих навыков (SKILL.md с description)");
    }
    Ok(CustomSourceResult {
        repo,
        git_ref: git_ref.to_string(),
        commit,
        license,
        skills,
        rejected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_tar_gz(path: &Path, body: impl FnOnce(&mut tar::Builder<flate2::write::GzEncoder<fs::File>>)) {
        let file = fs::File::create(path).unwrap();
        let enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
        let mut builder = tar::Builder::new(enc);
        body(&mut builder);
        let enc = builder.into_inner().unwrap();
        let mut file = enc.finish().unwrap();
        file.flush().unwrap();
    }

    #[test]
    fn extract_skips_symlinks_and_strips_top_directory() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("repo.tar.gz");
        build_tar_gz(&archive, |b| {
            let mut h = tar::Header::new_gnu();
            h.set_size(4);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, "repo-sha123/skills/demo/SKILL.md", &b"body"[..])
                .unwrap();
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            b.append_link(&mut link, "repo-sha123/skills/demo/link", "/etc/passwd")
                .unwrap();
            let mut evil = tar::Header::new_gnu();
            evil.set_size(4);
            evil.set_mode(0o644);
            let _ = evil.set_path("repo-sha123/../../evil.txt");
            b.append_data(&mut evil, "repo-sha123/../../evil.txt", &b"evil"[..])
                .ok();
        });
        let dest = d.path().join("out");
        let count = extract_tar_gz(&archive, &dest).unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            fs::read_to_string(dest.join("skills/demo/SKILL.md")).unwrap(),
            "body"
        );
        assert!(!dest.join("skills/demo/link").exists());
        assert!(!d.path().join("evil.txt").exists());
    }

    #[test]
    fn detects_common_licenses_and_unknown() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(detect_license(d.path()), "unknown");
        fs::write(d.path().join("LICENSE"), "MIT License\nPermission is hereby granted...").unwrap();
        assert_eq!(detect_license(d.path()), "MIT");
        fs::write(d.path().join("LICENSE"), "Apache License Version 2.0").unwrap();
        assert_eq!(detect_license(d.path()), "Apache-2.0");
        fs::write(d.path().join("LICENSE"), "Some proprietary text").unwrap();
        assert_eq!(detect_license(d.path()), "custom");
    }

    #[test]
    fn normalize_repo_rejects_unsafe_input() {
        assert_eq!(normalize_repo("https://github.com/Owner/Repo.git").unwrap(), "Owner/Repo");
        assert!(normalize_repo("owner/repo/extra").is_err());
        assert!(normalize_repo("owner/re po").is_err());
        assert!(normalize_repo("owner/../evil").is_err());
    }
}
