import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { Alert, Button, IconButton, Snackbar, Tooltip } from ".";

afterEach(() => vi.useRealTimers());

describe("Snackbar", () => {
  it("puts words given alone on a surface, and leaves an alert as it is", () => {
    const { unmount } = render(<Snackbar open onClose={() => {}}>Diagrama no quadro.</Snackbar>);
    expect(document.querySelector(".qn-snackbar > .qn-alert")?.textContent).toContain("Diagrama no quadro.");
    unmount();
    render(<Snackbar open onClose={() => {}}><Alert severity="error">Não deu.</Alert></Snackbar>);
    expect(document.querySelectorAll(".qn-snackbar .qn-alert")).toHaveLength(1);
  });

  it("stays open while focus is inside, even after the pointer leaves", () => {
    vi.useFakeTimers();
    const onClose = vi.fn();
    render(
      <Snackbar open onClose={onClose} autoHideDuration={1000}>
        <button>Desfazer</button>
      </Snackbar>,
    );
    const box = document.querySelector(".qn-snackbar")!;
    fireEvent.focus(screen.getByRole("button", { name: "Desfazer" }));
    fireEvent.pointerEnter(box);
    fireEvent.pointerLeave(box);
    act(() => void vi.advanceTimersByTime(5000));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.blur(screen.getByRole("button", { name: "Desfazer" }));
    act(() => void vi.advanceTimersByTime(1000));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("starts its timer fresh when opened again after closing while hovered", () => {
    vi.useFakeTimers();
    const onClose = vi.fn();
    const { rerender } = render(
      <Snackbar open onClose={onClose} autoHideDuration={1000}>
        Salvo
      </Snackbar>,
    );
    fireEvent.pointerEnter(document.querySelector(".qn-snackbar")!);
    rerender(
      <Snackbar open={false} onClose={onClose} autoHideDuration={1000}>
        Salvo
      </Snackbar>,
    );
    rerender(
      <Snackbar open onClose={onClose} autoHideDuration={1000}>
        Salvo
      </Snackbar>,
    );
    act(() => void vi.advanceTimersByTime(1000));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("Tooltip", () => {
  const TEXT = "Junta todo o histórico da nota em um só retrato.";

  it("stays inside the window and goes below only when it does not fit above", () => {
    vi.useFakeTimers();
    const box = (r: Partial<DOMRect>) => ({ left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0, ...r }) as DOMRect;
    // A control 32px wide at `left`, `top`, under a tip of 200 by 60.
    const placed = (left: number, top: number) => {
      const spy = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
        return this.getAttribute("role") === "tooltip" ? box({ width: 200, height: 60 }) : box({ left, right: left + 32, top, bottom: top + 32, width: 32, height: 32 });
      });
      const { unmount } = render(
        <Tooltip title={TEXT}>
          <button>Compactar</button>
        </Tooltip>,
      );
      fireEvent.pointerEnter(document.querySelector(".qn-tooltip-anchor")!);
      act(() => void vi.advanceTimersByTime(400));
      const tip = document.querySelector<HTMLElement>("[role=tooltip]")!;
      const at = { x: parseFloat(tip.style.left), y: parseFloat(tip.style.top), below: tip.classList.contains("qn-below") };
      unmount();
      spy.mockRestore();
      return at;
    };
    expect(placed(400, 300)).toEqual({ x: 416, y: 294, below: false });
    // 40px above are enough for one line, not for this tip.
    expect(placed(400, 40)).toEqual({ x: 416, y: 78, below: true });
    expect(placed(0, 300).x).toBe(104);
    expect(placed(window.innerWidth - 32, 300).x).toBe(window.innerWidth - 104);
  });

  it("describes a native control, keeping its name and other descriptions", async () => {
    render(
      <>
        <span id="outra">Outra dica</span>
        <Tooltip title={TEXT}>
          <span>
            <button aria-describedby="outra">Compactar</button>
          </span>
        </Tooltip>
      </>,
    );
    const btn = screen.getByRole("button", { name: "Compactar" });
    await waitFor(() => expect((btn.getAttribute("aria-describedby") ?? "").split(" ").length).toBe(2));
    const ids = btn.getAttribute("aria-describedby")!.split(" ");
    expect(ids[0]).toBe("outra");
    expect(document.getElementById(ids[1])?.textContent).toBe(TEXT);
  });

  it("describes the control inside a Material button through an element reference", async () => {
    render(
      <Tooltip title={TEXT}>
        <span>
          <Button>Compactar histórico</Button>
        </span>
      </Tooltip>,
    );
    const inner = (await screen.findByShadowRole("button", { name: "Compactar histórico" })) as HTMLElement & {
      ariaDescribedByElements?: Element[];
    };
    await waitFor(() => expect(inner.ariaDescribedByElements?.[0]?.textContent).toBe(TEXT));
  });

  it("adds no description that only repeats the control's name", async () => {
    render(
      <Tooltip title="Nova nota">
        <IconButton label="Nova nota" icon="add" />
      </Tooltip>,
    );
    const inner = (await screen.findByShadowRole("button", { name: "Nova nota" })) as HTMLElement & {
      ariaDescribedByElements?: Element[];
    };
    await new Promise((r) => setTimeout(r, 20));
    expect(inner.ariaDescribedByElements ?? []).toHaveLength(0);
    expect(inner.hasAttribute("aria-describedby")).toBe(false);
  });
});
