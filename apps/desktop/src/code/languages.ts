// The languages a code note can be colored in, as the picker lists them:
// the ones researchers use most first, then the rest in alphabetical order.
// Each language's grammar is a separate chunk loaded only when a note uses
// it, so opening one Python note never downloads the other hundred-odd.
//
// Analogy: a library's front shelf. The books most people ask for sit by the
// door; the rest are on the shelves in order, fetched only when someone
// asks for one.
import { LanguageDescription, type LanguageSupport } from "@codemirror/language";
import { languages } from "@codemirror/language-data";

/** The languages listed first, in this order (names as `@codemirror/language-data` spells them). */
const FIRST = [
  "Python",
  "R",
  "Julia",
  "SQL",
  "LaTeX",
  "Octave",
  "SAS",
  "Shell",
  "JavaScript",
  "TypeScript",
  "C",
  "C++",
  "Java",
  "Rust",
  "Go",
  "JSON",
  "YAML",
  "HTML",
  "CSS",
  "Markdown",
];

/** The language of a diagram note: the code is Mermaid text, drawn beside
 * the editor. `@codemirror/language-data` has no Mermaid grammar, so the
 * text itself stays plain; the drawing is the point. */
export const MERMAID = "Mermaid";

/** The longest language name the vault keeps (`MAX_CODE_LANG` in Rust). */
const MAX_LANG = 32;

/** Whether the vault keeps `name` as a language: the same rule as Rust's
 * `valid_lang`, so the picker never offers one the vault would refuse. */
export function keepable(name: string): boolean {
  return name.length <= MAX_LANG && /^[A-Za-z0-9 +#.\-_()]*$/.test(name);
}

/** Every language the picker offers: `FIRST`, then the rest alphabetically. */
export const LANGUAGES: readonly string[] = (() => {
  const known = new Set(languages.map((l) => l.name).filter((n) => n && keepable(n)));
  const first = FIRST.filter((n) => known.has(n));
  // Mermaid sits right after the front shelf, since it draws rather than colors.
  if (!known.has(MERMAID)) first.push(MERMAID);
  const rest = [...known].filter((n) => !first.includes(n)).sort((a, b) => a.localeCompare(b, "en"));
  return [...first, ...rest];
})();

/** The grammar that colors `name`, or null for plain text or a language
 * this version does not know (a newer device may have set it). */
export async function grammar(name: string): Promise<LanguageSupport | null> {
  if (!name) return null;
  const found = LanguageDescription.matchLanguageName(languages, name, false);
  return found ? found.load() : null;
}
