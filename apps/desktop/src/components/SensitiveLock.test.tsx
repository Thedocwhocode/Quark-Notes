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
});
