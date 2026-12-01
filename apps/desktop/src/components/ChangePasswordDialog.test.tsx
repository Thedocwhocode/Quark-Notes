import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import { ChangePasswordDialog } from "./ChangePasswordDialog";

const STRONG = "cavalo correto bateria grampo";

async function setup(changePassword: Api["changePassword"]) {
  const onChanged = vi.fn();
  const api = {
    changePassword,
    passwordCheck: (pw: string) => Promise.resolve(pw.length >= 12 ? { score: 4, ok: true, problem: null, hint: null } : { score: 0, ok: false, problem: { code: "password_too_short" }, hint: null }),
  } as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <ChangePasswordDialog open onClose={() => {}} onChanged={onChanged} />
    </ApiContext.Provider>,
  );
  const field = (label: string) => screen.findByShadowLabelText(label, { selector: "input" });
  fireEvent.input(await field("Senha atual"), { target: { value: "a senha de antes" } });
  fireEvent.input(await field("Nova senha"), { target: { value: STRONG } });
  fireEvent.input(await field("Repita a nova senha"), { target: { value: STRONG } });
  return { onChanged, button: (await screen.findByShadowRole("button", { name: "Trocar senha" })) as HTMLButtonElement };
}

describe("change password", () => {
  it("sends the current password along with the new one", async () => {
    const changePassword = vi.fn().mockResolvedValue(undefined);
    const { onChanged, button } = await setup(changePassword);
    await waitFor(() => expect(button.disabled).toBe(false));
    fireEvent.click(button);
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(changePassword).toHaveBeenCalledWith("a senha de antes", STRONG);
  });

  it("shows Rust's answer when the current password is wrong", async () => {
    const changePassword = vi.fn().mockRejectedValue("Senha incorreta.");
    const { onChanged, button } = await setup(changePassword);
    await waitFor(() => expect(button.disabled).toBe(false));
    fireEvent.click(button);
    await screen.findByShadowText("Senha incorreta.");
    expect(onChanged).not.toHaveBeenCalled();
  });

  it("does not accept a password it could not check, and asks again", async () => {
    const changePassword = vi.fn().mockResolvedValue(undefined);
    let calls = 0;
    const api = {
      changePassword,
      passwordCheck: () => (++calls === 1 ? Promise.reject(new Error("ipc")) : Promise.resolve({ score: 4, ok: true, problem: null, hint: null })),
    } as unknown as Api;
    render(
      <ApiContext.Provider value={api}>
        <ChangePasswordDialog open onClose={() => {}} onChanged={() => {}} />
      </ApiContext.Provider>,
    );
    const field = (label: string) => screen.findByShadowLabelText(label, { selector: "input" });
    fireEvent.input(await field("Senha atual"), { target: { value: "a senha de antes" } });
    fireEvent.input(await field("Nova senha"), { target: { value: STRONG } });
    fireEvent.input(await field("Repita a nova senha"), { target: { value: STRONG } });
    const button = (await screen.findByShadowRole("button", { name: "Trocar senha" })) as HTMLButtonElement;
    // A text field shows its help twice: on screen and in a hidden live region.
    await screen.findAllByShadowText(/Não consegui avaliar a senha agora/);
    expect(screen.queryAllByShadowText("Boa senha.")).toHaveLength(0);
    expect(button.disabled).toBe(true);
    await screen.findAllByShadowText("Boa senha.", undefined, { timeout: 4000 });
    expect(button.disabled).toBe(false);
  });
});
