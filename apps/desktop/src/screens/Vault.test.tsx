import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { App } from "../App";
import { setLocale, t } from "../i18n";
import type { AccountDeleteReport, PasswordCheck } from "../lib/types";
import { AccountDeleted } from "./Vault";
import { ApiContext } from "../lib/context";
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

/** An open vault with no functions, folders or notes, plus any other calls a test needs. */
const openVault = (more: Parameters<typeof fakeApi>[0] = {}) =>
  fakeApi({
    vaultStatus: () => Promise.resolve("unlocked"),
    functions: () => Promise.resolve([]),
    folders: () => Promise.resolve([]),
    notes: () => Promise.resolve([]),
    ...more,
  });

/** Says the words shown are on paper and goes on to the check. */
async function toTheCheck() {
  await screen.findByShadowTestId("recovery-words");
  fireEvent.click(await screen.findByShadowRole("checkbox", { name: "Anotei as 24 palavras" }));
  const next = (await screen.findByShadowRole("button", { name: "Continuar" })) as HTMLButtonElement;
  await waitFor(() => expect(next.disabled).toBe(false));
  fireEvent.click(next);
}

/** The words asked back by their number, each field with its right word out of `list`. */
async function askedOf(list: string[]) {
  const fields = (await screen.findAllByShadowLabelText(/^Palavra \d+$/, { selector: "input" })) as HTMLInputElement[];
  return fields.map((field) => ({ field, word: list[Number(/\d+/.exec(field.getAttribute("aria-label")!)![0]) - 1] }));
}

/** Presses `name` once it can be pressed. */
async function press(name: string) {
  const button = (await screen.findByShadowRole("button", { name })) as HTMLButtonElement;
  await waitFor(() => expect(button.disabled).toBe(false));
  fireEvent.click(button);
}

/** The app over a vault made but whose words were never checked, just unlocked. */
async function unlockUnchecked(more: Parameters<typeof fakeApi>[0] = {}) {
  let status: "locked" | "words_unchecked" = "locked";
  const api = openVault({
    vaultStatus: () => Promise.resolve(status),
    vaultUnlock: () => {
      status = "words_unchecked";
      return Promise.resolve();
    },
    vaultTouch: () => Promise.resolve(),
    onVaultClosed: () => Promise.resolve(() => undefined),
    ...more,
  });
  render(<App api={api} />);
  const [pw] = await inputs(/senha/i);
  fireEvent.input(pw, { target: { value: STRONG } });
  await press("Abrir");
  await screen.findByShadowText("Falta conferir as 24 palavras");
}

const notesShown = () => screen.queryByShadowText("Todas as notas", { selector: "span" });

