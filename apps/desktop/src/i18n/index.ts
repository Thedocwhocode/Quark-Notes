// The app's languages, without a library. Phrases live in JSON files in the
// i18next v4 format (`locales/<idioma>/<espaço>.json`), so a translation
// platform such as Weblate reads them as they are:
//   - keys are "espaço:chave", e.g. t("ask:title");
//   - `{{nome}}` is replaced by the value of `nome`;
//   - a phrase with a `count` picks `chave_one`, `chave_other` (and the other
//     forms each language has) by `Intl.PluralRules`, with `chave_zero` for 0.
// Changing the language re-renders every component that called `useT()`,
// without restarting. `npm run lint` checks that every key exists in all four
// languages and that no phrase was left in the code.
import { Fragment, createElement, useMemo, useSyncExternalStore, type ReactNode } from "react";

export const LOCALES = ["pt-BR", "en", "es", "zh-CN"] as const;
export type Locale = (typeof LOCALES)[number];

/** Each language in its own name, as the picker shows it. */
export const LOCALE_NAMES: Record<Locale, string> = {
  "pt-BR": "Português (Brasil)",
  en: "English",
  es: "Español",
  "zh-CN": "简体中文",
};

export type Vars = Record<string, string | number>;
type Dict = Record<string, string>;

const files = import.meta.glob<Dict>("./locales/*/*.json", { eager: true, import: "default" });

/** catalogs[locale][namespace][key] */
const catalogs: Record<string, Record<string, Dict>> = {};
for (const [path, dict] of Object.entries(files)) {
  const m = /\.\/locales\/([^/]+)\/([^/]+)\.json$/.exec(path);
  if (!m) continue;
  (catalogs[m[1]] ??= {})[m[2]] = dict;
}

/** The language the system prefers, among the four; English otherwise. */
export function detectLocale(preferred: readonly string[] = typeof navigator !== "undefined" ? navigator.languages ?? [navigator.language] : []): Locale {
  for (const tag of preferred) {
    const lower = tag.toLowerCase();
    if (lower.startsWith("pt")) return "pt-BR";
    if (lower.startsWith("es")) return "es";
    if (lower.startsWith("zh")) return "zh-CN";
    if (lower.startsWith("en")) return "en";
  }
  return "en";
}

function isLocale(v: unknown): v is Locale {
  return typeof v === "string" && (LOCALES as readonly string[]).includes(v);
}

let current: Locale = detectLocale();
const listeners = new Set<() => void>();

/** Where a choice is kept. The web view stores nothing itself (browser
 * storage sits in plain text on disk, and `scripts/seguranca` refuses it),
 * so the app hands the choice to Rust, which writes it in the vault folder.
 * Without a keeper (tests), the choice lasts until the app closes. */
let keeper: ((locale: Locale) => Promise<unknown>) | null = null;

export function keepLocaleWith(save: (locale: Locale) => Promise<unknown>): void {
  keeper = save;
}

function applyDocumentLang(locale: Locale) {
  if (typeof document !== "undefined") document.documentElement.lang = locale;
}
applyDocumentLang(current);

export function getLocale(): Locale {
  return current;
}

function apply(locale: Locale) {
  if (locale === current) return;
  current = locale;
  applyDocumentLang(locale);
  for (const l of listeners) l();
}

/** One save at a time, so two quick switches reach the disk in the order
 * they were made: a later choice waits for the save under way and then
 * goes alone, the choices in between skipped. A failed save keeps the
 * language for this session only; the next launch follows the system
 * again, which is still a working app. */
let saving = false;
let waiting: Locale | null = null;
/** How long one save may hold the line: a write that never ends (a hung
 * disk) must not keep every later choice off the disk for the session. */
export const SAVE_TIMEOUT_MS = 3000;
/** The choice that must end up on disk: the most recent one. */
let newest: Locale | null = null;
function save(locale: Locale) {
  if (!keeper) return;
  newest = locale;
  if (saving) {
    waiting = locale;
    return;
  }
  saving = true;
  let released = false;
  const release = () => {
    if (released) return;
    released = true;
    clearTimeout(timer);
    saving = false;
    const next = waiting;
    waiting = null;
    if (next) save(next);
  };
  const timer = setTimeout(release, SAVE_TIMEOUT_MS);
  try {
    keeper(locale)
      .catch(() => undefined)
      .finally(() => {
        // A write the timeout gave up on may land after a newer one: then
        // the newest choice is written once more, so it is the last on disk.
        if (released) {
          if (newest && newest !== locale) save(newest);
          return;
        }
        release();
      });
  } catch {
    // A keeper that throws before giving a promise frees the line too.
    release();
  }
}

/** How many times the person picked a language in this session. */
let choices = 0;

/** Switches the whole interface at once and remembers the choice. */
export function setLocale(locale: Locale): void {
  if (!isLocale(locale)) return;
  choices++;
  apply(locale);
  save(locale);
}

/** Puts back a choice saved in an earlier session, without saving it again.
 * Anything that is not one of the four (nothing saved yet) changes nothing. */
export function restoreLocale(saved: unknown): void {
  if (isLocale(saved)) apply(saved);
}

/** Reads the saved choice at launch, waiting at most `waitMs` for it, so a
 * read that never ends cannot keep the window from opening. One that
 * arrives later still switches the language, unless the person already
 * picked one meanwhile. */
