import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

describe("localeStore", () => {
  beforeEach(() => {
    invoke.mockReset();
    vi.resetModules();
  });

  it("asks Rust for the page's number once and sends it with every choice", async () => {
    invoke.mockImplementation(async (cmd: string) => (cmd === "locale_epoch" ? 7 : undefined));
    const { localeStore } = await import("./api");
    await Promise.all([localeStore.save("es", 1), localeStore.save("en", 2)]);
    expect(invoke.mock.calls.filter(([c]) => c === "locale_epoch")).toHaveLength(1);
    expect(invoke).toHaveBeenCalledWith("locale_set", { locale: "es", epoch: 7, seq: 1 });
    expect(invoke).toHaveBeenCalledWith("locale_set", { locale: "en", epoch: 7, seq: 2 });
  });

  it("asks for the number again after a failed ask instead of failing every later save", async () => {
    let fail = true;
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd !== "locale_epoch") return undefined;
      if (fail) throw new Error("sem ponte");
      return 3;
    });
    const { localeStore } = await import("./api");
    await expect(localeStore.save("es", 1)).rejects.toThrow("sem ponte");
    fail = false;
    await localeStore.save("en", 2);
    expect(invoke).toHaveBeenCalledWith("locale_set", { locale: "en", epoch: 3, seq: 2 });
  });
});

describe("vaultLock", () => {
  beforeEach(() => {
    invoke.mockReset();
    vi.resetModules();
  });

  it("counts the lock before the vault answers", async () => {
    let answer: () => void = () => {};
    const { api } = await import("./api");
    const { vaultLocks } = await import("./session");
    const before = vaultLocks.now();
    // What the count was at the moment the call crossed into Rust.
    let atInvoke = -1;
    invoke.mockImplementation(() => {
      atInvoke = vaultLocks.now();
      return new Promise<void>((r) => (answer = r));
    });
    const locking = api.vaultLock();
    expect(invoke).toHaveBeenCalledWith("vault_lock");
    expect(atInvoke).toBe(before + 1);
    answer();
    await locking;
  });
});

describe("PDF upload", () => {
  beforeEach(() => {
    invoke.mockReset();
    vi.resetModules();
  });

  it("sends the file as raw bytes with its names URI-encoded", async () => {
    invoke.mockResolvedValue({ outcome: "kept" });
    const { api } = await import("./api");
    const bytes = new Uint8Array([37, 80, 68, 70]);
    await api.addPdf("pasta ç", "Sono e exercício.pdf", bytes);
    expect(invoke).toHaveBeenCalledWith("pdf_add", bytes, {
      headers: { "x-nome": "Sono%20e%20exerc%C3%ADcio.pdf", "x-pasta": "pasta%20%C3%A7" },
    });
    await api.addPdf(null, "a.pdf", bytes);
    expect(invoke).toHaveBeenLastCalledWith("pdf_add", bytes, { headers: { "x-nome": "a.pdf" } });
    await api.attachPdf("n1", "a.pdf", bytes);
    expect(invoke).toHaveBeenLastCalledWith("pdf_add", bytes, {
      headers: { "x-nome": "a.pdf", "x-nota": "n1" },
    });
    const png = new Uint8Array([137, 80, 78, 71]);
    await api.attachImage("n1", "praia ç.jpg", png);
    expect(invoke).toHaveBeenLastCalledWith("image_attach", png, {
      headers: { "x-nome": "praia%20%C3%A7.jpg", "x-nota": "n1" },
    });
  });
});
