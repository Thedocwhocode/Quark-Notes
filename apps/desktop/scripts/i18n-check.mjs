#!/usr/bin/env node
// Checks the app's translations; fails the gate when:
//   1. a phrase was left in the interface code instead of a key (JSX text,
//      a text attribute such as label/title, even inside `a ? "x" : "y"`,
//      a `label:` or `title:` handed in an object, or a sentence of two or
//      more words in any other string);
//   2. a key used in the code does not exist in Portuguese;
//   3. a language is missing a key, has one Portuguese does not, or changed
//      a `{{valor}}` of the phrase;
//   4. a key exists but nothing uses it;
//   5. a message code sent by Rust (`Msg::new("...")`) has no phrase.
// It parses the code with the parser that comes with Vite, so it adds no
// dependency. A line that must keep a literal (a brand, a code sample)
// carries the comment `i18n-ignore`.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { parseAst } from "vite";
import { templateKeyPattern } from "./i18n-keys.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SRC = join(ROOT, "src");
const LOCALES_DIR = join(SRC, "i18n", "locales");
const RUST_DIR = join(ROOT, "src-tauri", "src");
const BASE = "pt-BR";
const LOCALES = ["pt-BR", "en", "es", "zh-CN"];
const PLURAL = /_(zero|one|two|few|many|other)$/;

/** Attributes whose string value is read by a person. */
const TEXT_ATTRS = new Set([
  "label", "title", "placeholder", "aria-label", "aria-description", "alt",
  "headline", "supportingText", "supporting", "helperText", "helper", "errorText",
  "text", "confirmLabel", "cancelLabel", "description", "heading", "subtitle", "hint",
  "confirm", "body", "message", "tooltip", "caption", "aria-roledescription", "aria-valuetext",
]);

/** The string literals an `a ? "x" : "y"` or `a && "x"` can give. */
function branches(node) {
  if (node.type === "ConditionalExpression") return [...branches(node.consequent), ...branches(node.alternate)];
  if (node.type === "LogicalExpression") return [...branches(node.left), ...branches(node.right)];
  return node.type === "Literal" && typeof node.value === "string" ? [node] : [];
}

const problems = [];
/** Records a problem at `where`; the check fails at the end if any were recorded. */
const fail = (where, what) => problems.push(`${where}: ${what}`);

/** Every file under `dir`, in all its sub-folders, that `test` accepts. */
function walkFiles(dir, test) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...walkFiles(p, test));
    else if (test(p)) out.push(p);
  }
  return out;
}

// ---- 1. The phrase files -------------------------------------------------

/** catalogs[locale][ns] = { key: phrase } */
const catalogs = {};
for (const locale of readdirSync(LOCALES_DIR)) {
  if (!LOCALES.includes(locale)) {
    fail(`locales/${locale}`, "idioma desconhecido");
    continue;
  }
  catalogs[locale] = {};
  for (const file of readdirSync(join(LOCALES_DIR, locale))) {
    if (!file.endsWith(".json")) continue;
    const path = join(LOCALES_DIR, locale, file);
    let data;
    try {
      data = JSON.parse(readFileSync(path, "utf8"));
    } catch (e) {
      fail(relative(ROOT, path), `JSON inválido (${e.message})`);
      continue;
    }
    for (const [k, v] of Object.entries(data)) {
      if (typeof v !== "string") fail(relative(ROOT, path), `"${k}" precisa ser uma frase (string), sem aninhar`);
      else if (!v.trim()) fail(relative(ROOT, path), `"${k}" está vazia`);
    }
    catalogs[locale][file.slice(0, -5)] = data;
  }
}
for (const locale of LOCALES) if (!catalogs[locale]) fail(`locales/${locale}`, "pasta do idioma não existe");

/** The `{{name}}` values a phrase uses. */
const placeholders = (s) => new Set([...s.matchAll(/\{\{\s*(\w+)\s*\}\}/g)].map((m) => m[1]));
const base = catalogs[BASE] ?? {};

