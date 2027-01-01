import { describe, expect, it } from "vitest";
import catalogJson from "./mock-catalog.json";
import { buildSkillsMarkdown } from "./skillsDoc";
import type { Catalog, SkillEntry } from "./types";

const catalog = catalogJson as unknown as Catalog;
const primary = catalog.skills.filter((s) => s.primary);

describe("Russian skill list", () => {
  it("covers every unique skill with a Russian description", () => {
    const ids = new Set(primary.map((s) => s.id));
    expect(ids.size).toBeGreaterThan(50);
    for (const id of ids) {
      const entry = primary.find((s) => s.id === id)!;
      expect(entry.summary_ru, `missing summary_ru for ${id}`).toBeTruthy();
      expect(entry.summary_ru).toMatch(/[А-Яа-яЁё]/);
    }
  });

  it("renders a full list with category headings and Russian descriptions", () => {
    const md = buildSkillsMarkdown(primary, catalog, false);
    expect(md).toContain("# Список навыков OpenCode (на русском)");
    expect(md).toContain("## Как этим пользоваться");
    expect(md).toContain("## Разработка и архитектура");
    expect(md).toContain("## 1С:Предприятие");
    expect(md).toContain("1c-config-router");
    expect(md).toContain("security-audit");
    expect(md).toContain("Многофазный аудит безопасности кода");
    expect(md).toContain("OPENCODE_SKILLS.md");
  });

  it("renders only selected skills with a selected title", () => {
    const selected = primary.filter((s) => ["security-audit", "docx"].includes(s.id));
    const md = buildSkillsMarkdown(selected, catalog, true);
    expect(md).toContain("# Выбранные навыки OpenCode (на русском)");
    expect(md).toContain("`security-audit`");
    expect(md).toContain("`docx`");
    expect(md).not.toContain("`last30days`");
    // Grouping is driven by category, and every rendered skill is included once.
    expect((md.match(/^- \*\*`/gm) ?? []).length).toBe(selected.length);
  });

  it("does not duplicate a skill when variants are passed", () => {
    const entry = primary.find((s) => s.id === "security-audit")!;
    const variant: SkillEntry = { ...entry, primary: false, manifest_hash: "other" };
    const md = buildSkillsMarkdown([entry, variant], catalog, false);
    expect((md.match(/`security-audit`/g) ?? []).length).toBe(1);
  });
});
