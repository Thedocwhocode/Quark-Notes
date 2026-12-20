// The "left out" notice of an export (phase 20, 8b2b): it puts the
// sensitive articles in only on the person's word, and with the drawer
// closed asks for the vault password first, in place.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { SensitiveOpenContext, SensitiveUnlockContext } from "../lib/sensitive";
import { GuardedLeftOut } from "./GuardedLeftOut";

/** The notice with the drawer `open` or not, and Rust's unlock as `unlock`. */
function show(open: boolean, unlock: (pw: string) => Promise<void>, busy = false) {
  const onInclude = vi.fn();
  render(
    <SensitiveOpenContext.Provider value={open}>
      <SensitiveUnlockContext.Provider value={unlock}>
        <GuardedLeftOut text="1 referência ficou de fora." onInclude={onInclude} busy={busy} />
      </SensitiveUnlockContext.Provider>
    </SensitiveOpenContext.Provider>,
  );
  return onInclude;
}

const include = () => screen.getByShadowText("Incluir mesmo assim");
const typePassword = async (pw: string) => {
  const input = (await screen.findAllByShadowLabelText(/senha/i, { selector: "input" }))[0];
  fireEvent.input(input, { target: { value: pw } });
  fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
};

describe("GuardedLeftOut", () => {
  it("says what was left out and, with the drawer open, includes it at once", () => {
    const unlock = vi.fn(() => Promise.resolve());
    const onInclude = show(true, unlock);
    expect(screen.getByShadowText(/1 referência ficou de fora\./)).toBeTruthy();
    fireEvent.click(include());
    expect(onInclude).toHaveBeenCalledTimes(1);
    expect(unlock).not.toHaveBeenCalled();
  });

  it("asks for the password first when the drawer is closed, then includes", async () => {
    const unlock = vi.fn(() => Promise.resolve());
    const onInclude = show(false, unlock);
    fireEvent.click(include());
    expect(onInclude).not.toHaveBeenCalled();
    expect(await screen.findByShadowText(/sai do cofre/)).toBeTruthy();
    await typePassword("certa");
    await waitFor(() => expect(onInclude).toHaveBeenCalledTimes(1));
    expect(unlock).toHaveBeenCalledWith("certa");
  });

  it("includes nothing when the password is refused", async () => {
    const unlock = vi.fn(() => Promise.reject({ code: "wrong_password" }));
    const onInclude = show(false, unlock);
    fireEvent.click(include());
    await typePassword("errada");
    expect(await screen.findByShadowText("Senha incorreta.")).toBeTruthy();
    expect(onInclude).not.toHaveBeenCalled();
  });

  it("waits while an export runs", () => {
    show(true, vi.fn(() => Promise.resolve()), true);
    const button = include() as HTMLButtonElement;
    expect(button.disabled || button.hasAttribute("disabled")).toBe(true);
  });

  it("offers no button with the drawer closed and no way to ask for the password", () => {
    render(<GuardedLeftOut text="1 referência ficou de fora." onInclude={vi.fn()} />);
    expect(screen.getByShadowText(/1 referência ficou de fora\./)).toBeTruthy();
    expect(screen.queryByShadowText("Incluir mesmo assim")).toBeNull();
  });

  it("exports nothing when the notice goes while the password is checked", async () => {
    let finish: () => void = () => {};
    const unlock = vi.fn(() => new Promise<void>((r) => (finish = r)));
    const onInclude = vi.fn();
    const ui = (text: string) => (
      <SensitiveOpenContext.Provider value={false}>
        <SensitiveUnlockContext.Provider value={unlock}>
          <GuardedLeftOut text={text} onInclude={onInclude} />
        </SensitiveUnlockContext.Provider>
      </SensitiveOpenContext.Provider>
    );
    const { rerender } = render(ui("1 referência ficou de fora."));
    fireEvent.click(include());
    await typePassword("certa");
    await waitFor(() => expect(unlock).toHaveBeenCalled());
    // Another export's notice takes its place before the password is checked.
    rerender(ui("2 referências ficaram de fora."));
    finish();
    await new Promise((r) => setTimeout(r, 0));
    expect(onInclude).not.toHaveBeenCalled();
  });
});