/** Base keys without plural suffix, by namespace. */
const baseKeys = new Map();
for (const [ns, dict] of Object.entries(base)) {
  const set = new Set();
  for (const k of Object.keys(dict)) set.add(k.replace(PLURAL, ""));
  baseKeys.set(ns, set);
}
/** Whether a Portuguese key comes in plural forms (it has an `_other` form). */
const isPlural = (ns, key) => `${key}_other` in (base[ns] ?? {});

for (const locale of LOCALES) {
  if (locale === BASE || !catalogs[locale]) continue;
  const cats = new Intl.PluralRules(locale).resolvedOptions().pluralCategories;
  const dicts = catalogs[locale];
  for (const ns of Object.keys(dicts)) if (!base[ns]) fail(`locales/${locale}/${ns}.json`, "não existe em português");
  for (const [ns, keys] of baseKeys) {
    const dict = dicts[ns];
    const where = `locales/${locale}/${ns}.json`;
    if (!dict) {
      fail(where, "arquivo faltando");
      continue;
    }
    for (const key of keys) {
      if (isPlural(ns, key)) {
        const ref = placeholders(base[ns][`${key}_other`]);
        const need = ["other", ...(cats.includes("one") ? ["one"] : [])];
        for (const form of need) if (!(`${key}_${form}` in dict)) fail(where, `falta "${key}_${form}"`);
        for (const [k, v] of Object.entries(dict)) {
          if (k.replace(PLURAL, "") !== key || !PLURAL.test(k) || typeof v !== "string") continue;
          const form = PLURAL.exec(k)[1];
          if (form !== "zero" && !cats.includes(form)) fail(where, `"${k}": ${locale} não usa a forma "${form}"`);
          for (const p of placeholders(v)) if (!ref.has(p)) fail(where, `"${k}" usa {{${p}}}, que o português não tem`);
          for (const p of ref) if (p !== "count" && !placeholders(v).has(p)) fail(where, `"${k}" perdeu {{${p}}}`);
        }
      } else {
        if (!(key in dict)) {
          fail(where, `falta "${key}"`);
          continue;
        }
        const a = placeholders(base[ns][key]);
        const b = placeholders(dict[key]);
        if ([...a].sort().join() !== [...b].sort().join())
          fail(where, `"${key}" tem {{${[...b].join(", ")}}}, o português tem {{${[...a].join(", ")}}}`);
      }
    }
    for (const k of Object.keys(dict)) {
      const key = k.replace(PLURAL, "");
      if (!keys.has(key)) fail(where, `"${k}" não existe em português`);
    }
  }
}

// ---- 2. The code ---------------------------------------------------------

const used = new Set(); // "ns:key"
const patterns = []; // keys built from templates, as patterns (i18n-keys.mjs)

/** Whether "ns:key" (or a bare key, in "common") has a phrase in Portuguese, in any
 * plural form. */
function keyExists(full) {
  const i = full.indexOf(":");
  const [ns, key] = i < 0 ? ["common", full] : [full.slice(0, i), full.slice(i + 1)];
  return baseKeys.get(ns)?.has(key) ?? false;
}

const SENTENCE = /\p{L}{2,}[\s\u00a0]+\p{L}{2,}/u;
/** Whether a string reads as words for a person (two words or more, starting with a
 * capital, an accent or ending in punctuation) rather than a class name, a color or a path. */
