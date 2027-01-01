import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

const WCAG_TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

test("catalog and skill list have no automated WCAG A/AA violations", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /Хорошие навыки/ })).toBeVisible();
  await expect(page.getByText(/Многофазный аудит безопасности кода/i)).toBeVisible();

  const catalogResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(catalogResults.violations).toEqual([]);

  // The dedicated 1C category is present and filters the catalog.
  await page.getByRole("button", { name: /^1С:Предприятие/ }).click();
  await expect(page.getByRole("button", { name: "1c-config-router", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "security-audit", exact: true })).toHaveCount(0);

  await page.getByRole("button", { name: /^Список/ }).click();
  await expect(page.getByRole("heading", { name: "Список навыков для OpenCode" })).toBeVisible();

  const listResults = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(listResults.violations).toEqual([]);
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
