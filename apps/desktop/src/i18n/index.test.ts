import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import {
  LOCALES,
  detectLocale,
  keepLocaleWith,
  restoreLocale,
  restoreSavedLocale,
  SAVE_TIMEOUT_MS,
  getLocale,
  hasKey,
  messageText,
  modelSlug,
  setLocale,
  showMessage,
  t,
  useT,
} from ".";

describe("the four languages", () => {
  it("picks the system's language among the four, English otherwise", () => {
    expect(detectLocale(["pt-PT"])).toBe("pt-BR");
    expect(detectLocale(["es-MX", "en"])).toBe("es");
    expect(detectLocale(["zh-TW"])).toBe("zh-CN");
    expect(detectLocale(["fr-FR", "en-GB"])).toBe("en");
    expect(detectLocale(["de"])).toBe("en");
    expect(detectLocale([])).toBe("en");
  });

  it("hands the choice to its keeper and tells the page its language", async () => {
    const saved: string[] = [];
    keepLocaleWith(async (l) => {
      saved.push(l);
    });
    try {
      setLocale("es");
      expect(getLocale()).toBe("es");
      expect(saved).toEqual(["es"]);
      expect(document.documentElement.lang).toBe("es");
      // Something that is not one of the four changes nothing.
      setLocale("fr" as never);
      expect(getLocale()).toBe("es");
      expect(saved).toEqual(["es"]);
      // The web view keeps nothing of its own (scripts/seguranca).
      expect(localStorage.length).toBe(0);
      // A keeper that fails leaves the language switched for this session.
      keepLocaleWith(() => Promise.reject(new Error("disco cheio")));
      setLocale("en");
      await Promise.resolve();
      expect(getLocale()).toBe("en");
    } finally {
      keepLocaleWith(async () => undefined);
    }
  });

  it("puts back a saved choice without saving it again", () => {
    const saved: string[] = [];
    keepLocaleWith(async (l) => {
      saved.push(l);
    });
    restoreLocale("zh-CN");
    expect(getLocale()).toBe("zh-CN");
    expect(document.documentElement.lang).toBe("zh-CN");
    // First launch (nothing saved) or a value from an unknown version.
    restoreLocale(null);
    restoreLocale("fr");
    expect(getLocale()).toBe("zh-CN");
    expect(saved).toEqual([]);
    keepLocaleWith(async () => undefined);
  });

  it("writes two quick switches to disk in the order they were made", async () => {
    const started: string[] = [];
    const finish: Array<() => void> = [];
    keepLocaleWith(
      (l) =>
        new Promise<void>((done) => {
          started.push(l);
          finish.push(done);
        }),
    );
    try {
      setLocale("es");
      setLocale("zh-CN");
      setLocale("en");
      // The second save waits for the first, and only the newest choice goes.
      expect(started).toEqual(["es"]);
      finish[0]();
      await vi.waitFor(() => expect(started).toEqual(["es", "en"]));
      finish[1]();
      await Promise.resolve();
      expect(started).toEqual(["es", "en"]);
      expect(getLocale()).toBe("en");
    } finally {
      keepLocaleWith(async () => undefined);
    }
  });

  it("does not let a save that never ends keep later choices off the disk", async () => {
    vi.useFakeTimers();
    const started: string[] = [];
    keepLocaleWith((l) => {
      started.push(l);
      return new Promise<never>(() => {});
    });
    try {
      setLocale("es");
      setLocale("en");
      expect(started).toEqual(["es"]);
      await vi.advanceTimersByTimeAsync(SAVE_TIMEOUT_MS);
      expect(started).toEqual(["es", "en"]);
      // Frees the line held by the second save, for the tests after this one.
      await vi.advanceTimersByTimeAsync(SAVE_TIMEOUT_MS);
    } finally {
      vi.useRealTimers();
      keepLocaleWith(async () => undefined);
    }
  });

  it("writes the newest choice again when a write given up on lands late", async () => {
    vi.useFakeTimers();
    const started: string[] = [];
    const finish: Array<() => void> = [];
    keepLocaleWith(
      (l) =>
        new Promise<void>((done) => {
          started.push(l);
          finish.push(done);
        }),
    );
    try {
      setLocale("es");
      await vi.advanceTimersByTimeAsync(SAVE_TIMEOUT_MS);
      setLocale("en");
      expect(started).toEqual(["es", "en"]);
      finish[1]();
      await vi.advanceTimersByTimeAsync(0);
      // The hung write of "es" lands only now, over "en" on disk.
      finish[0]();
      await vi.advanceTimersByTimeAsync(0);
      expect(started).toEqual(["es", "en", "en"]);
      finish[2]();
      await vi.advanceTimersByTimeAsync(0);
      expect(started).toEqual(["es", "en", "en"]);
    } finally {
      vi.useRealTimers();
      keepLocaleWith(async () => undefined);
    }
  });

  it("goes on saving after a keeper that throws instead of failing its promise", () => {
    const started: string[] = [];
    keepLocaleWith((l) => {
      started.push(l);
      throw new Error("sem ponte com o Rust");
    });
    try {
      setLocale("es");
      setLocale("en");
      expect(started).toEqual(["es", "en"]);
      expect(getLocale()).toBe("en");
    } finally {
      keepLocaleWith(async () => undefined);
    }
  });

  it("opens the window even when the saved language never arrives", async () => {
    vi.useFakeTimers();
    try {
      setLocale("pt-BR");
      let opened = false;
      void restoreSavedLocale(new Promise<never>(() => {}), 300).then(() => (opened = true));
      await vi.advanceTimersByTimeAsync(300);
      expect(opened).toBe(true);
      expect(getLocale()).toBe("pt-BR");
    } finally {
      vi.useRealTimers();
    }
  });

  it("applies a late saved language, unless the person already picked one", async () => {
    vi.useFakeTimers();
    try {
      setLocale("pt-BR");
      let arrive: (v: unknown) => void = () => {};
      void restoreSavedLocale(new Promise((r) => (arrive = r)), 300);
      await vi.advanceTimersByTimeAsync(300);
      arrive("es");
      await vi.advanceTimersByTimeAsync(0);
      expect(getLocale()).toBe("es");

      void restoreSavedLocale(new Promise((r) => (arrive = r)), 300);
      await vi.advanceTimersByTimeAsync(300);
      setLocale("en");
      arrive("zh-CN");
      await vi.advanceTimersByTimeAsync(0);
      expect(getLocale()).toBe("en");
    } finally {
      vi.useRealTimers();
      setLocale("pt-BR");
    }
  });

  it("fills in values and writes numbers the way each language does", () => {
    setLocale("en");
    expect(t("errors:model_unknown", { id: "qwen" })).toBe("Unknown model: qwen");
    setLocale("pt-BR");
    expect(t("errors:too_many_attempts_seconds", { count: 1500 })).toContain("1.500");
    setLocale("en");
    expect(t("errors:too_many_attempts_seconds", { count: 1500 })).toContain("1,500");
  });

  it("picks the plural form each language has", () => {
    setLocale("pt-BR");
    expect(t("errors:too_many_attempts_minutes", { count: 1 })).toContain("1 minuto ");
    expect(t("errors:too_many_attempts_minutes", { count: 3 })).toContain("3 minutos");
    setLocale("en");
    expect(t("errors:too_many_attempts_minutes", { count: 1 })).toContain("1 minute ");
    expect(t("errors:too_many_attempts_minutes", { count: 3 })).toContain("3 minutes");
    // Chinese has one form: `_other` serves every count.
    setLocale("zh-CN");
    expect(t("errors:too_many_attempts_minutes", { count: 1 })).toContain("1 分钟");
  });

  it("shows the key itself when no language has the phrase", () => {
    expect(t("notes:nao_existe")).toBe("notes:nao_existe");
    expect(hasKey("notes:new_note")).toBe(true);
    expect(hasKey("notes:nao_existe")).toBe(false);
  });

  it("re-renders a component when the language changes, without a reload", () => {
    setLocale("pt-BR");
    const { result } = renderHook(() => useT());
    expect(result.current.t("notes:new_note")).toBe("Nova nota");
    act(() => setLocale("zh-CN"));
    expect(result.current.locale).toBe("zh-CN");
    expect(result.current.t("notes:new_note")).toBe("新建笔记");
  });

  it("has every language listed in the picker", () => {
    expect(LOCALES).toEqual(["pt-BR", "en", "es", "zh-CN"]);
  });
});

