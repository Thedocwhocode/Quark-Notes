import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { Button, IconButton, Snackbar, Tooltip } from ".";

afterEach(() => vi.useRealTimers());

describe("Snackbar", () => {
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
