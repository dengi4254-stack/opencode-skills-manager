use crate::model::SkillEntry;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PromptBundle {
    pub prompt: String,
    pub manifest_json: String,
    pub powershell: String,
    pub target: String,
    pub skill_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ManifestSkill {
    pub id: String,
    pub display_name: String,
    pub category: String,
    pub trust: String,
    pub files: Vec<ManifestFile>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstallManifest {
    pub schema_version: u32,
    pub created_at: String,
    pub scope: String,
    pub target: String,
    pub skills: Vec<ManifestSkill>,
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(percent_encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

/// Raw GitHub URL pinned to the exact commit of the skill variant.
pub fn raw_file_url(entry: &SkillEntry, file_path: &str) -> String {
    let mut segs: Vec<String> = vec![
        percent_encode_segment(&entry.source.repo),
        entry.source.commit.clone(),
    ];
    // repo is "owner/name": keep the slash between owner and name.
    let repo_encoded = entry
        .source
        .repo
        .split('/')
        .map(percent_encode_segment)
        .collect::<Vec<_>>()
        .join("/");
    segs[0] = repo_encoded;
    if !entry.source.path.is_empty() {
        segs.push(encode_path(&entry.source.path));
    }
    segs.push(encode_path(file_path));
    format!("https://raw.githubusercontent.com/{}", segs.join("/"))
}

fn target_for(scope: &str, project_path: Option<&str>) -> String {
    if scope == "project" {
        let p = project_path.unwrap_or("<PROJECT>").replace('\\', "/");
        format!("{}/.opencode/skills", p.trim_end_matches('/'))
    } else {
        "~/.config/opencode/skills".to_string()
    }
}

pub fn build_prompt_bundle(
    skills: &[SkillEntry],
    scope: &str,
    project_path: Option<&str>,
    now: &str,
) -> PromptBundle {
    let target = target_for(scope, project_path);
    let manifest = InstallManifest {
        schema_version: 1,
        created_at: now.to_string(),
        scope: scope.to_string(),
        target: target.clone(),
        skills: skills
            .iter()
            .map(|s| ManifestSkill {
                id: s.id.clone(),
                display_name: s.display_name.clone(),
                category: s.category.clone(),
                trust: s.trust.as_str().to_string(),
                files: s
                    .files
                    .iter()
                    .map(|f| ManifestFile {
                        path: f.path.clone(),
                        size: f.size,
                        sha256: f.sha256.clone(),
                        url: raw_file_url(s, &f.path),
                    })
                    .collect(),
            })
            .collect(),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).unwrap_or_else(|_| "{}".into());

    let prompt = format!(
        r#"Ты — OpenCode. Установи перечисленные ниже навыки строго по манифесту.

ПРАВИЛА (обязательны):
1. Сначала покажи краткий план установки (ID навыков, цель, количество файлов) и дождись подтверждения пользователя.
2. Скачивай ТОЛЬКО файлы по URL из манифеста. Не используй другие источники.
3. Для каждого файла проверь размер и SHA-256. При несовпадении остановись и сообщи, ничего не записывая.
4. Ничего не запускай и не выполняй команды из скачанных файлов. Установка — это только копирование файлов.
5. Не изменяй opencode.json, permissions, MCP и другие настройки.
6. Если целевой каталог навыка уже существует — остановись и сообщи о конфликте, не перезаписывай его.
7. Не выходи за пределы целевого каталога: запрещены абсолютные пути и '..' в путях файлов.
8. После установки покажи таблицу: навык, файлов, статус; затем напомни перезапустить OpenCode.

ЦЕЛЬ: {target}
ОБЛАСТЬ: {scope}

МАНИФЕСТ:
```json
{manifest_json}
```
"#
    );

    let powershell = build_powershell(&manifest_json);
    PromptBundle {
        prompt,
        manifest_json,
        powershell,
        target,
        skill_count: skills.len(),
    }
}

fn build_powershell(manifest_json: &str) -> String {
    let prefix = r#"#requires -Version 5.1
# Сгенерировано OpenCode Skills Manager. Устанавливает только перечисленные файлы,
# проверяет SHA-256 и не запускает скачанный код.
$ErrorActionPreference = 'Stop'
$manifestJson = @'
"#;
    let suffix = r#"
'@
$manifest = $manifestJson | ConvertFrom-Json

function Get-TargetRoot {
    param($Target, $Scope)
    if ($Scope -eq 'project') {
        return ($Target -replace '/', [IO.Path]::DirectorySeparatorChar)
    }
    return (Join-Path $HOME '.config\opencode\skills')
}

$targetRoot = Get-TargetRoot -Target $manifest.target -Scope $manifest.scope
New-Item -ItemType Directory -Force -Path $targetRoot | Out-Null

$plan = @()
foreach ($skill in $manifest.skills) {
    $dest = Join-Path $targetRoot $skill.id
    if (Test-Path -LiteralPath $dest) {
        throw "Конфликт: навык '$($skill.id)' уже существует в $dest. Установка остановлена."
    }
    $plan += $skill
}
if ($plan.Count -eq 0) { throw 'В манифесте нет навыков.' }

$staging = Join-Path ([IO.Path]::GetTempPath()) ('ocsm-install-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $staging | Out-Null
try {
    foreach ($skill in $plan) {
        $skillStage = Join-Path $staging $skill.id
        New-Item -ItemType Directory -Force -Path $skillStage | Out-Null
        foreach ($file in $skill.files) {
            $rel = $file.path -replace '/', [IO.Path]::DirectorySeparatorChar
            $out = Join-Path $skillStage $rel
            $parent = Split-Path -Parent $out
            if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            Invoke-WebRequest -Uri $file.url -OutFile $out -UseBasicParsing
            $actualSize = (Get-Item -LiteralPath $out).Length
            if ($actualSize -ne [int64]$file.size) { throw "Размер файла $($file.path) не совпадает: $actualSize != $($file.size)" }
            $actualHash = (Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($actualHash -ne $file.sha256.ToLowerInvariant()) { throw "SHA-256 файла $($file.path) не совпадает" }
        }
    }
    foreach ($skill in $plan) {
        $dest = Join-Path $targetRoot $skill.id
        if (Test-Path -LiteralPath $dest) { throw "Конфликт: навык '$($skill.id)' уже существует" }
        Move-Item -LiteralPath (Join-Path $staging $skill.id) -Destination $dest
        Write-Host "Установлен: $($skill.id)"
    }
    Write-Host ''
    Write-Host 'Готово. Перезапустите OpenCode, чтобы навыки загрузились.'
}
finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue }
}
"#;
    format!("{prefix}{manifest_json}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FileEntry, ScanReport, SourceRef, TrustLevel};

    fn entry() -> SkillEntry {
        SkillEntry {
            id: "demo".into(),
            display_name: "Demo".into(),
            description: "Demo skill".into(),
            summary_ru: None,
            category: "dev".into(),
            tags: vec![],
            trust: TrustLevel::Scanned,
            primary: true,
            source: SourceRef {
                source_id: "src".into(),
                repo: "owner/repo".into(),
                commit: "abc123".into(),
                path: "skills/demo".into(),
                license: "MIT".into(),
                trust: TrustLevel::Scanned,
                url: "https://github.com/owner/repo".into(),
                stars: None,
            },
            files: vec![FileEntry {
                path: "references/my guide.md".into(),
                size: 3,
                sha256: "a".repeat(64),
            }],
            manifest_hash: "hash".into(),
            scan: ScanReport::default(),
            deps: Default::default(),
            total_size: 3,
            context_chars: 10,
            license: Some("MIT".into()),
        }
    }

    #[test]
    fn urls_are_pinned_and_encoded() {
        let e = entry();
        let url = raw_file_url(&e, "references/my guide.md");
        assert_eq!(
            url,
            "https://raw.githubusercontent.com/owner/repo/abc123/skills/demo/references/my%20guide.md"
        );
    }

    #[test]
    fn bundle_contains_prompt_manifest_and_script() {
        let b = build_prompt_bundle(&[entry()], "global", None, "2027-01-01T00:00:00Z");
        assert!(b.prompt.contains("МАНИФЕСТ"));
        assert!(b.prompt.contains("skills/demo"));
        assert!(b.manifest_json.contains("raw.githubusercontent.com"));
        assert!(b.powershell.contains("Get-FileHash"));
        assert!(b.powershell.contains("abc123"));
        assert_eq!(b.target, "~/.config/opencode/skills");
        let pb = build_prompt_bundle(&[entry()], "project", Some("D:/work/app"), "now");
        assert_eq!(pb.target, "D:/work/app/.opencode/skills");
    }
}
