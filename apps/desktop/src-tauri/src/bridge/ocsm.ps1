#requires -Version 5.1
# OpenCode Skills Manager helper: search and install skills from the pinned catalog.
param(
    [Parameter(Position = 0)]
    [ValidateSet('search', 'install', 'list-categories', 'list-installed')]
    [string]$Command = 'search',
    [string]$Query = '',
    [string]$Category = '',
    [string]$Id = '',
    [ValidateSet('project', 'global')]
    [string]$Scope = 'project',
    [string]$ProjectPath = (Get-Location).Path,
    [int]$MinStars = 0,
    [int]$Limit = 20
)
$ErrorActionPreference = 'Stop'
$CatalogUrl = 'https://raw.githubusercontent.com/dengi4254-stack/opencode-skills-manager/main/catalog-dist/catalog.json'
$LocalCatalog = Join-Path $env:LOCALAPPDATA 'OpenCodeSkillsManager\cache\catalog.json'

function Get-Catalog {
    if ($env:OPENCODE_SKILLS_CATALOG -and (Test-Path -LiteralPath $env:OPENCODE_SKILLS_CATALOG)) {
        return Get-Content -LiteralPath $env:OPENCODE_SKILLS_CATALOG -Raw -Encoding UTF8 | ConvertFrom-Json
    }
    if (Test-Path -LiteralPath $LocalCatalog) {
        try { return Get-Content -LiteralPath $LocalCatalog -Raw -Encoding UTF8 | ConvertFrom-Json } catch { }
    }
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $raw = (Invoke-WebRequest -Uri $CatalogUrl -UseBasicParsing -TimeoutSec 60).Content
    return $raw | ConvertFrom-Json
}

$catalog = Get-Catalog
$primary = @($catalog.skills | Where-Object { $_.primary -eq $true })

if ($Command -eq 'list-categories') {
    $primary | Group-Object category | Sort-Object Count -Descending | ForEach-Object { '{0,-16} {1}' -f $_.Name, $_.Count }
    return
}

if ($Command -eq 'search') {
    $items = $primary
    if ($Query) {
        $terms = $Query.ToLowerInvariant() -split '\s+'
        $items = $items | Where-Object {
            $text = (($_.id, $_.display_name, $_.description, $_.summary_ru, ($_.tags -join ' ')) -join ' ').ToLowerInvariant()
            $ok = $true
            foreach ($t in $terms) { if ($t -and -not $text.Contains($t)) { $ok = $false; break } }
            $ok
        }
    }
    if ($Category) {
        $items = $items | Where-Object { $_.category -eq $Category }
    }
    if ($MinStars -gt 0) {
        $items = $items | Where-Object { [int]$_.source.stars -ge $MinStars }
    }
    $items = $items | Sort-Object @{ Expression = { [int]$_.source.stars }; Descending = $true }, @{ Expression = { $_.id }; Descending = $false } | Select-Object -First $Limit
    if (-not $items) { Write-Output 'No skills found.'; return }
    foreach ($s in $items) {
        $stars = if ($null -ne $s.source.stars) { [int]$s.source.stars } else { 0 }
        Write-Output ('{0}  [{1}]  stars={2}  {3}' -f $s.id, $s.category, $stars, $s.source.repo)
        Write-Output ('    ' + $(if ($s.summary_ru) { $s.summary_ru } else { $s.description }))
    }
    return
}

if ($Command -eq 'list-installed') {
    $roots = @()
    $global = Join-Path $HOME '.config\opencode\skills'
    if (Test-Path -LiteralPath $global) { $roots += $global }
    if ($ProjectPath) {
        $p = Join-Path $ProjectPath '.opencode\skills'
        if (Test-Path -LiteralPath $p) { $roots += $p }
    }
    foreach ($root in $roots) {
        Write-Output ('# ' + $root)
        Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'SKILL.md') } | ForEach-Object { $_.Name }
    }
    return
}

if (-not $Id) { throw 'Specify -Id from the search results.' }
$skill = $primary | Where-Object { $_.id -eq $Id } | Select-Object -First 1
if (-not $skill) { throw "Skill '$Id' was not found in the catalog. Run search first." }
$targetRoot = if ($Scope -eq 'global') {
    Join-Path $HOME '.config\opencode\skills'
} else {
    if (-not $ProjectPath -or -not (Test-Path -LiteralPath $ProjectPath)) { throw 'Project folder not found. Pass -ProjectPath.' }
    Join-Path $ProjectPath '.opencode\skills'
}
$dest = Join-Path $targetRoot $skill.id
if (Test-Path -LiteralPath $dest) { throw "Conflict: skill '$($skill.id)' already exists at $dest." }
$staging = Join-Path ([IO.Path]::GetTempPath()) ('ocsm-skill-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $staging | Out-Null
try {
    $repo = $skill.source.repo
    $commit = $skill.source.commit
    $basePath = [string]$skill.source.path
    foreach ($f in $skill.files) {
        $rel = ([string]$f.path) -replace '/', [IO.Path]::DirectorySeparatorChar
        $out = Join-Path $staging $rel
        $parent = Split-Path -Parent $out
        if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        $urlPath = (($basePath, [string]$f.path) | Where-Object { $_ }) -join '/'
        $urlPath = ($urlPath -split '/' | ForEach-Object { [Uri]::EscapeDataString($_) }) -join '/'
        $url = 'https://raw.githubusercontent.com/' + $repo + '/' + $commit + '/' + $urlPath
        Invoke-WebRequest -Uri $url -OutFile $out -UseBasicParsing -TimeoutSec 120
        $actualSize = (Get-Item -LiteralPath $out).Length
        if ($actualSize -ne [int64]$f.size) { throw "Size mismatch for $($f.path)" }
        $actualHash = (Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actualHash -ne ([string]$f.sha256).ToLowerInvariant()) { throw "SHA-256 mismatch for $($f.path)" }
    }
    New-Item -ItemType Directory -Force -Path $targetRoot | Out-Null
    if (Test-Path -LiteralPath $dest) { throw "Conflict: skill '$($skill.id)' already exists." }
    Move-Item -LiteralPath $staging -Destination $dest
    Write-Output "Installed $($skill.id) to $dest"
}
finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue }
}
