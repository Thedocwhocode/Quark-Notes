import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { SensitiveLock } from "./SensitiveLock";

/** The password box's input, inside the text field's shadow root. */
const passwordInput = async () => (await screen.findAllByShadowLabelText(/senha/i, { selector: "input" }))[0];

describe("SensitiveLock", () => {
  it("names the note, and opens nothing until a password is typed", async () => {
    const unlock = vi.fn(() => Promise.resolve());
    render(<SensitiveLock title="Consulta de março" unlock={unlock} />);
    expect(screen.getByShadowText("Consulta de março")).toBeTruthy();
    const open = (await screen.findByShadowRole("button", { name: "Abrir" })) as HTMLButtonElement;
    expect(open.disabled).toBe(true);
    fireEvent.click(open);
    expect(unlock).not.toHaveBeenCalled();
  });

  it("hands the password to Rust and shows its refusal in words", async () => {
    const unlock = vi.fn((pw: string) => (pw === "certa" ? Promise.resolve() : Promise.reject({ code: "wrong_password" })));
    render(<SensitiveLock title="" unlock={unlock} />);
    expect(screen.getByShadowText("Sem título")).toBeTruthy();
    fireEvent.input(await passwordInput(), { target: { value: "errada" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    await waitFor(() => expect(unlock).toHaveBeenCalledWith("errada"));
    expect(await screen.findByShadowText("Senha incorreta.")).toBeTruthy();
  });

  it("takes the cursor when it opens, but not from a search being typed", async () => {
    const search = document.body.appendChild(document.createElement("input"));
    search.focus();
    const first = render(<SensitiveLock title="" unlock={vi.fn()} />);
    await passwordInput();
    await new Promise((r) => setTimeout(r, 20));
    expect(document.activeElement).toBe(search);
    first.unmount();
    search.remove();
    render(<SensitiveLock title="" unlock={vi.fn()} />);
    await waitFor(() => expect(document.activeElement?.tagName.toLowerCase()).toBe("md-outlined-text-field"));
  });
});