describe("messages from Rust", () => {
  it("turns a code and its values into a sentence in the current language", () => {
    setLocale("pt-BR");
    expect(messageText({ code: "wrong_password" })).toBe("Senha incorreta.");
    expect(messageText({ code: "wrong_password" }, "en")).toBe("Wrong password.");
  });

  it("puts a wrapped message where the phrase says {{cause}}", () => {
    const m = { code: "download_failed", cause: { code: "model_checksum" } };
    expect(messageText(m, "en")).toBe(
      "The download didn't finish: The model file doesn't match the original. Delete the model and download it again.",
    );
  });

  it("still says something for a code this version does not know", () => {
    const text = messageText({ code: "novo_codigo", params: { detail: "disk full" } }, "en");
    expect(text).toContain("novo_codigo");
    expect(text).toContain("disk full");
  });

  it("leaves a sentence that is already in words as it is", () => {
    expect(showMessage("Falhou")).toBe("Falhou");
    expect(showMessage({ code: "vault_locked" }, "es")).toBe("La bóveda está bloqueada.");
  });

  it("turns a model id into a key", () => {
    expect(modelSlug("qwen3-1.7b-q8_0")).toBe("qwen3_1_7b_q8_0");
    expect(hasKey(`ask:model_${modelSlug("qwen3-1.7b-q8_0")}_label`)).toBe(true);
  });
});
