use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use clap::{Parser, Subcommand};
use ed25519_dalek::{Signer, SigningKey};
use ocsm_core::model::{Catalog, CatalogSource, CatalogStats, TrustLevel, SCHEMA_VERSION};
use ocsm_core::{categories, discover_skills, DiscoveryOptions};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
const MAX_EXTRACT_FILE_BYTES: u64 = 25 * 1024 * 1024;
const MAX_EXTRACT_FILES: usize = 50_000;
const MAX_EXTRACT_TOTAL_BYTES: u64 = 500 * 1024 * 1024;
const MAX_VARIANTS_PER_ID: usize = 3;

#[derive(Parser)]
#[command(name = "ocsm-indexer", about = "OpenCode Skills Manager catalog indexer")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build catalog from sources.json
    Build {
        #[arg(long)]
        sources: PathBuf,
        #[arg(long)]
        overrides: Option<PathBuf>,
        #[arg(long)]
        translations: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = ".catalog-cache")]
        cache: PathBuf,
        #[arg(long)]
        only: Option<String>,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        skip_fetch: bool,
    },
    /// Sign a file with Ed25519 (base64 key)
    Sign {
        #[arg(long)]
        file: PathBuf,
        #[arg(long, env = "CATALOG_SIGNING_KEY")]
        key: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Generate a new Ed25519 keypair (base64)
    Keygen,
    /// Print basic catalog statistics
    Info {
        #[arg(long)]
        catalog: PathBuf,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct SourceConfig {
    id: String,
    repo: String,
    #[serde(rename = "ref", default = "default_ref")]
    git_ref: String,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    trust: TrustLevel,
    #[serde(default)]
    default_category: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    force_category: bool,
    #[serde(default = "default_true")]
    enabled: bool,
}

fn default_ref() -> String {
    "main".to_string()
}
fn default_true() -> bool {
    true
}

#[derive(Deserialize, Debug)]
struct SourcesFile {
    sources: Vec<SourceConfig>,
}

#[derive(Deserialize, Serialize, Default, Clone, Debug)]
struct OverridesFile {
    #[serde(default)]
    skills: BTreeMap<String, SkillOverride>,
}

#[derive(Deserialize, Serialize, Default, Clone, Debug)]
struct TranslationsFile {
    #[serde(default)]
    translations: BTreeMap<String, String>,
}

fn load_translations(path: Option<&Path>) -> Result<TranslationsFile> {
    match path {
        Some(p) if p.exists() => {
            let raw = fs::read_to_string(p)?;
            Ok(serde_json::from_str(&raw).with_context(|| format!("разбор {}", p.display()))?)
        }
        _ => Ok(TranslationsFile::default()),
    }
}

#[derive(Deserialize, Serialize, Default, Clone, Debug)]
struct SkillOverride {
    category: Option<String>,
    #[serde(rename = "summaryRu")]
    summary_ru: Option<String>,
    tags: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Latest {
    version: String,
    generated_at: String,
    sha256: String,
    size: u64,
    entries: usize,
    unique_ids: usize,
    verified: usize,
    scanned: usize,
    community: usize,
    catalog: String,
    signature: String,
}

fn default_sources() -> SourcesFile {
    SourcesFile { sources: vec![] }
}

fn load_sources(path: &Path) -> Result<SourcesFile> {
    let raw = fs::read_to_string(path).with_context(|| format!("чтение {}", path.display()))?;
    let file: SourcesFile = serde_json::from_str(&raw)
        .with_context(|| format!("разбор JSON {}", path.display()))?;
    if file.sources.is_empty() {
        bail!("в файле источников нет ни одного источника");
    }
    Ok(file)
}

fn load_overrides(path: Option<&Path>) -> Result<OverridesFile> {
    match path {
        Some(p) if p.exists() => {
            let raw = fs::read_to_string(p)?;
            Ok(serde_json::from_str(&raw).with_context(|| format!("разбор {}", p.display()))?)
        }
        _ => Ok(OverridesFile::default()),
    }
}

fn run_git(args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .output()
        .context("не удалось запустить git (он установлен и доступен в PATH?)")?;
    if !out.status.success() {
        bail!(
            "git {} завершился с ошибкой: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn is_hex_sha(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Resolve a branch/tag/ref to a full commit SHA with git ls-remote.
fn resolve_commit(repo: &str, git_ref: &str) -> Result<String> {
    if is_hex_sha(git_ref) {
        return Ok(git_ref.to_ascii_lowercase());
    }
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
    let out = run_git(&args)?;
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(sha), Some(name)) = (parts.next(), parts.next()) {
            if is_hex_sha(sha) {
                found.insert(name.to_string(), sha.to_ascii_lowercase());
            }
        }
    }
    // Prefer: branch, peeled tag, tag, raw ref, HEAD.
    for p in &patterns {
        if let Some(sha) = found.get(p) {
            return Ok(sha.clone());
        }
    }
    bail!("не удалось определить commit для {repo}@{git_ref} (git ls-remote не дал совпадений)");
}

fn cache_root(cache: &Path, source_id: &str, commit: &str) -> PathBuf {
    cache.join(source_id).join(commit)
}

fn download_tarball(repo: &str, commit: &str, dest: &Path) -> Result<u64> {
    let url = format!("https://codeload.github.com/{repo}/tar.gz/{commit}");
    let agent = ureq::AgentBuilder::new()
        .timeout_read(std::time::Duration::from_secs(120))
        .timeout_connect(std::time::Duration::from_secs(30))
        .build();
    let resp = agent
        .get(&url)
        .set("User-Agent", "ocsm-indexer/0.1")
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

fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<usize> {
    let file = fs::File::open(archive)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);
    fs::create_dir_all(dest)?;
    let mut count = 0usize;
    let mut total_bytes: u64 = 0;
    for entry in tar.entries()? {
        let mut entry = match entry {
            Ok(e) => e,
            Err(e) => {
                eprintln!("  предупреждение: пропуск повреждённой записи tar: {e}");
                continue;
            }
        };
        let path = entry.path()?.into_owned();
        let mut comps = path.components();
        // Strip the top-level "<repo>-<sha>" directory.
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
        if !etype.is_file() {
            // Never unpack symlinks, hardlinks, devices or FIFOs from untrusted archives.
            continue;
        }
        if entry.size() > MAX_EXTRACT_FILE_BYTES {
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

fn ensure_snapshot(source: &SourceConfig, cache: &Path, skip_fetch: bool) -> Result<(String, PathBuf)> {
    let commit = resolve_commit(&source.repo, &source.git_ref)?;
    let root = cache_root(cache, &source.id, &commit);
    let marker = root.join(".ocsm-extracted");
    if marker.exists() {
        return Ok((commit, root));
    }
    if skip_fetch {
        bail!(
            "для {}@{} нет кэша ({}), а установлен --skip-fetch",
            source.repo,
            commit,
            root.display()
        );
    }
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let tar_path = cache.join(&source.id).join(format!("{commit}.tar.gz"));
    println!("  скачивание {}@{}...", source.repo, &commit[..12]);
    let bytes = download_tarball(&source.repo, &commit, &tar_path)?;
    let files = extract_tar_gz(&tar_path, &root)?;
    let _ = fs::remove_file(&tar_path);
    fs::write(&marker, format!("{commit}\n{bytes}\n{files}\n"))?;
    println!("  распаковано файлов: {files}");
    Ok((commit, root))
}

fn detect_license(root: &Path) -> String {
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
        let p = root.join(name);
        if let Ok(raw) = fs::read_to_string(p) {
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
            if head.contains("mit license") || (head.contains("permission is hereby granted, free of charge") && head.contains("the software is provided \"as is\"")) {
                return "MIT".into();
            }
            if head.contains("redistribution and use in source and binary forms") {
                if head.contains("neither the name") {
                    return "BSD-3-Clause".into();
                }
                return "BSD-2-Clause".into();
            }
            if head.contains("creative commons") {
                return "CC".into();
            }
            if head.contains("unlicense") {
                return "Unlicense".into();
            }
            return "custom".into();
        }
    }
    "unknown".into()
}

fn category_rank(id: &str) -> usize {
    categories()
        .iter()
        .position(|c| c.id == id)
        .unwrap_or(usize::MAX)
}

fn build_catalog(
    sources_path: &Path,
    overrides_path: Option<&Path>,
    translations_path: Option<&Path>,
    out_dir: &Path,
    cache: &Path,
    only: Option<&str>,
    version: Option<&str>,
    skip_fetch: bool,
) -> Result<Catalog> {
    let sources_file = load_sources(sources_path)?;
    let overrides = load_overrides(overrides_path)?;
    let translations = load_translations(translations_path)?;
    if !translations.translations.is_empty() {
        println!("переводов описаний загружено: {}", translations.translations.len());
    }
    let mut enabled: Vec<(usize, SourceConfig)> = sources_file
        .sources
        .into_iter()
        .enumerate()
        .filter(|(_, s)| s.enabled)
        .collect();
    if let Some(only_id) = only {
        enabled.retain(|(_, s)| s.id == only_id);
        if enabled.is_empty() {
            bail!("источник с id '{only_id}' не найден или отключён");
        }
    }
    let max_sources = enabled.len();

    let mut all_entries = Vec::new();
    let mut catalog_sources: Vec<CatalogSource> = Vec::new();
    let mut blocked_excluded = 0usize;
    let mut invalid_excluded = 0usize;
    let mut duplicate_candidates = 0usize;
    let mut source_order: BTreeMap<String, usize> = BTreeMap::new();

    for (idx, source) in &enabled {
        println!("[{}] {} ({})", idx + 1, source.id, source.repo);
        let (commit, root) = match ensure_snapshot(source, cache, skip_fetch) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("  ОШИБКА источника {}: {e:#}", source.id);
                continue;
            }
        };
        let license = source
            .license
            .clone()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| detect_license(&root));
        let opts = DiscoveryOptions {
            source_id: source.id.clone(),
            repo: source.repo.clone(),
            commit: commit.clone(),
            include: source.include.clone(),
            exclude: source.exclude.clone(),
            trust: source.trust,
            default_category: source.default_category.clone(),
            tags: source.tags.clone(),
            license: if license == "unknown" { None } else { Some(license.clone()) },
        };
        let outcome = discover_skills(&root, &opts);
        let mut kept = 0usize;
        for mut entry in outcome.skills {
            if entry.summary_ru.is_none() {
                if let Some(ru) = translations.translations.get(&entry.id) {
                    if !ru.trim().is_empty() {
                        entry.summary_ru = Some(ru.clone());
                    }
                }
            }
            if let Some(ov) = overrides.skills.get(&entry.id) {
                if let Some(cat) = &ov.category {
                    if categories().iter().any(|c| c.id == cat) {
                        entry.category = cat.clone();
                    }
                }
                if let Some(sum) = &ov.summary_ru {
                    entry.summary_ru = Some(sum.clone());
                }
                if let Some(tags) = &ov.tags {
                    for t in tags {
                        let t = t.to_ascii_lowercase();
                        if !entry.tags.contains(&t) {
                            entry.tags.push(t);
                        }
                    }
                    entry.tags.truncate(16);
                }
            }
            // Sources such as 1C packs can force one category for every skill they contain.
            if source.force_category {
                if let Some(cat) = &source.default_category {
                    if categories().iter().any(|c| c.id == cat) {
                        entry.category = cat.clone();
                    }
                }
            }
            // A skill with unknown license cannot be "verified".
            if entry.trust == TrustLevel::Verified && license == "unknown" {
                entry.trust = TrustLevel::Scanned;
                entry.source.trust = TrustLevel::Scanned;
            }
            source_order.insert(source.id.clone(), *idx);
            all_entries.push(entry);
            kept += 1;
        }
        let blocked = outcome
            .rejected
            .iter()
            .filter(|r| r.reason.contains("сканер безопасности"))
            .count();
        let other_invalid = outcome.rejected.len().saturating_sub(blocked);
        blocked_excluded += blocked;
        invalid_excluded += other_invalid;
        duplicate_candidates += outcome.duplicate_candidates;
        println!(
            "  навыков: {kept}, отклонено сканером: {blocked}, прочих отклонено: {other_invalid}, дублей в источнике: {}",
            outcome.duplicate_candidates
        );
        if kept == 0 {
            for r in outcome.rejected.iter().take(5) {
                println!("    отклонён {}: {}", r.path, r.reason);
            }
        }
        catalog_sources.push(CatalogSource {
            id: source.id.clone(),
            repo: source.repo.clone(),
            commit,
            license,
            trust: source.trust,
            url: format!("https://github.com/{}", source.repo),
            skill_count: kept,
        });
    }

    // Group by ID, rank variants, keep at most MAX_VARIANTS_PER_ID.
    let mut grouped: BTreeMap<String, Vec<ocsm_core::SkillEntry>> = BTreeMap::new();
    for mut e in all_entries {
        e.primary = false;
        grouped.entry(e.id.clone()).or_default().push(e);
    }
    let mut kept_entries: Vec<ocsm_core::SkillEntry> = Vec::new();
    let mut duplicate_variants = 0usize;
    for (_id, mut variants) in grouped {
        variants.sort_by(|a, b| {
            a.trust
                .rank()
                .cmp(&b.trust.rank())
                .then(
                    source_order
                        .get(&a.source.source_id)
                        .unwrap_or(&usize::MAX)
                        .cmp(source_order.get(&b.source.source_id).unwrap_or(&usize::MAX)),
                )
                .then(a.source.commit.cmp(&b.source.commit))
                .then(a.total_size.cmp(&b.total_size))
                .then(a.source.path.cmp(&b.source.path))
                .then(a.manifest_hash.cmp(&b.manifest_hash))
        });
        duplicate_variants += variants.len().saturating_sub(MAX_VARIANTS_PER_ID);
        variants.truncate(MAX_VARIANTS_PER_ID);
        let _ = duplicate_candidates;
        if let Some(first) = variants.first_mut() {
            first.primary = true;
        }
        kept_entries.extend(variants);
    }

    // Update per-source kept counts after variant truncation.
    let mut kept_by_source: BTreeMap<String, usize> = BTreeMap::new();
    for e in &kept_entries {
        *kept_by_source.entry(e.source.source_id.clone()).or_default() += 1;
    }
    for s in &mut catalog_sources {
        s.skill_count = *kept_by_source.get(&s.id).unwrap_or(&0);
    }

    kept_entries.sort_by(|a, b| {
        category_rank(&a.category)
            .cmp(&category_rank(&b.category))
            .then(a.id.cmp(&b.id))
            .then((!a.primary).cmp(&(!b.primary)))
            .then(a.trust.rank().cmp(&b.trust.rank()))
            .then(a.source.source_id.cmp(&b.source.source_id))
    });

    let unique_ids = kept_entries
        .iter()
        .map(|e| e.id.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let verified = kept_entries.iter().filter(|e| e.trust == TrustLevel::Verified).count();
    let scanned = kept_entries.iter().filter(|e| e.trust == TrustLevel::Scanned).count();
    let community = kept_entries.iter().filter(|e| e.trust == TrustLevel::Community).count();
    let with_scripts = kept_entries
        .iter()
        .filter(|e| e.files.iter().any(|f| {
            let ext = f.path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            matches!(ext.as_str(), "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "sh" | "bash" | "ps1" | "bat" | "cmd" | "rb" | "php" | "go" | "rs" | "java" | "lua")
        }))
        .count();

    let now = chrono::Utc::now();
    let version = version
        .map(|v| v.to_string())
        .unwrap_or_else(|| format!("{}.1", now.format("%Y.%m.%d")));

    let catalog = Catalog {
        schema_version: SCHEMA_VERSION,
        version: version.clone(),
        generated_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        min_app_version: Some("0.1.0".into()),
        stats: CatalogStats {
            entries: kept_entries.len(),
            unique_ids,
            verified,
            scanned,
            community,
            blocked_excluded,
            invalid_excluded,
            duplicate_variants,
            with_scripts,
        },
        sources: catalog_sources,
        skills: kept_entries,
    };
    catalog.validate_basic().map_err(|e| anyhow!(e))?;
    if catalog.skills.is_empty() {
        bail!("каталог получился пустым — проверьте include-пути источников");
    }

    fs::create_dir_all(out_dir)?;
    let catalog_path = out_dir.join("catalog.json");
    let bytes = serde_json::to_vec(&catalog)?;
    fs::write(&catalog_path, &bytes)?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha = hex::encode(hasher.finalize());
    let latest = Latest {
        version: version.clone(),
        generated_at: catalog.generated_at.clone(),
        sha256: sha.clone(),
        size: bytes.len() as u64,
        entries: catalog.stats.entries,
        unique_ids: catalog.stats.unique_ids,
        verified,
        scanned,
        community,
        catalog: "catalog.json".into(),
        signature: "catalog.json.sig".into(),
    };
    fs::write(
        out_dir.join("latest.json"),
        serde_json::to_vec_pretty(&latest)?,
    )?;

    println!(
        "\nГотово: {} записей, {} уникальных ID (verified {}, scanned {}, community {}), {} источников",
        catalog.stats.entries,
        catalog.stats.unique_ids,
        verified,
        scanned,
        community,
        catalog.sources.len()
    );
    println!("catalog: {} ({} байт, sha256 {})", catalog_path.display(), bytes.len(), sha);
    println!("обработано источников: {}/{}", catalog.sources.len(), max_sources);
    Ok(catalog)
}

fn sign_file(file: &Path, key_b64: &str, out: &Path) -> Result<()> {
    let key_bytes = base64::engine::general_purpose::STANDARD
        .decode(key_b64.trim())
        .context("ключ должен быть base64 (32 байта)")?;
    let key_arr: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| anyhow!("ключ должен быть длиной 32 байта"))?;
    let signing = SigningKey::from_bytes(&key_arr);
    let data = fs::read(file)?;
    let sig = signing.sign(&data);
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());
    fs::write(out, sig_b64)?;
    println!("подпись: {}", out.display());
    println!(
        "публичный ключ: {}",
        base64::engine::general_purpose::STANDARD.encode(signing.verifying_key().to_bytes())
    );
    Ok(())
}

fn keygen() -> Result<()> {
    let mut csprng = rand_core::OsRng;
    let signing = SigningKey::generate(&mut csprng);
    let priv_b64 = base64::engine::general_purpose::STANDARD.encode(signing.to_bytes());
    let pub_b64 = base64::engine::general_purpose::STANDARD
        .encode(signing.verifying_key().to_bytes());
    println!("PRIVATE_KEY={priv_b64}");
    println!("PUBLIC_KEY={pub_b64}");
    Ok(())
}

fn info(path: &Path) -> Result<()> {
    let raw = fs::read_to_string(path)?;
    let catalog: Catalog = serde_json::from_str(&raw)?;
    catalog.validate_basic().map_err(|e| anyhow!(e))?;
    println!("version: {}", catalog.version);
    println!("generated: {}", catalog.generated_at);
    println!("stats: {}", serde_json::to_string(&catalog.stats)?);
    println!("sources: {}", catalog.sources.len());
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Build {
            sources,
            overrides,
            translations,
            out,
            cache,
            only,
            version,
            skip_fetch,
        } => {
            build_catalog(
                &sources,
                overrides.as_deref(),
                translations.as_deref(),
                &out,
                &cache,
                only.as_deref(),
                version.as_deref(),
                skip_fetch,
            )?;
        }
        Cmd::Sign { file, key, out } => sign_file(&file, &key, &out)?,
        Cmd::Keygen => keygen()?,
        Cmd::Info { catalog } => info(&catalog)?,
    }
    Ok(())
}

// Keep unused warnings away for helper used only in tests/next iterations.
#[allow(dead_code)]
fn _write_all(mut w: impl Write, data: &[u8]) -> std::io::Result<()> {
    w.write_all(data)
}

#[allow(dead_code)]
fn _default_sources() -> SourcesFile {
    default_sources()
}
