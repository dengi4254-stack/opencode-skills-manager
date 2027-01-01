import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import Modal from "./Modal";

function Harness() {
  const [open, setOpen] = useState(false);
  return (
    <div>
      <button onClick={() => setOpen(true)}>Открыть окно</button>
      {open && (
        <Modal
          title="Тестовое окно"
          onClose={() => setOpen(false)}
          footer={<button onClick={() => setOpen(false)}>Готово</button>}
        >
          <button>Первая кнопка</button>
          <button>Вторая кнопка</button>
        </Modal>
      )}
    </div>
  );
}

describe("Modal focus trap", () => {
  it("focuses inside the dialog, traps Tab and closes on Escape", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const trigger = screen.getByRole("button", { name: "Открыть окно" });
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Тестовое окно" });
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));

    // Tabbing through all focusable elements must stay inside the dialog.
    for (let i = 0; i < 6; i += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("does not close on Escape while busy", async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(
      <Modal title="Занято" busy onClose={onClose}>
        <button>Действие</button>
      </Modal>,
    );
    await screen.findByRole("dialog", { name: "Занято" });
    await user.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
  });
});