function looksLikePhrase(s) {
  const text = s.trim();
  if (!text || !/\p{L}/u.test(text)) return false;
  if (/^[a-z][\w-]*(\s[a-z][\w-]*)*$/.test(text) && !/[À-ɏ]/.test(text)) return false; // css-ish / identifiers
  if (/^(var\(|url\(|#|\d|[.:/@-])/.test(text)) return false;
  return SENTENCE.test(text) && (/^\p{Lu}/u.test(text) || /[À-ɏ]/.test(text) || /[.?!:…]$/.test(text));
}

/** Whether a call's callee is one of `names`, called bare (`t(...)`) or as a method
 * (`i18n.t(...)`). */
const isCallTo = (callee, names) =>
  (callee.type === "Identifier" && names.includes(callee.name)) ||
  (callee.type === "MemberExpression" && !callee.computed && callee.property.type === "Identifier" && names.includes(callee.property.name));

/** Walks the syntax tree depth first, calling `fn` on each node with its parent; `fn`
 * returning false skips that node's children. */
function visit(node, fn, parent = null) {
  if (!node || typeof node.type !== "string") return;
  if (fn(node, parent) === false) return;
  for (const [k, v] of Object.entries(node)) {
    if (k === "parent") continue;
    if (Array.isArray(v)) for (const c of v) visit(c, fn, node);
    else if (v && typeof v === "object" && typeof v.type === "string") visit(v, fn, node);
  }
}

const codeFiles = walkFiles(SRC, (p) =>
  /\.(ts|tsx)$/.test(p) && !/\.test\.tsx?$/.test(p) && !p.endsWith(".d.ts") && !p.includes(`${join("src", "i18n")}`) && !p.includes(join("src", "test")) && !p.includes(join("canvas", "pkg")),
);

for (const file of codeFiles) {
  const code = readFileSync(file, "utf8");
  const rel = relative(ROOT, file);
  const lines = code.split("\n");
  const lineOf = (pos) => code.slice(0, pos).split("\n").length;
  const ignored = (pos) => {
    const n = lineOf(pos);
    return /i18n-ignore/.test(lines[n - 1] ?? "") || /i18n-ignore/.test(lines[n - 2] ?? "");
  };
  let ast;
  try {
    ast = parseAst(code, { lang: file.endsWith(".tsx") ? "tsx" : "ts" });
  } catch (e) {
    fail(rel, `não consegui ler o arquivo (${e.message})`);
    continue;
  }
  /** Literals already accounted for (keys, imports, object keys...). */
  const skip = new Set();
  visit(ast, (node, parent) => {
    if (node.type === "ImportDeclaration" || node.type === "ExportAllDeclaration" || node.type === "ExportNamedDeclaration" && node.source) {
      if (node.source) skip.add(node.source);
    }
    if (node.type === "TSLiteralType" || node.type === "TSEnumMember" || node.type === "TSImportType") return false;
    if (node.type === "Property" && !node.computed && node.key) {
      skip.add(node.key);
      // { label: "Salvar" }: an object handed to a component as its text.
      const name = node.key.type === "Identifier" ? node.key.name : node.key.value;
      const v = node.value;
      // A lowercase identifier ("text", "md-text-button") is a name, not text.
      if (TEXT_ATTRS.has(name) && v?.type === "Literal" && typeof v.value === "string" && /\p{L}/u.test(v.value) && !/^[a-z0-9_.-]+$/.test(v.value) && !ignored(v.start))
        fail(`${rel}:${lineOf(v.start)}`, `${name}: "${v.value.slice(0, 60)}" sem tradução`);
    }
    if (node.type === "CallExpression" && isCallTo(node.callee, ["t", "tr"]) && node.arguments[0]) {
      const a = node.arguments[0];
      if (a.type === "Literal" && typeof a.value === "string") {
        skip.add(a);
        used.add(a.value.includes(":") ? a.value : `common:${a.value}`);
        if (!keyExists(a.value)) fail(`${rel}:${lineOf(a.start)}`, `chave "${a.value}" não existe em locales/${BASE}`);
      } else if (a.type === "TemplateLiteral") {
        const head = a.quasis[0].value.cooked;
        if (!head.includes(":")) fail(`${rel}:${lineOf(a.start)}`, "chave montada precisa começar com \"espaço:\"");
        else patterns.push(templateKeyPattern(a.quasis.map((q) => q.value.cooked)));
        for (const q of a.quasis) skip.add(q);
      }
    }
    // Expected keys passed to helpers: `{ key: "ns:..." }` style is not used; ids only.
    if (node.type === "JSXText") {
      if (/\p{L}/u.test(node.value) && !ignored(node.start)) fail(`${rel}:${lineOf(node.start)}`, `texto na interface: "${node.value.trim().slice(0, 60)}"`);
    }
    if (node.type === "JSXAttribute" && node.value) {
      const name = node.name.type === "JSXIdentifier" ? node.name.name : "";
      let v = node.value;
      if (v.type === "JSXExpressionContainer") v = v.expression;
      if (TEXT_ATTRS.has(name) && (v.type === "ConditionalExpression" || v.type === "LogicalExpression")) {
        // label={open ? "Fechar" : "Abrir"}: each branch is read by a person.
        for (const leaf of branches(v)) {
          skip.add(leaf);
          if (/\p{L}/u.test(leaf.value) && !ignored(leaf.start))
            fail(`${rel}:${lineOf(leaf.start)}`, `${name}="${leaf.value.slice(0, 60)}" sem tradução`);
        }
      } else if (v.type === "Literal" && typeof v.value === "string") {
        skip.add(v);
        if (TEXT_ATTRS.has(name) && /\p{L}/u.test(v.value) && !ignored(v.start))
          fail(`${rel}:${lineOf(v.start)}`, `${name}="${v.value.slice(0, 60)}" sem tradução`);
      } else if (v.type === "TemplateLiteral" && TEXT_ATTRS.has(name)) {
        for (const q of v.quasis) {
          skip.add(q);
          if (/\p{L}{2,}/u.test(q.value.cooked) && !ignored(q.start)) fail(`${rel}:${lineOf(q.start)}`, `${name} com texto montado: "${q.value.cooked.slice(0, 60)}"`);
        }
      }
    }
  });
  visit(ast, (node) => {
    if (node.type === "TSLiteralType" || node.type === "TSEnumMember" || node.type === "TSImportType") return false;
    if (skip.has(node)) return;
    if (node.type === "Literal" && typeof node.value === "string" && looksLikePhrase(node.value) && !ignored(node.start))
      fail(`${rel}:${lineOf(node.start)}`, `frase no código: "${node.value.slice(0, 60)}"`);
    if (node.type === "TemplateElement" && looksLikePhrase(node.value.cooked ?? "") && !ignored(node.start))
      fail(`${rel}:${lineOf(node.start)}`, `frase no código: "${(node.value.cooked ?? "").slice(0, 60)}"`);
  });
}

// ---- 3. Messages from Rust -----------------------------------------------

for (const file of walkFiles(RUST_DIR, (p) => p.endsWith(".rs"))) {
  const code = readFileSync(file, "utf8");
  const codes = [...code.matchAll(/(?:Msg|Self)::new\(\s*"([a-z0-9_]+)"/g)].map((m) => m[1]);
  // `Msg::new(match x { A => "code_a", B => "code_b" })`: every arm is a code.
  for (const m of code.matchAll(/Msg::new\(\s*match\b/g)) {
    const end = code.indexOf("})", m.index);
    const block = code.slice(m.index, end < 0 ? undefined : end);
    for (const arm of block.matchAll(/=>\s*"([a-z0-9_]+)"/g)) codes.push(arm[1]);
  }
  for (const c of codes) {
    const key = `errors:${c}`;
    used.add(key);
    if (!keyExists(key)) fail(relative(ROOT, file), `código "${c}" sem frase em locales/${BASE}/errors.json`);
  }
}
used.add("errors:unknown");

// ---- 4. Unused keys ------------------------------------------------------

for (const [ns, keys] of baseKeys) {
  for (const key of keys) {
    const full = `${ns}:${key}`;
    if (used.has(full) || patterns.some((p) => p.test(full))) continue;
    fail(`locales/${BASE}/${ns}.json`, `"${key}" não é usada em lugar nenhum`);
  }
}

if (problems.length) {
  console.error(`Traduções: ${problems.length} problema(s)\n`);
  for (const p of problems) console.error(`  ${p}`);
  process.exit(1);
}
const total = [...baseKeys.values()].reduce((n, s) => n + s.size, 0);
console.log(`Traduções em ordem: ${total} frases em ${LOCALES.length} idiomas.`);
