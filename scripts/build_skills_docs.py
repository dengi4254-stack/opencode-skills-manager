"""Generate the Russian human-readable skill list and compact JSON list.

Outputs:
  OPENCODE_SKILLS.md          - full catalog, grouped by category, Russian descriptions
  catalog-dist/opencode-skills.json - compact machine-readable Russian list
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

CATEGORIES = [
    ("dev", "Разработка и архитектура", "Планирование, спецификации, TDD, отладка, ревью, архитектура."),
    ("languages", "Языки и фреймворки", "Python, JS/TS, React, Next.js, Angular, Django, FastAPI, .NET, Go, Rust, C++."),
    ("infra", "Инфраструктура и DevOps", "Docker, Kubernetes, CI/CD, облака, сети, SRE, базы данных."),
    ("security", "Безопасность и качество", "Аудит кода, AppSec, тестирование, доступность, compliance."),
    ("data-ai", "Данные и AI/ML", "Data engineering, машинное обучение, LLM, evals, LLMOps."),
    ("planning", "Планирование и агентные workflow", "Декомпозиция, субагенты, контекст, память, оркестрация."),
    ("office", "Документы и офис", "Word, Excel, PowerPoint, PDF, OCR, презентации."),
    ("design", "Дизайн и медиа", "UI/UX, дизайн-системы, диаграммы, изображения, видео, анимация."),
    ("writing", "Тексты и коммуникации", "Редактура, контент, письма, резюме, обучение, переводы."),
    ("research", "Исследования и аналитика", "Deep research, рыночные исследования, академия, статистика."),
    ("product", "Продукт, бизнес и маркетинг", "Product management, PRD, growth, SEO, реклама, продажи, финансы, HR."),
    ("integrations", "Интеграции и автоматизация", "SaaS, MCP, браузер, GitHub, мессенджеры, соцсети."),
    ("1c", "1С:Предприятие", "Разработка, доработка и эксплуатация 1С: BSL, метаданные, формы, СКД, расширения, БСП, тестирование."),
    ("specialized", "Специализированные домены", "Игры, embedded, blockchain, fintech, медицина, IoT, CAD."),
    ("meta", "Мета-навыки и AI governance", "Создание и улучшение навыков, поиск, политики, guardrails."),
]
CAT_ORDER = {cid: i for i, (cid, _, _) in enumerate(CATEGORIES)}
CAT_TITLE = {cid: title for cid, title, _ in CATEGORIES}
TRUST_RANK = {"verified": 0, "scanned": 1, "community": 2}
TRUST_LABEL = {"verified": "Проверен", "scanned": "Просканирован", "community": "Сообщество"}
REPO = "dengi4254-stack/opencode-skills-manager"
CATALOG_URL = f"https://raw.githubusercontent.com/{REPO}/main/catalog-dist/catalog.json"
LIST_URL = f"https://raw.githubusercontent.com/{REPO}/main/OPENCODE_SKILLS.md"


def clean(text: str) -> str:
    return " ".join((text or "").split())


def markdown(entries: list[dict], catalog: dict, selected: bool = False) -> str:
    version = catalog.get("version", "")
    generated = catalog.get("generated_at", "")
    now = generated.replace("T", " ").replace("Z", " UTC")
    title = "Выбранные навыки OpenCode (на русском)" if selected else "Список навыков OpenCode (на русском)"
    lines: list[str] = []
    lines.append(f"# {title}")
    lines.append("")
    lines.append(
        f"Каталог: **версия {version}** · сформировано {generated[:10]} · "
        f"навыков в файле: **{len(entries)}** · всего в каталоге: **{catalog['stats']['unique_ids']}**"
    )
    lines.append("")
    lines.append("## Как этим пользоваться")
    lines.append("")
    lines.append(
        "Этот файл можно передать новому OpenCode или прочитать самому. Он содержит русские описания всех навыков, "
        "источник, уровень доверия и лицензию. Идентификатор в обратных кавычках — это ID навыка в OpenCode."
    )
    lines.append("")
    lines.append("**Выбрать и установить через программу:**")
    lines.append("")
    lines.append("1. Откройте приложение **OpenCode Skills Manager** (вкладка «Список»).")
    lines.append("2. Отметьте нужные навыки или найдите их по русскому описанию.")
    lines.append("3. Нажмите **«Установить выбранные»** — приложение скачает файлы, проверит SHA-256, просканирует и установит их в `%USERPROFILE%\\.config\\opencode\\skills`.")
    lines.append("4. Для установки через новый OpenCode нажмите **«Экспорт промпта»**: приложение сформирует промпт, манифест с URL и SHA-256 и PowerShell-скрипт.")
    lines.append("")
    lines.append("**Если вы передаёте этот файл новому OpenCode, используйте такой промпт:**")
    lines.append("")
    lines.append("> Прочитай приложенный список навыков OpenCode. Если я попрошу подобрать навыки под задачу — выбери подходящие по русским описаниям и предложи установить их через OpenCode Skills Manager (вкладка «Список» → «Установить выбранные» или «Экспорт промпта»). Не придумывай URL и не запускай скрипты навыков без моего подтверждения. Каталог: " + CATALOG_URL)
    lines.append("")
    lines.append(f"Этот список также доступен по адресу: {LIST_URL}")
    lines.append("")
    lines.append("## Обозначения")
    lines.append("")
    lines.append("- **Проверен** — проверенный источник, структура и сканирование пройдены.")
    lines.append("- **Просканирован** — автоматическая проверка структуры и безопасности.")
    lines.append("- **Сообщество** — автоматически добавленный или пользовательский источник; устанавливайте после проверки.")
    lines.append("")

    by_cat: dict[str, list[dict]] = {cid: [] for cid, _, _ in CATEGORIES}
    for e in entries:
        by_cat.setdefault(e["category"], []).append(e)

    for cid, ctitle, cdesc in CATEGORIES:
        items = by_cat.get(cid) or []
        if not items:
            continue
        items.sort(key=lambda e: (TRUST_RANK.get(e["trust"], 9), e["id"]))
        lines.append(f"## {ctitle} ({len(items)})")
        lines.append("")
        lines.append(f"*{cdesc}*")
        lines.append("")
        for e in items:
            desc = clean(e.get("summary_ru") or e["description"])
            trust = TRUST_LABEL.get(e["trust"], e["trust"])
            lic = e.get("license") or e["source"].get("license") or "unknown"
            src = e["source"]
            lines.append(f"- **`{e['id']}`** · {trust} · *{src['repo']}* · {lic}")
            lines.append(f"  {desc}")
        lines.append("")

    # Any unknown categories (should not happen) are appended as well.
    known = {cid for cid, _, _ in CATEGORIES}
    rest = [e for e in entries if e["category"] not in known]
    if rest:
        lines.append(f"## Другие навыки ({len(rest)})")
        lines.append("")
        for e in sorted(rest, key=lambda x: x["id"]):
            desc = clean(e.get("summary_ru") or e["description"])
            lines.append(f"- **`{e['id']}`** · {TRUST_LABEL.get(e['trust'], e['trust'])} · *{e['source']['repo']}*")
            lines.append(f"  {desc}")
        lines.append("")

    lines.append("---")
    lines.append("")
    lines.append(f"Сформировано OpenCode Skills Manager · {now} · источник: https://github.com/{REPO}")
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--catalog", default="catalog-dist/catalog.json")
    ap.add_argument("--md", default="OPENCODE_SKILLS.md")
    ap.add_argument("--json-out", default="catalog-dist/opencode-skills.json")
    args = ap.parse_args()

    catalog = json.loads(Path(args.catalog).read_text(encoding="utf-8"))
    primaries = [s for s in catalog["skills"] if s.get("primary")]

    md = markdown(primaries, catalog, selected=False)
    Path(args.md).write_text(md, encoding="utf-8", newline="\n")
    # Also keep a copy next to the distributed catalog for direct raw access.
    Path(args.catalog).with_name("OPENCODE_SKILLS.md").write_text(md, encoding="utf-8", newline="\n")

    out = {
        "schemaVersion": 1,
        "catalogVersion": catalog["version"],
        "generatedAt": catalog["generated_at"],
        "language": "ru",
        "repository": f"https://github.com/{REPO}",
        "catalogUrl": CATALOG_URL,
        "listUrl": LIST_URL,
        "count": len(primaries),
        "categories": [
            {"id": cid, "title": title, "description": desc}
            for cid, title, desc in CATEGORIES
        ],
        "skills": [
            {
                "id": s["id"],
                "name": s["display_name"],
                "descriptionRu": clean(s.get("summary_ru") or s["description"]),
                "category": s["category"],
                "categoryTitle": CAT_TITLE.get(s["category"], s["category"]),
                "trust": s["trust"],
                "license": s.get("license") or s["source"].get("license") or "unknown",
                "source": {
                    "repo": s["source"]["repo"],
                    "commit": s["source"]["commit"],
                    "path": s["source"]["path"],
                    "url": s["source"]["url"],
                },
                "tags": s.get("tags", []),
                "files": len(s.get("files", [])),
                "totalSize": s.get("total_size", 0),
            }
            for s in sorted(
                primaries,
                key=lambda e: (CAT_ORDER.get(e["category"], 999), TRUST_RANK.get(e["trust"], 9), e["id"]),
            )
        ],
    }
    Path(args.json_out).write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8", newline="\n")
    print(f"written {args.md} ({len(md)} chars), {args.catalog}/OPENCODE_SKILLS.md, {args.json_out} ({len(primaries)} skills)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
