"""Build catalog-dist/mcp-catalog.json from catalog/mcp-servers.json."""
from __future__ import annotations
import datetime as dt, json, os, sys, urllib.request
from pathlib import Path
SRC = Path("catalog/mcp-servers.json"); OUT = Path("catalog-dist/mcp-catalog.json")
def fetch_stars(repo: str, token: str | None) -> int | None:
    req = urllib.request.Request(f"https://api.github.com/repos/{repo}", headers={"User-Agent":"ocsm-mcp-catalog", "Accept":"application/vnd.github+json"})
    if token: req.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            return int(json.loads(r.read().decode("utf-8")).get("stargazers_count"))
    except Exception as e:
        print(f"warning: stars for {repo}: {e}", file=sys.stderr); return None
def main() -> int:
    data = json.loads(SRC.read_text(encoding="utf-8"))
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    skip = os.environ.get("OCSM_SKIP_STARS") == "1"
    updated = 0
    for s in data.get("servers", []):
        repo = s.get("repo")
        if not repo: continue
        if not skip:
            stars = fetch_stars(repo, token)
            if stars is not None: s["stars"] = stars; updated += 1
        if s.get("id"): s.setdefault("category", "dev")
    data["generatedAt"] = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"mcp catalog: {len(data.get('servers', []))} servers, stars updated: {updated}, generatedAt={data['generatedAt']}")
    return 0
if __name__ == "__main__": sys.exit(main())
