import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import {
  LOCALES,
  detectLocale,
  keepLocaleWith,
  restoreLocale,
  restoreSavedLocale,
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

  it("sends every switch at once, each with a higher number than the last", () => {
    const sent: Array<[string, number]> = [];
    keepLocaleWith((l, seq) => {
      sent.push([l, seq]);
      // Rust may take as long as it likes: nothing here waits for it.
      return new Promise<never>(() => {});
    });
    try {
      setLocale("es");
      setLocale("zh-CN");
      setLocale("en");
      expect(sent.map(([l]) => l)).toEqual(["es", "zh-CN", "en"]);
      const seqs = sent.map(([, seq]) => seq);
      // Rust keeps a write only if its number beats the last one written, so
      // a hung or slow older write can never land over a newer choice.
      expect(seqs[0]).toBeLessThan(seqs[1]);
      expect(seqs[1]).toBeLessThan(seqs[2]);
      expect(getLocale()).toBe("en");
    } finally {
      keepLocaleWith(async () => undefined);
    }
  });

  it("numbers choices by their order, not by the clock, so setting it back changes nothing", () => {
    vi.useFakeTimers();
    const seqs: number[] = [];
    keepLocaleWith(async (_l, seq) => {
      seqs.push(seq);
    });
    try {
      vi.setSystemTime(new Date("2030-01-01T00:00:00Z"));
      setLocale("es");
      // The clock is corrected backwards by a year between two choices.
      vi.setSystemTime(new Date("2029-01-01T00:00:00Z"));
      setLocale("en");
      expect(seqs[1]).toBe(seqs[0] + 1);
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

  // A count of 0 takes the `_zero` form of the active language only: a
  // language without one falls to its own plural, never to Portuguese text.
  it("shows zero in the language on screen", () => {
    const zero: Record<string, string> = {
      "pt-BR": "Nenhuma seção",
      en: "No sections",
      es: "Ninguna sección",
      "zh-CN": "没有部分",
    };
    for (const [locale, text] of Object.entries(zero)) {
      setLocale(locale as Parameters<typeof setLocale>[0]);
      expect(t("manuscript:count_sections", { count: 0 })).toBe(text);
    }
    // English has no `words_zero`: its own plural gives "0 words".
    setLocale("en");
    expect(t("manuscript:words", { count: 0, n: "0" })).toBe("0 words");
  });

  // Portuguese's plural rule puts 0 with 1, but nobody writes "0 linha".
  it("counts zero in the plural in every language", () => {
    for (const [locale, text] of [["pt-BR", "0 já estavam"], ["en", "0 were"], ["es", "0 ya estaban"]] as const) {
      setLocale(locale);
      expect(t("references:duplicates", { count: 0 })).toContain(text);
      expect(t("references:duplicates", { count: 1 })).not.toContain(text.slice(2));
    }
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

  it("puts a second wrapped message where the phrase says {{also}}", () => {
    const m = { code: "meeting_sound_and_lines_not_all_kept", cause: { code: "wrong_password" }, also: { code: "meeting_transcript_cut" } };
    const text = messageText(m, "en");
    expect(text).toContain("(Wrong password.)");
    expect(text).toContain(`(${messageText({ code: "meeting_transcript_cut" }, "en")})`);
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
