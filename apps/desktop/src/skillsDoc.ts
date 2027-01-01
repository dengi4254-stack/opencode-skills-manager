import { CATEGORIES, trustLabel, type Catalog, type SkillEntry } from "./types";

const REPO = "dengi4254-stack/opencode-skills-manager";
const CATALOG_URL = `https://raw.githubusercontent.com/${REPO}/main/catalog-dist/catalog.json`;
const LIST_URL = `https://raw.githubusercontent.com/${REPO}/main/OPENCODE_SKILLS.md`;

// Keep document headings in sync with scripts/build_skills_docs.py.
const DOC_TITLES: Record<string, string> = {
  dev: "Разработка и архитектура",
  languages: "Языки и фреймворки",
  infra: "Инфраструктура и DevOps",
  security: "Безопасность и качество",
  "data-ai": "Данные и AI/ML",
  planning: "Планирование и агентные workflow",
  office: "Документы и офис",
  design: "Дизайн и медиа",
  writing: "Тексты и коммуникации",
  research: "Исследования и аналитика",
  product: "Продукт, бизнес и маркетинг",
  integrations: "Интеграции и автоматизация",
  "1c": "1С:Предприятие",
  specialized: "Специализированные домены",
  meta: "Мета-навыки и AI governance",
};

function clean(text: string): string {
  return (text || "").replace(/\s+/g, " ").trim();
}

function trustRank(t: string): number {
  return t === "verified" ? 0 : t === "scanned" ? 1 : 2;
}

function licenseOf(e: SkillEntry): string {
  return e.license || e.source.license || "unknown";
}

/** Mirrors scripts/build_skills_docs.py so exported files look the same. */
export function buildSkillsMarkdown(entries: SkillEntry[], catalog: Catalog, selected: boolean): string {
  const unique = new Map<string, SkillEntry>();
  for (const e of entries) {
    if (!unique.has(e.id)) unique.set(e.id, e);
  }
  const list = Array.from(unique.values());
  const generated = catalog.generated_at || "";
  const stamp = generated.replace("T", " ").replace("Z", " UTC");
  const title = selected ? "Выбранные навыки OpenCode (на русском)" : "Список навыков OpenCode (на русском)";

  const lines: string[] = [];
  lines.push(`# ${title}`);
  lines.push("");
  lines.push(
    `Каталог: **версия ${catalog.version}** · сформировано ${generated.slice(0, 10)} · навыков в файле: **${list.length}** · всего в каталоге: **${catalog.stats.unique_ids}**`,
  );
  lines.push("");
  lines.push("## Как этим пользоваться");
  lines.push("");
  lines.push(
    "Этот файл можно передать новому OpenCode или прочитать самому. Он содержит русские описания всех навыков, источник, уровень доверия и лицензию. Идентификатор в обратных кавычках — это ID навыка в OpenCode.",
  );
  lines.push("");
  lines.push("**Выбрать и установить через программу:**");
  lines.push("");
  lines.push("1. Откройте приложение **OpenCode Skills Manager** (вкладка «Список»).");
  lines.push("2. Отметьте нужные навыки или найдите их по русскому описанию.");
  lines.push(
    "3. Нажмите **«Установить выбранные»** — приложение скачает файлы, проверит SHA-256, просканирует и установит их в `%USERPROFILE%\\.config\\opencode\\skills`.",
  );
  lines.push(
    "4. Для установки через новый OpenCode нажмите **«Экспорт промпта»**: приложение сформирует промпт, манифест с URL и SHA-256 и PowerShell-скрипт.",
  );
  lines.push("");
  lines.push("**Если вы передаёте этот файл новому OpenCode, используйте такой промпт:**");
  lines.push("");
  lines.push(
    `> Прочитай приложенный список навыков OpenCode. Если я попрошу подобрать навыки под задачу — выбери подходящие по русским описаниям и предложи установить их через OpenCode Skills Manager (вкладка «Список» → «Установить выбранные» или «Экспорт промпта»). Не придумывай URL и не запускай скрипты навыков без моего подтверждения. Каталог: ${CATALOG_URL}`,
  );
  lines.push("");
  lines.push(`Этот список также доступен по адресу: ${LIST_URL}`);
  lines.push("");
  lines.push("## Обозначения");
  lines.push("");
  lines.push("- **Проверен** — проверенный источник, структура и сканирование пройдены.");
  lines.push("- **Просканирован** — автоматическая проверка структуры и безопасности.");
  lines.push("- **Сообщество** — автоматически добавленный или пользовательский источник; устанавливайте после проверки.");
  lines.push("");

  const byCat = new Map<string, SkillEntry[]>();
  for (const e of list) {
    const arr = byCat.get(e.category) ?? [];
    arr.push(e);
    byCat.set(e.category, arr);
  }

  const known = new Set(CATEGORIES.map((c) => c.id));
  for (const cat of CATEGORIES) {
    if (cat.id === "all") continue;
    const items = byCat.get(cat.id);
    if (!items || items.length === 0) continue;
    items.sort((a, b) => trustRank(a.trust) - trustRank(b.trust) || a.id.localeCompare(b.id));
    lines.push(`## ${DOC_TITLES[cat.id] ?? cat.title} (${items.length})`);
    lines.push("");
    lines.push(`*${cat.description}*`);
    lines.push("");
    for (const e of items) {
      const desc = clean(e.summary_ru || e.description);
      lines.push(`- **\`${e.id}\`** · ${trustLabel(e.trust)} · *${e.source.repo}* · ${licenseOf(e)}`);
      lines.push(`  ${desc}`);
    }
    lines.push("");
  }

  const rest = list.filter((e) => !known.has(e.category) || e.category === "all");
  if (rest.length > 0) {
    lines.push(`## Другие навыки (${rest.length})`);
    lines.push("");
    for (const e of rest.sort((a, b) => a.id.localeCompare(b.id))) {
      const desc = clean(e.summary_ru || e.description);
      lines.push(`- **\`${e.id}\`** · ${trustLabel(e.trust)} · *${e.source.repo}*`);
      lines.push(`  ${desc}`);
    }
    lines.push("");
  }

  lines.push("---");
  lines.push("");
  lines.push(`Сформировано OpenCode Skills Manager · ${stamp} · источник: https://github.com/${REPO}`);
  lines.push("");
  return lines.join("\n");
}
