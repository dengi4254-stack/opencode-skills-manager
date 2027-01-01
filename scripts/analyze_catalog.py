import collections
import json
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "catalog-dist-test/catalog.json"
with open(path, encoding="utf-8") as f:
    c = json.load(f)

print("version:", c["version"])
print("stats:", c["stats"])
print("categories:", collections.Counter(s["category"] for s in c["skills"]).most_common())
print("trust:", collections.Counter(s["trust"] for s in c["skills"]))
print("scan:", collections.Counter(s["scan"]["status"] for s in c["skills"]))
print(
    "licenses:",
    collections.Counter((s.get("license") or s["source"].get("license")) for s in c["skills"]).most_common(15),
)
print("sources:")
for s in c["sources"]:
    print(f"  {s['id']}: {s['skill_count']} trust={s['trust']} license={s['license']} commit={s['commit'][:10]}")
print("primary categories:", collections.Counter(s["category"] for s in c["skills"] if s["primary"]).most_common())
print("last30days present?", any(s["id"] == "last30days" for s in c["skills"]))
print("top ids with variants:", collections.Counter(s["id"] for s in c["skills"]).most_common(10))
warn = collections.Counter()
for s in c["skills"]:
    for f in s["scan"]["findings"]:
        if f["severity"] == "warning":
            warn[f["code"]] += 1
print("warning codes:", warn.most_common(15))
print("empty categories:", [k for k, v in collections.Counter(s["category"] for s in c["skills"]).items() if not v])