describe("vault screens", () => {
  it("creates a vault and only continues after the words are confirmed", async () => {
    const vaultCreate = vi.fn().mockResolvedValue(words);
    const vaultCheckWords = vi.fn().mockResolvedValue(undefined).mockRejectedValueOnce({ code: "vault_locked" });
    const api = fakeApi({
      vaultCheckWords,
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
    const open = (await screen.findByShadowRole("button", { name: "Continuar" })) as HTMLButtonElement;
    expect(open.disabled).toBe(true);
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "Anotei as 24 palavras" }));
    await waitFor(() => expect(open.disabled).toBe(false));
    fireEvent.click(open);
    // Three of the words are asked back, each by its number.
    const asked = () => askedOf(words);
    const first = await asked();
    expect(new Set(first.map((a) => a.word)).size).toBe(3);
    const enter = () => screen.getByShadowRole("button", { name: "Abrir o cofre" }) as HTMLButtonElement;
    expect(enter().disabled).toBe(true);
    fireEvent.input(first[0].field, { target: { value: "outra" } });
    for (const { field, word } of first.slice(1)) fireEvent.input(field, { target: { value: word } });
    await waitFor(() => expect(enter().disabled).toBe(false));
    fireEvent.click(enter());
    expect((await screen.findAllByShadowText(/Não é esta palavra/)).length).toBeGreaterThan(0);
    expect(screen.queryByShadowText("Todas as notas", { selector: "span" })).toBeNull();
    // The words can be seen again, and then the check goes through.
    fireEvent.click(screen.getByShadowRole("button", { name: "Ver as palavras de novo" }));
    await screen.findByShadowTestId("recovery-words");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Continuar" }));
    for (const { field, word } of await asked()) fireEvent.input(field, { target: { value: ` ${word.toUpperCase()} ` } });
    expect(vaultCheckWords).not.toHaveBeenCalled();
    await press("Abrir o cofre");
    // Not told, the vault would ask again: the screen stays until it is.
    expect(await screen.findByShadowText("O cofre está trancado.")).toBeTruthy();
    expect(notesShown()).toBeNull();
    await press("Abrir o cofre");
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    expect(vaultCheckWords).toHaveBeenLastCalledWith(words.join(" "));
  });

  it("asks for all the words after an unlock when they were never checked", async () => {
    const vaultCheckWords = vi.fn().mockResolvedValue(undefined).mockRejectedValueOnce({ code: "wrong_recovery_phrase" });
    await unlockUnchecked({ vaultCheckWords });
    expect(notesShown()).toBeNull();
    const box = await screen.findByShadowLabelText("24 palavras", { selector: "textarea" });
    fireEvent.input(box, { target: { value: words.slice(1).join(" ") } });
    expect((screen.getByShadowRole("button", { name: "Abrir o cofre" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.input(box, { target: { value: ` ${words.join("  ").toUpperCase()}` } });
    await press("Abrir o cofre");
    expect(await screen.findByShadowText(/Essas palavras não abrem este cofre/)).toBeTruthy();
    expect(notesShown()).toBeNull();
    await press("Abrir o cofre");
    await screen.findByShadowText("Todas as notas", { selector: "span" });
  });

  it("gives new words to who did not write them down, and checks those", async () => {
    const fresh = words.map((w) => `nova${w}`);
    const vaultCheckWords = vi.fn().mockResolvedValue(undefined);
    const vaultReplaceUncheckedWords = vi.fn().mockResolvedValue(fresh).mockRejectedValueOnce({ code: "wrong_password" });
    await unlockUnchecked({ vaultCheckWords, vaultReplaceUncheckedWords });
    await press("Não anotei as palavras");
    const [pw] = await inputs(/senha/i);
    fireEvent.input(pw, { target: { value: STRONG } });
    await press("Gerar palavras novas");
    expect(await screen.findByShadowText("Senha incorreta.")).toBeTruthy();
    await press("Gerar palavras novas");
    expect(vaultReplaceUncheckedWords).toHaveBeenLastCalledWith(STRONG);
    await toTheCheck();
    for (const { field, word } of await askedOf(fresh)) fireEvent.input(field, { target: { value: word } });
    expect(notesShown()).toBeNull();
    await press("Abrir o cofre");
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    expect(vaultCheckWords).toHaveBeenCalledWith(fresh.join(" "));
  });

  it("leaves the words for the unlock screen when the vault closes by itself", async () => {
    let status: "none" | "words_unchecked" = "none";
    const closers: (() => void)[] = [];
    const api = fakeApi({
      vaultStatus: () => Promise.resolve(status),
      vaultCreate: () => {
        status = "words_unchecked";
        return Promise.resolve(words);
      },
      vaultTouch: () => Promise.resolve(),
      onVaultClosed: (cb: () => void) => {
        closers.push(cb);
        return Promise.resolve(() => undefined);
      },
      passwordCheck,
    });
    render(<App api={api} />);
    for (const field of await inputs(/senha/i)) fireEvent.input(field, { target: { value: STRONG } });
    // Nothing is open yet: there is no close to hear of.
    expect(closers).toHaveLength(0);
    await press("Criar cofre");
    await screen.findByShadowTestId("recovery-words");
    await waitFor(() => expect(closers).toHaveLength(1));
    act(() => closers[0]());
    expect(await screen.findByShadowText(/fechou sozinho/)).toBeTruthy();
    expect(screen.queryByShadowTestId("recovery-words")).toBeNull();
  });

  it.each(["after the screen changed", "before the screen changes"])("keeps the unlock screen when the words are taken after the vault closed, %s", async (when) => {
    const closers: (() => void)[] = [];
    let taken = () => {};
    const vaultCheckWords = vi.fn(() => new Promise<void>((done) => (taken = done)));
    await unlockUnchecked({
      vaultCheckWords,
      vaultTouch: () => Promise.resolve(),
      onVaultClosed: (cb: () => void) => {
        closers.push(cb);
        return Promise.resolve(() => undefined);
      },
    });
    fireEvent.input(await screen.findByShadowLabelText("24 palavras", { selector: "textarea" }), { target: { value: words.join(" ") } });
    await press("Abrir o cofre");
    await waitFor(() => expect(vaultCheckWords).toHaveBeenCalled());
    await waitFor(() => expect(closers).toHaveLength(1));
    if (when === "after the screen changed") {
      act(() => closers[0]());
      await screen.findByShadowText(/fechou sozinho/);
      await act(async () => taken());
    } else {
      // React draws at the end of the act: the answer is heard before that.
      await act(async () => {
        closers[0]();
        taken();
      });
    }
    expect(await screen.findByShadowText(/fechou sozinho/)).toBeTruthy();
    expect(notesShown()).toBeNull();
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

  it("stays on the linking screen until the link succeeds or fails", async () => {
    let fail: (e: unknown) => void = () => undefined;
    const vaultLink = vi.fn(() => new Promise<void>((_, no) => (fail = no)));
    render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("none"), vaultLink, passwordCheck })} />);
    fireEvent.click(await screen.findByShadowText(t("vault:have_device")));
    const type = async (label: string, value: string, selector = "input") =>
      fireEvent.input(await screen.findByShadowLabelText(label, { selector }), { target: { value } });
    await type(t("vault:server"), "wss://exemplo.org/v1/sync");
    await type(t("vault:link_words"), words.join(" "), "textarea");
    await type(t("vault:link_password"), STRONG);
    const link = (await screen.findByShadowRole("button", { name: t("vault:link") })) as HTMLButtonElement;
    await waitFor(() => expect(link.disabled).toBe(false));
    fireEvent.click(link);
    await waitFor(() => expect(vaultLink).toHaveBeenCalled());
    const back = screen.getByShadowRole("button", { name: t("vault:back") }) as HTMLButtonElement;
    await waitFor(() => expect(back.disabled).toBe(true));
    act(() => fail({ code: "link_phrase_unknown" }));
    await waitFor(() => expect(back.disabled).toBe(false));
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
    render(<App api={openVault()} />);
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    // Without a row size the grid's one row grew to the tallest column (a
    // long note), and the sidebar's bottom, with Lixeira, left the window.
    const grid = Array.from(document.querySelectorAll<HTMLElement>("div")).find((d) => d.style.display === "grid");
    expect(grid?.style.gridTemplateRows.replace(/\s/g, "")).toMatch(/^minmax\(0(px)?,1fr\)$/);
  });
  it("says the vault closed by itself when Rust closed it for being unused", async () => {
    let closeVault: (() => void) | null = null;
    const api = openVault({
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

/** What "Apagar a conta" reports for a vault deleted now on the server,
 * with its receipt saved in `receipt` (or not saved, with `null`). */
const deletedReport = (receipt: string | null): AccountDeleteReport => ({
  onServer: { state: "deleted", notes: 12, devices: 2, invites: 1 },
  erased: { removed: ["vault.json", "notes.db"], kept: [], left: [], folder_removed: true },
  receipt,
  receiptError: receipt ? null : { code: "export_no_folder" },
  receiptText: '{"format": "quark-notes/comprovante-exclusao/v1"}',
});

/** The app over an open vault with `more` calls, "Segurança" open and its
 * "Apagar a conta" part asking; gives back the button that deletes. */
async function openDeletion(more: Parameters<typeof fakeApi>[0]): Promise<HTMLButtonElement> {
  const api = openVault({
    vaultIdleMinutes: () => Promise.resolve(15),
    accessLog: () => Promise.resolve([]),
    accessLogCheck: () => Promise.resolve({ lines: 0, broken_at: null }),
    ...more,
  });
  render(<App api={api} />);
  fireEvent.click(await screen.findByShadowRole("button", { name: "Segurança" }));
  fireEvent.click(await screen.findByShadowRole("button", { name: "Apagar a conta…" }));
  return (await screen.findByShadowRole("button", { name: "Apagar para sempre" })) as HTMLButtonElement;
}

/** Types the password and the word, then presses `confirm` once it wakes. */
async function confirmDeletion(confirm: HTMLButtonElement) {
  fireEvent.input((await inputs("Senha"))[0], { target: { value: STRONG } });
  fireEvent.input((await inputs(/Digite APAGAR/))[0], { target: { value: "APAGAR" } });
  await waitFor(() => expect(confirm.disabled).toBe(false));
  fireEvent.click(confirm);
}

describe("deleting the account", () => {
  it("goes from Segurança to the receipt and then to the first screen", async () => {
    const accountDelete = vi.fn().mockResolvedValue(deletedReport("/home/ana/Downloads/comprovante-exclusao-quark-notes.json"));
    let status: "unlocked" | "none" = "unlocked";
    const confirm = await openDeletion({
      vaultStatus: () => Promise.resolve(status),
      passwordCheck,
      accountDelete: (pw: string) => {
        status = "none";
        return accountDelete(pw);
      },
    });
    expect(confirm.disabled).toBe(true);
    const [pw] = await inputs("Senha");
    fireEvent.input(pw, { target: { value: STRONG } });
    // The password alone is not enough: the word is typed by hand too.
    await waitFor(() => expect(confirm.disabled).toBe(true));
    const [word] = await inputs(/Digite APAGAR/);
    fireEvent.input(word, { target: { value: " apagar " } });
    await waitFor(() => expect(confirm.disabled).toBe(false));
    fireEvent.click(confirm);
    expect(await screen.findByShadowText(/Notas: 12\. Aparelhos: 2\. Convites: 1\./)).toBeTruthy();
    expect(accountDelete).toHaveBeenCalledWith(STRONG);
    expect(screen.getByShadowText(/Comprovante salvo em \/home\/ana\/Downloads/)).toBeTruthy();
    expect(screen.getByShadowText(/com os anexos, as reuniões e o diário de acesso/)).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Continuar" }));
    expect(await screen.findByShadowText("Crie seu cofre")).toBeTruthy();
  });

  it("keeps the vault open and says why when the deletion fails", async () => {
    const confirm = await openDeletion({ accountDelete: () => Promise.reject({ code: "account_delete_offline" }) });
    await confirmDeletion(confirm);
    expect(await screen.findByShadowText(/precisa estar conectado ao servidor/)).toBeTruthy();
    expect(screen.queryByShadowText("Conta apagada")).toBeNull();
    expect(screen.getByShadowText("Todas as notas", { selector: "span" })).toBeTruthy();
  });

  it("says the vault is still there when its own files could not go, and goes to unlocking", async () => {
    let status: "unlocked" | "locked" = "unlocked";
    const report = deletedReport("/tmp/c.json");
    report.erased = { removed: ["notes.db"], kept: ["vault.json (Permission denied)"], left: ["minhas-coisas.txt"], folder_removed: false };
    const confirm = await openDeletion({
      vaultStatus: () => Promise.resolve(status),
      accountDelete: () => {
        status = "locked";
        return Promise.resolve(report);
      },
    });
    await confirmDeletion(confirm);
    expect(await screen.findByShadowText(/não foi apagado por inteiro.*vault\.json \(Permission denied\)/)).toBeTruthy();
    expect(screen.getByShadowText(/não conhece: minhas-coisas\.txt/)).toBeTruthy();
    // Nothing on the screen says the vault was deleted while it was not.
    expect(screen.queryByShadowText(/cofre foi apagado/)).toBeNull();
    expect(screen.queryByShadowText(/com os anexos, as reuniões e o diário de acesso/)).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Continuar" }));
    expect(await screen.findByShadowText("Bem-vindo de volta")).toBeTruthy();
  });

  it("shows the receipt to copy when it could not be saved", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    render(
      <ApiContext.Provider value={fakeApi({})}>
        <AccountDeleted report={deletedReport(null)} onDone={() => undefined} />
      </ApiContext.Provider>,
    );
    expect(await screen.findByShadowText(/O comprovante não foi salvo\. Não achei a pasta Downloads/)).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Copiar o comprovante" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('{"format": "quark-notes/comprovante-exclusao/v1"}'));
    expect(await screen.findByShadowRole("button", { name: "Copiado" })).toBeTruthy();
  });
});
