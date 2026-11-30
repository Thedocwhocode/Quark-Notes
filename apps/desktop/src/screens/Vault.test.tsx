import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { App } from "../App";
import type { Api } from "../lib/api";
import { passwordStrength } from "./Vault";

function fakeApi(overrides: Partial<Api>): Api {
  const notImpl = () => Promise.reject(new Error("not used"));
  return new Proxy(overrides as Api, { get: (t, k: string) => (k in t ? (t as never)[k] : notImpl) });
}

const words = Array.from({ length: 24 }, (_, i) => `palavra${i + 1}`);

describe("vault screens", () => {
  it("creates a vault and only continues after the words are confirmed", async () => {
    const vaultCreate = vi.fn().mockResolvedValue(words);
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("none"),
      vaultCreate,
      functions: () => Promise.resolve([]),
      folders: () => Promise.resolve([]),
      notes: () => Promise.resolve([]),
    });
    render(<App api={api} />);
    const [pw, pw2] = await screen.findAllByLabelText(/senha/i);
    fireEvent.change(pw, { target: { value: "uma frase longa" } });
    fireEvent.change(pw2, { target: { value: "uma frase longa" } });
    fireEvent.click(screen.getByRole("button", { name: "Criar cofre" }));
    await screen.findByTestId("recovery-words");
    expect(vaultCreate).toHaveBeenCalledWith("uma frase longa");
    expect(screen.getByText("palavra24")).toBeTruthy();
    const open = screen.getByRole("button", { name: "Abrir o cofre" }) as HTMLButtonElement;
    expect(open.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText("Anotei as 24 palavras"));
    fireEvent.click(open);
    await screen.findByText("Todas as notas", { selector: "span" });
  });

  it("refuses mismatched passwords", async () => {
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("none") })} />);
    const [pw, pw2] = await screen.findAllByLabelText(/senha/i);
    fireEvent.change(pw, { target: { value: "abcdefgh" } });
    fireEvent.change(pw2, { target: { value: "abcdefgX" } });
    expect(screen.getByText("As senhas não são iguais.")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Criar cofre" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows the error when the password is wrong", async () => {
    const api = fakeApi({ vaultStatus: () => Promise.resolve("locked"), vaultUnlock: () => Promise.reject("Senha incorreta") });
    render(<App api={api} />);
    fireEvent.change(await screen.findByLabelText(/senha/i), { target: { value: "errada123" } });
    fireEvent.click(screen.getByRole("button", { name: "Abrir" }));
    await waitFor(() => expect(screen.getByText("Senha incorreta")).toBeTruthy());
  });

  it("recovers with 24 words", async () => {
    const vaultRecover = vi.fn().mockResolvedValue(undefined);
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("locked"),
      vaultRecover,
      functions: () => Promise.resolve([]),
      folders: () => Promise.resolve([]),
      notes: () => Promise.resolve([]),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByText("Esqueci a senha"));
    fireEvent.change(screen.getByLabelText("24 palavras"), { target: { value: words.join(" ").toUpperCase() } });
    fireEvent.change(screen.getByLabelText("Nova senha"), { target: { value: "nova senha boa" } });
    fireEvent.click(screen.getByRole("button", { name: "Recuperar" }));
    await waitFor(() => expect(vaultRecover).toHaveBeenCalledWith(words.join(" "), "nova senha boa"));
  });

  it("rates longer, varied passwords higher", () => {
    expect(passwordStrength("aaaaaaaa")).toBeLessThan(passwordStrength("Uma frase, longa e 2x melhor!"));
  });
});
