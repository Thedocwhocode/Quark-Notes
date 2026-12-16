import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { App } from "../App";
import { setLocale } from "../i18n";
import type { PasswordCheck } from "../lib/types";
import { fakeApi } from "../test/app";

const words = Array.from({ length: 24 }, (_, i) => `palavra${i + 1}`);
const STRONG = "pão de queijo às três da tarde";

/** Stands in for Rust's rule: long and not "senha" is strong. */
const passwordCheck = (pw: string): Promise<PasswordCheck> =>
  Promise.resolve(
    pw.length < 12
      ? { score: 0, ok: false, problem: { code: "password_too_short" }, hint: null }
      : pw.includes("senha")
        ? { score: 1, ok: false, problem: { code: "password_guessable" }, hint: null }
        : { score: 4, ok: true, problem: null, hint: null },
  );

const inputs = (label: string | RegExp) => screen.findAllByShadowLabelText(label, { selector: "input" });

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
    fireEvent.input(pw, { target: { value: STRONG } });
    fireEvent.input(pw2, { target: { value: STRONG } });
    const create = (await screen.findByShadowRole("button", { name: "Criar cofre" })) as HTMLButtonElement;
    await waitFor(() => expect(create.disabled).toBe(false));
    fireEvent.click(create);
    await screen.findByShadowTestId("recovery-words");
    expect(vaultCreate).toHaveBeenCalledWith(STRONG);
    expect(screen.getByShadowText("palavra24")).toBeTruthy();
    const open = (await screen.findByShadowRole("button", { name: "Abrir o cofre" })) as HTMLButtonElement;
    expect(open.disabled).toBe(true);
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "Anotei as 24 palavras" }));
    await waitFor(() => expect(open.disabled).toBe(false));
    fireEvent.click(open);
    await screen.findByShadowText("Todas as notas", { selector: "span" });
  });

  it("refuses mismatched passwords", async () => {
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("none"), passwordCheck })} />);
    const [pw, pw2] = await inputs(/senha/i);
    fireEvent.input(pw, { target: { value: STRONG } });
    fireEvent.input(pw2, { target: { value: STRONG + "!" } });
    // A text field shows its help twice: on screen and in a hidden live region.
    expect((await screen.findAllByShadowText("As senhas não são iguais.")).length).toBeGreaterThan(0);
    expect((screen.getByShadowRole("button", { name: "Criar cofre" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows the error when the password is wrong", async () => {
    const api = fakeApi({ vaultStatus: () => Promise.resolve("locked"), vaultUnlock: () => Promise.reject("Senha incorreta") });
    render(<App api={api} />);
    const [pw] = await inputs(/senha/i);
    fireEvent.input(pw, { target: { value: "errada123" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    await waitFor(() => expect(screen.getByShadowText("Senha incorreta")).toBeTruthy());
  });

  it("puts the error in the language picked after it appeared", async () => {
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("locked"),
      vaultUnlock: () => Promise.reject({ code: "too_many_attempts_minutes", params: { count: 2 } }),
    });
    render(<App api={api} />);
    const [pw] = await inputs(/senha/i);
    fireEvent.input(pw, { target: { value: "errada123" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    // A count from Rust is a number: the plural form is picked, not the key.
    expect(await screen.findByShadowText(/Espere 2 minutos/)).toBeTruthy();
    act(() => setLocale("en"));
    expect(await screen.findByShadowText(/Wait 2 minutes/)).toBeTruthy();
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
    fireEvent.click(await screen.findByShadowText("Esqueci a senha"));
    fireEvent.input(await screen.findByShadowLabelText("24 palavras", { selector: "textarea" }), { target: { value: words.join(" ").toUpperCase() } });
    fireEvent.input(await screen.findByShadowLabelText("Nova senha", { selector: "input" }), { target: { value: STRONG } });
    const recover = (await screen.findByShadowRole("button", { name: "Recuperar" })) as HTMLButtonElement;
    await waitFor(() => expect(recover.disabled).toBe(false));
    fireEvent.click(recover);
    await waitFor(() => expect(vaultRecover).toHaveBeenCalledWith(words.join(" "), STRONG));
  });

  it("keeps a weak password out and says why, using Rust's verdict", async () => {
    const vaultCreate = vi.fn();
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("none"), passwordCheck, vaultCreate })} />);
    const [pw, pw2] = await inputs(/senha/i);
    fireEvent.input(pw, { target: { value: "minha senha forte" } });
    fireEvent.input(pw2, { target: { value: "minha senha forte" } });
    await screen.findAllByShadowText("Essa senha é fácil de adivinhar. Junte quatro ou mais palavras que não formem uma frase conhecida.");
    expect((screen.getByShadowRole("button", { name: "Criar cofre" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.input(pw, { target: { value: "curta" } });
    await screen.findAllByShadowText("A senha precisa de pelo menos 12 caracteres. Uma frase longa é mais fácil de lembrar.");
    expect(vaultCreate).not.toHaveBeenCalled();
  });

  it("can show the password while typing", async () => {
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("locked") })} />);
    const [pw] = await inputs(/senha/i);
    expect(pw.getAttribute("type")).toBe("password");
    expect(pw.getAttribute("autocomplete")).toBe("current-password");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar a senha" }));
    await waitFor(() => expect(pw.getAttribute("type")).toBe("text"));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Esconder a senha" }));
    await waitFor(() => expect(pw.getAttribute("type")).toBe("password"));
  });

  it("keeps the three columns inside the window, however tall the note", async () => {
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("unlocked"),
      functions: () => Promise.resolve([]),
      folders: () => Promise.resolve([]),
      notes: () => Promise.resolve([]),
    });
    render(<App api={api} />);
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    // Without a row size the grid's one row grew to the tallest column (a
    // long note), and the sidebar's bottom, with Lixeira, left the window.
    const grid = Array.from(document.querySelectorAll<HTMLElement>("div")).find((d) => d.style.display === "grid");
    expect(grid?.style.gridTemplateRows.replace(/\s/g, "")).toMatch(/^minmax\(0(px)?,1fr\)$/);
  });
  it("says the vault closed by itself when Rust closed it for being unused", async () => {
    let closeVault: (() => void) | null = null;
    const api = fakeApi({
      vaultStatus: () => Promise.resolve("unlocked"),
      functions: () => Promise.resolve([]),
      folders: () => Promise.resolve([]),
      notes: () => Promise.resolve([]),
      vaultTouch: () => Promise.resolve(),
      onVaultClosed: (cb: () => void) => {
        closeVault = cb;
        return Promise.resolve(() => undefined);
      },
      vaultUnlock: () => Promise.resolve(),
    });
    render(<App api={api} />);
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    // The window listens once its effects ran.
    await waitFor(() => expect(closeVault).not.toBeNull());
    act(() => closeVault?.());
    expect(await screen.findByShadowText(/fechou sozinho/)).toBeTruthy();
    const [pw] = await inputs(/senha/i);
    fireEvent.input(pw, { target: { value: STRONG } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    expect(screen.queryByShadowText(/fechou sozinho/)).toBeNull();
  });
});
