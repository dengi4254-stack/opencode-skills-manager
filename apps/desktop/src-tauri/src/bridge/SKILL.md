---
name: OpenCode Skills Manager
description: Search the OpenCode Skills Manager catalog and install needed skills globally or into the current project using pinned commits and SHA-256 verification.
---

# OpenCode Skills Manager helper

Use this skill when the user asks to find, choose, install, or set up OpenCode skills for the current project or globally, or asks what skills OpenCode Skills Manager has.

## Tools

Run the helper script from this skill directory with Windows PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ocsm.ps1 search -Query "1c forms" -MinStars 100
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ocsm.ps1 list-categories
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ocsm.ps1 install -Id "<skill-id>" -Scope project -ProjectPath (Get-Location).Path
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ocsm.ps1 install -Id "<skill-id>" -Scope global
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ocsm.ps1 list-installed
```

The catalog is read from the local cache of OpenCode Skills Manager when present; otherwise the script downloads the signed catalog source from GitHub. Installation uses only URLs pinned to the catalog commit, verifies size and SHA-256, never runs downloaded scripts, and refuses to overwrite an existing skill directory.

## Rules

1. First search the catalog (`search`) and choose only skills whose description matches the task.
2. Prefer `-Scope project` with the current project path unless the user explicitly asks for global installation.
3. Tell the user which skill IDs you are going to install and where before installing.
4. Never install a skill that is not present in the catalog. Never pass arbitrary URLs or commands to the script.
5. After installation, report the installed skill IDs and target folder, and remind that OpenCode picks up new skills in a new session.
6. For MCP servers, profiles, or file-based agents, use the OpenCode Skills Manager desktop application; this helper focuses on skills.
