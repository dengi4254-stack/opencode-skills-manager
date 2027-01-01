import json
from collections import Counter

with open("catalog-dist/catalog.json", encoding="utf-8") as f:
    c = json.load(f)

prim = [s for s in c["skills"] if s["primary"]]
# Diverse subset: prefer high-signal and recognizable skills, spread across categories.
wanted = {
    "security-audit", "test-driven-development", "last30days", "design", "docx", "xlsx", "pptx",
    "pdf", "brainstorming", "writing-plans", "systematic-debugging", "verification-before-completion",
    "frontend-ui-engineering", "accessibility-engineering", "rust-engineer", "rust-async-patterns",
    "code-quality", "composition-patterns", "design-system",
    "1c-config-router", "1c-cf-init", "1c-meta-compile", "1c-form-compile", "1c-skd-compile",
    "1c-bsl-validate", "1c-bsp-api", "1c-code-review",
    "code-review", "code-review-and-quality", "planning-with-files", "skill-creator",
    "frontend-design", "react-19", "nextjs-15", "react-best-practices", "kubernetes-specialist",
    "docker-expert", "cloud-architect", "ai-engineer", "llm-architect", "data-engineer",
    "bug-hunter", "ui-ux-pro-max", "powerpoint-generation", "find-skills", "mcp-builder",
    "theme-factory", "canvas-design", "webapp-testing", "web-design-guidelines", "ce-plan",
    "ce-code-review", "deep-research", "composio-cli", "github-integration", "docker-expert",
    "react-native", "composition-patterns", "ai-governance-auditor", "content-research-writer",
    "market-researcher", "research-analyst", "product-manager", "write-prd", "skill-creator",
}
picked = []
seen = set()
for s in prim:
    if s["id"] in wanted and s["id"] not in seen:
        picked.append(s)
        seen.add(s["id"])
# Fill with diverse primaries up to 7 per category.
per_cat = Counter(s["category"] for s in picked)
for s in prim:
    if s["id"] in seen:
        continue
    if per_cat[s["category"]] < 7:
        picked.append(s)
        seen.add(s["id"])
        per_cat[s["category"]] += 1
# Keep at most 90, sorted by category rank in original order.
picked = picked[:90]
ids = {s["id"] for s in picked}
# Include one alternate variant for a few IDs to exercise the UI.
extras = []
counts = Counter()
for s in c["skills"]:
    if not s["primary"] and s["id"] in ids and counts[s["id"]] < 1 and len(extras) < 8:
        extras.append(s)
        counts[s["id"]] += 1
skills = picked + extras
sources = [s for s in c["sources"] if s["id"] in {x["source"]["source_id"] for x in skills}]
out = {
    "schema_version": c["schema_version"],
    "version": c["version"],
    "generated_at": c["generated_at"],
    "min_app_version": c.get("min_app_version"),
    "stats": c["stats"],
    "sources": sources,
    "skills": skills,
}
with open("apps/desktop/src/mock-catalog.json", "w", encoding="utf-8") as f:
    json.dump(out, f, ensure_ascii=False, indent=1)
print("picked", len(skills), "categories", len({s["category"] for s in skills}), "size", len(json.dumps(out, ensure_ascii=False)))
