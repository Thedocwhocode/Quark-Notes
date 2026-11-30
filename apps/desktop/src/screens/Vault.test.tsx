import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { App } from "../App";
import type { Api } from "../lib/api";
import type { PasswordCheck } from "../lib/types";

function fakeApi(overrides: Partial<Api>): Api {
  const notImpl = () => Promise.reject(new Error("not used"));
  return new Proxy(overrides as Api, { get: (t, k: string) => (k in t ? (t as never)[k] : notImpl) });
}

const words = Array.from({ length: 24 }, (_, i) => `palavra${i + 1}`);
const STRONG = "pão de queijo às três da tarde";

/** Stands in for Rust's rule: long and not "senha" is strong. */
const passwordCheck = (pw: string): Promise<PasswordCheck> =>
  Promise.resolve(
    pw.length < 12
      ? { score: 0, ok: false, message: "A senha precisa de pelo menos 12 caracteres." }
      : pw.includes("senha")
        ? { score: 1, ok: false, message: "Essa senha é fácil de adivinhar." }
        : { score: 4, ok: true, message: null },
  );

const inputs = (label: string | RegExp) => screen.findAllByLabelText(label, { selector: "input" });

describe("vault screens", () => {
  it("creates a vault and only continues after the words are confirmed", async () => {
    const vaultCreate = vi.fn().mockResolvedValue(words);
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("none"),
      vaultCreate,
      passwordCheck,
      functions: () => Promise.resolve([]),
      folders: () => Promise.resolve([]),
      notes: () => Promise.resolve([]),
    });
    render(<App api={api} />);
    const [pw, pw2] = await inputs(/senha/i);
    fireEvent.change(pw, { target: { value: STRONG } });
    fireEvent.change(pw2, { target: { value: STRONG } });
    const create = screen.getByRole("button", { name: "Criar cofre" }) as HTMLButtonElement;
    await waitFor(() => expect(create.disabled).toBe(false));
    fireEvent.click(create);
    await screen.findByTestId("recovery-words");
    expect(vaultCreate).toHaveBeenCalledWith(STRONG);
    expect(screen.getByText("palavra24")).toBeTruthy();
    const open = screen.getByRole("button", { name: "Abrir o cofre" }) as HTMLButtonElement;
    expect(open.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText("Anotei as 24 palavras"));
    fireEvent.click(open);
    await screen.findByText("Todas as notas", { selector: "span" });
  });

  it("refuses mismatched passwords", async () => {
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("none"), passwordCheck })} />);
    const [pw, pw2] = await inputs(/senha/i);
    fireEvent.change(pw, { target: { value: STRONG } });
    fireEvent.change(pw2, { target: { value: STRONG + "!" } });
    expect(screen.getByText("As senhas não são iguais.")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Criar cofre" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows the error when the password is wrong", async () => {
    const api = fakeApi({ vaultStatus: () => Promise.resolve("locked"), vaultUnlock: () => Promise.reject("Senha incorreta") });
    render(<App api={api} />);
    const [pw] = await inputs(/senha/i);
    fireEvent.change(pw, { target: { value: "errada123" } });
    fireEvent.click(screen.getByRole("button", { name: "Abrir" }));
    await waitFor(() => expect(screen.getByText("Senha incorreta")).toBeTruthy());
  });

  it("recovers with 24 words", async () => {
    const vaultRecover = vi.fn().mockResolvedValue(undefined);
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("locked"),
      vaultRecover,
      passwordCheck,
      functions: () => Promise.resolve([]),
      folders: () => Promise.resolve([]),
      notes: () => Promise.resolve([]),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByText("Esqueci a senha"));
    fireEvent.change(screen.getByLabelText("24 palavras"), { target: { value: words.join(" ").toUpperCase() } });
    fireEvent.change(screen.getByLabelText("Nova senha", { selector: "input" }), { target: { value: STRONG } });
    const recover = screen.getByRole("button", { name: "Recuperar" }) as HTMLButtonElement;
    await waitFor(() => expect(recover.disabled).toBe(false));
    fireEvent.click(recover);
    await waitFor(() => expect(vaultRecover).toHaveBeenCalledWith(words.join(" "), STRONG));
  });

  it("keeps a weak password out and says why, using Rust's verdict", async () => {
    const vaultCreate = vi.fn();
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("none"), passwordCheck, vaultCreate })} />);
    const [pw, pw2] = await inputs(/senha/i);
    fireEvent.change(pw, { target: { value: "minha senha forte" } });
    fireEvent.change(pw2, { target: { value: "minha senha forte" } });
    await screen.findByText("Essa senha é fácil de adivinhar.");
    expect((screen.getByRole("button", { name: "Criar cofre" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(pw, { target: { value: "curta" } });
    await screen.findByText("A senha precisa de pelo menos 12 caracteres.");
    expect(vaultCreate).not.toHaveBeenCalled();
  });

  it("can show the password while typing", async () => {
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("locked") })} />);
    const [pw] = await inputs(/senha/i);
    expect(pw.getAttribute("type")).toBe("password");
    expect(pw.getAttribute("autocomplete")).toBe("current-password");
    fireEvent.click(screen.getByRole("button", { name: "Mostrar a senha" }));
    expect(pw.getAttribute("type")).toBe("text");
    fireEvent.click(screen.getByRole("button", { name: "Esconder a senha" }));
    expect(pw.getAttribute("type")).toBe("password");
  });
});
