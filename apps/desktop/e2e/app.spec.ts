import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

const WCAG_TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

test("catalog and skill list have no automated WCAG A/AA violations", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "MCP-серверы для OpenCode" })).toBeVisible();
  await page.getByRole("button", { name: /^Каталог/ }).click();
  await expect(page.getByRole("heading", { name: /Хорошие навыки/ })).toBeVisible();
  await expect(page.getByText(/Многофазный аудит безопасности кода/i)).toBeVisible();
  await expect(page.locator(".stars-badge").first()).toBeVisible();

  const catalogResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(catalogResults.violations).toEqual([]);

  // Stars filter reduces the catalog.
  await page.getByLabel("Минимальное число звёзд").selectOption("10000");
  await expect(page.locator(".result-line")).not.toContainText("1 667");
  await page.getByLabel("Минимальное число звёзд").selectOption("all");

  // The dedicated 1C category is present and filters the catalog.
  await page.getByRole("button", { name: /^1С:Предприятие/ }).click();
  await expect(page.getByRole("button", { name: "1c-config-router", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "security-audit", exact: true })).toHaveCount(0);

  await page.getByRole("button", { name: /^Список/ }).click();
  await expect(page.getByRole("heading", { name: "Список навыков для OpenCode" })).toBeVisible();

  const listResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(listResults.violations).toEqual([]);

  await page.getByRole("button", { name: "Резервные копии", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Вернуть навык из резервной копии" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "security-audit", level: 3 })).toBeVisible();

  const backupResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(backupResults.violations).toEqual([]);

  await page.getByRole("button", { name: "Проверка и безопасность", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Совместимость и безопасность OpenCode" })).toBeVisible();
  await expect(page.getByText("MCP_SECRET_IN_CONFIG").first()).toBeVisible();

  const checkResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(checkResults.violations).toEqual([]);

  await page.getByRole("button", { name: "MCP", exact: true }).click();
  await expect(page.getByRole("heading", { name: "MCP-серверы для OpenCode" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Context7", level: 3 })).toBeVisible();
  await expect(page.locator(".stars-badge").first()).toBeVisible();
  const mcpResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(mcpResults.violations).toEqual([]);
});

test("agent and AGENTS.md editors save with backup, diff preview and history", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Проверка и безопасность", exact: true }).click();
  await page.getByRole("tab", { name: /^Agents/ }).click();

  const reviewer = page.locator("article.check-item", { hasText: "reviewer" }).first();
  await reviewer.getByRole("button", { name: "Редактировать" }).click();
  const agentDialog = page.getByRole("dialog", { name: "Редактирование агента" });
  await expect(agentDialog).toBeVisible();
  const area = agentDialog.getByRole("textbox", { name: "Содержимое Markdown" });
  await expect(area).toHaveValue(/Проверяй изменения/);
  await area.fill((await area.inputValue()) + "\nДополнительная строка.");
  await agentDialog.getByText(/Предпросмотр изменений/).click();
  await expect(agentDialog.locator(".diff-preview")).toContainText("+ Дополнительная строка.");
  await agentDialog.getByRole("button", { name: "Сохранить", exact: true }).click();
  await expect(page.locator(".toast.success").last()).toContainText("сохранён");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("tab", { name: /^Правила/ }).click();
  await page.getByRole("button", { name: "Глобальный AGENTS.md" }).click();
  const ruleDialog = page.getByRole("dialog", { name: "Глобальные правила (AGENTS.md)" });
  await expect(ruleDialog).toBeVisible();
  await ruleDialog.getByRole("button", { name: "Базовые правила" }).click();
  await ruleDialog.getByRole("button", { name: "Сохранить", exact: true }).click();
  await expect(page.locator(".toast.success").last()).toContainText("Правила сохранены");

  await page.getByRole("button", { name: "Резервные копии", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Копии правил и агентов" })).toBeVisible();
  await expect(page.getByText("Правила", { exact: true }).last()).toBeVisible();
});

test("MCP catalog configures a server and saves a config backup", async ({ page }) => {
  await page.goto("/");
  // MCP is a visible top-level navigation item.
  await page.getByRole("button", { name: "MCP", exact: true }).click();
  await expect(page.getByRole("heading", { name: "MCP-серверы для OpenCode" })).toBeVisible();
  await page.getByRole("button", { name: "Браузер и тесты" }).click();
  await expect(page.getByRole("heading", { name: "Playwright MCP", level: 3 })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Context7", level: 3 })).toHaveCount(0);
  await page.getByRole("button", { name: "Все", exact: true }).click();
  const catalog = page.locator(".mcp-grid");
  await expect(catalog.getByRole("heading", { name: "Context7", level: 3 })).toBeVisible();
  await page.getByLabel("Минимальное число звёзд MCP").selectOption("10000");
  await expect(catalog.getByRole("heading", { name: "Neon MCP", level: 3 })).toHaveCount(0);
  await page.getByLabel("Минимальное число звёзд MCP").selectOption("all");
  await catalog.getByRole("button", { name: "Настроить" }).first().click();
  const form = page.getByRole("dialog", { name: "Новый MCP-сервер" });
  await expect(form).toBeVisible();
  await expect(form.locator(".backup-preview")).toContainText("https://mcp.context7.com/mcp");
  await form.getByRole("button", { name: "Сохранить MCP" }).click();
  await expect(page.locator(".toast.success").last()).toContainText("MCP «context7» сохранён");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByRole("button", { name: "Резервные копии", exact: true }).click();
  await expect(page.getByText("Конфигурация MCP").first()).toBeVisible();

  // OpenCode helper skill installation for global/project.
  await page.getByRole("button", { name: "MCP", exact: true }).click();
  await page.getByRole("button", { name: "Подключить OpenCode" }).click();
  const bridge = page.getByRole("dialog", { name: "Подключить OpenCode к Skills Manager" });
  await expect(bridge).toBeVisible();
  await bridge.getByRole("button", { name: "Установить глобально" }).click();
  await expect(page.locator(".toast.success").last()).toContainText("Помощник OpenCode установлен");
});

test("profiles apply with preview, record history and rollback; library tab opens", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Профили", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Профили OpenCode и локальная библиотека" })).toBeVisible();
  const profileCard = page.locator("article.profile-card", { hasText: "1С:Предприятие" }).first();
  await profileCard.getByRole("button", { name: "Применить" }).click();
  const applyDialog = page.getByRole("dialog", { name: /Применить профиль/ });
  await expect(applyDialog).toBeVisible();
  await expect(applyDialog).toContainText("1c-cf-init");
  await applyDialog.getByRole("button", { name: "Применить профиль", exact: true }).click();
  await expect(page.locator(".toast.success").last()).toContainText("применён");
  await expect(page.getByRole("heading", { name: "История применения профилей" })).toBeVisible();
  await page.getByRole("button", { name: "Откатить профиль" }).first().click();
  const rollbackDialog = page.getByRole("dialog", { name: /Откатить профиль/ });
  await rollbackDialog.getByRole("button", { name: "Откатить", exact: true }).click();
  await expect(page.locator(".toast.success").last()).toContainText("откатан");

  await page.getByRole("tab", { name: /Библиотека/ }).click();
  await expect(page.getByRole("button", { name: "Импортировать папку навыка" })).toBeVisible();
  await expect(page.getByText("Библиотека пуста")).toBeVisible();
});

test("backup manager previews, restores and deletes backups", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Резервные копии", exact: true }).click();

  const projectBackup = page.locator("article.backup-card", { hasText: "frontend-ui-engineering" });
  await projectBackup.getByRole("button", { name: "Подробнее" }).click();
  await expect(projectBackup.getByText("Предпросмотр SKILL.md")).toBeVisible();
  await expect(projectBackup.locator(".backup-preview")).toContainText("frontend-ui-engineering");

  await projectBackup.getByRole("button", { name: "Восстановить", exact: true }).click();
  const restoreDialog = page.getByRole("dialog", { name: "Восстановить frontend-ui-engineering" });
  await expect(restoreDialog).toBeVisible();
  await expect(restoreDialog.locator(".project-path")).toHaveText("D:\\Projects\\demo-app");
  await restoreDialog.getByRole("button", { name: "Восстановить", exact: true }).click();
  await expect(page.locator(".toast.success").last()).toContainText("frontend-ui-engineering восстановлен");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("button", { name: /^Установленные/ }).click();
  await expect(page.getByRole("heading", { name: "frontend-ui-engineering", level: 3 })).toBeVisible();

  await page.getByRole("button", { name: "Резервные копии", exact: true }).click();
  const securityBackup = page.locator("article.backup-card", { hasText: "security-audit" });
  await securityBackup.getByRole("button", { name: /Удалить резервную копию security-audit/ }).click();
  const deleteDialog = page.getByRole("dialog", { name: "Удалить резервную копию?" });
  await deleteDialog.getByRole("button", { name: "Удалить копию", exact: true }).click();
  await expect(page.locator(".toast.success").last()).toContainText("Резервная копия security-audit удалена");
  await expect(page.getByRole("heading", { name: "security-audit", level: 3 })).toHaveCount(0);
});

test("select a skill by Russian description, install it and export a prompt", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: /^Список/ }).click();
  await page.getByRole("textbox", { name: "Поиск по списку навыков" }).fill("frontend-ui-engineering");
  await expect(page.getByRole("button", { name: "frontend-ui-engineering", exact: true })).toBeVisible();
  await expect(page.getByText(/Создает качественные, доступные/i)).toBeVisible();

  await page.getByRole("button", { name: "Выбрать frontend-ui-engineering", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Убрать frontend-ui-engineering из выбора", exact: true }),
  ).toBeVisible();
  await expect(page.getByText(/выбрано/i).first()).toContainText("1");

  await page.getByRole("button", { name: /Установить выбранные/ }).first().click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText("frontend-ui-engineering")).toBeVisible();
  await dialog.getByRole("button", { name: /Установить 1/ }).click();
  await expect(page.locator(".toast.success")).toContainText("Установлено 1 из 1");

  await page.getByRole("button", { name: /Экспорт промпта/ }).click();
  const exportDialog = page.getByRole("dialog", { name: "Экспорт промпта для OpenCode" });
  await expect(exportDialog).toBeVisible();
  await expect(exportDialog.locator(".code-preview")).toContainText("Ты — OpenCode");
  await expect(exportDialog.locator(".code-preview")).toContainText("frontend-ui-engineering");
  await page.keyboard.press("Escape");
  await expect(exportDialog).toBeHidden();
});

test("skill details open from the keyboard and close with Escape", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: /^Каталог/ }).click();
  const title = page.getByRole("button", { name: "security-audit", exact: true }).first();
  await title.focus();
  await page.keyboard.press("Enter");
  const drawer = page.getByRole("dialog", { name: /Навык security-audit/ });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole("button", { name: "Открыть на GitHub" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(title).toBeFocused();
});
