import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "./App";

describe("App shell with mock backend", () => {
  it("shows the Russian catalog and opens the skill list", async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findByRole("heading", { name: "MCP-серверы для OpenCode" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Каталог/ }));
    expect(await screen.findByRole("heading", { name: /Хорошие навыки/i })).toBeInTheDocument();
    expect(screen.getByText(/Многофазный аудит безопасности кода/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Список/ }));
    expect(await screen.findByRole("heading", { name: "Список навыков для OpenCode" })).toBeInTheDocument();

    const search = screen.getByRole("textbox", { name: "Поиск по списку навыков" });
    await user.type(search, "frontend-ui-engineering");
    const rowButton = await screen.findByRole("button", { name: "frontend-ui-engineering" });
    expect(rowButton).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Выбрать frontend-ui-engineering" }));
    await waitFor(() => expect(screen.getByText(/выбрано/i)).toHaveTextContent("1"));
    expect(screen.getByRole("button", { name: /Экспорт промпта/ })).toBeEnabled();
  });

  it("opens skill details with keyboard-accessible title and closes on Escape", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "MCP-серверы для OpenCode" });
    await user.click(screen.getByRole("button", { name: /^Каталог/ }));
    await screen.findByRole("heading", { name: /Хорошие навыки/i });
    const title = screen.getByRole("button", { name: "security-audit" });
    title.focus();
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: /Навык security-audit/i });
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: /Навык security-audit/i })).not.toBeInTheDocument());
  });
});