export function restoreSavedLocale(load: Promise<unknown>, waitMs = 300): Promise<void> {
  const before = choices;
  const restored = load.then(
    (saved) => {
      if (choices === before) restoreLocale(saved);
    },
    () => undefined,
  );
  return Promise.race([restored, new Promise<void>((done) => setTimeout(done, waitMs))]);
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function lookup(locale: string, ns: string, key: string): string | undefined {
  return catalogs[locale]?.[ns]?.[key];
}

/** The phrase for `key` in `locale`, or in English, or in Portuguese. */
function find(locale: Locale, ns: string, key: string): string | undefined {
  return lookup(locale, ns, key) ?? lookup("en", ns, key) ?? lookup("pt-BR", ns, key);
}

function split(full: string): [string, string] {
  const i = full.indexOf(":");
  return i < 0 ? ["common", full] : [full.slice(0, i), full.slice(i + 1)];
}

function pick(locale: Locale, full: string, vars?: Vars): string | undefined {
  const [ns, key] = split(full);
  const count = vars?.count;
  if (typeof count === "number") {
    if (count === 0) {
      const zero = find(locale, ns, `${key}_zero`);
      if (zero !== undefined) return zero;
    }
    const form = new Intl.PluralRules(locale).select(count);
    return find(locale, ns, `${key}_${form}`) ?? find(locale, ns, `${key}_other`) ?? find(locale, ns, key);
  }
  return find(locale, ns, key);
}

/** Whether `key` has a phrase (in any form) in some language. */
export function hasKey(full: string): boolean {
  const [ns, key] = split(full);
  const dict = catalogs["pt-BR"]?.[ns] ?? {};
  return key in dict || `${key}_other` in dict;
}

function show(locale: Locale, value: string | number): string {
  return typeof value === "number" ? new Intl.NumberFormat(locale).format(value) : value;
}

function translate(locale: Locale, full: string, vars?: Vars): string {
  const phrase = pick(locale, full, vars);
  if (phrase === undefined) return full;
  if (!vars) return phrase;
  return phrase.replace(/\{\{\s*(\w+)\s*\}\}/g, (all, name: string) =>
    name in vars ? show(locale, vars[name]) : all,
  );
}

/** Like `translate`, but a value may be an element (a link, a bold word). */
function translateRich(locale: Locale, full: string, vars: Record<string, ReactNode>): ReactNode {
  const phrase = pick(locale, full, Object.fromEntries(Object.entries(vars).filter(([, v]) => typeof v === "number")) as Vars) ?? full;
  const parts: ReactNode[] = [];
  let last = 0;
  for (const m of phrase.matchAll(/\{\{\s*(\w+)\s*\}\}/g)) {
    parts.push(phrase.slice(last, m.index));
    const v = vars[m[1]];
    parts.push(typeof v === "number" ? show(locale, v) : v === undefined ? m[0] : v);
    last = m.index + m[0].length;
  }
  parts.push(phrase.slice(last));
  return createElement(Fragment, null, ...parts.map((p, i) => createElement(Fragment, { key: i }, p)));
}

export interface Formats {
  number: (n: number, options?: Intl.NumberFormatOptions) => string;
  date: (value: number | Date, options?: Intl.DateTimeFormatOptions) => string;
  list: (items: string[]) => string;
}

function formats(locale: Locale): Formats {
  return {
    number: (n, options) => new Intl.NumberFormat(locale, options).format(n),
    date: (value, options) => new Intl.DateTimeFormat(locale, options).format(value),
    list: (items) => new Intl.ListFormat(locale, { style: "long", type: "conjunction" }).format(items),
  };
}

/** Translates in the current language, outside React (errors, tests). */
export function t(key: string, vars?: Vars): string {
  return translate(current, key, vars);
}

export function fmt(): Formats {
  return formats(current);
}

export interface I18n {
  locale: Locale;
  t: (key: string, vars?: Vars) => string;
  /** For a phrase with an element inside, e.g. a bold word or a link. */
  tr: (key: string, vars: Record<string, ReactNode>) => ReactNode;
  fmt: Formats;
  setLocale: (locale: Locale) => void;
}

/** The current language and its phrases; re-renders when the language changes. */
export function useT(): I18n {
  const locale = useSyncExternalStore(subscribe, getLocale, getLocale);
  return useMemo(
    () => ({
      locale,
      t: (key, vars) => translate(locale, key, vars),
      tr: (key, vars) => translateRich(locale, key, vars),
      fmt: formats(locale),
      setLocale,
    }),
    [locale],
  );
}

/** A message from Rust: a stable code and its values, never a sentence. */
export interface AppMessage {
  code: string;
  params?: Record<string, string | number>;
  /** A message this one wraps, shown where the phrase has `{{cause}}`. */
  cause?: AppMessage;
}

export function isAppMessage(v: unknown): v is AppMessage {
  return typeof v === "object" && v !== null && typeof (v as AppMessage).code === "string";
}

/** A model id as part of a key: "qwen3-1.7b-q8_0" becomes "qwen3_1_7b_q8_0". */
export function modelSlug(id: string): string {
  return id.toLowerCase().replace(/[^a-z0-9_]/g, "_");
}

/** A message from Rust put into words, or a sentence already in words. */
export function showMessage(m: string | AppMessage, locale: Locale = current): string {
  return typeof m === "string" ? m : messageText(m, locale);
}

/** The sentence for a message from Rust, in the current language. */
export function messageText(m: AppMessage, locale: Locale = current): string {
  const key = `errors:${m.code}`;
  if (hasKey(key)) {
    const vars: Vars = { ...m.params };
    if (m.cause) vars.cause = messageText(m.cause, locale);
    return translate(locale, key, vars);
  }
  const detail = m.params?.detail ?? (m.cause ? messageText(m.cause, locale) : "");
  return translate(locale, "errors:unknown", { code: m.code, detail: String(detail) });
}
