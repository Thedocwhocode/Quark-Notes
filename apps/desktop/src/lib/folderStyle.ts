// A folder's own icon and color. The icon is "set:name" from one of the
// four open icon sets the app carries; the color is a name from the palette
// below or a free "#rrggbb". Rust checks both again before it keeps them
// (`qn_core::folder_style`), so a value from another device that this
// version does not know is simply not shown.

/** The icon sets, in the order the window offers them. */
export const ICON_SETS = ["tabler", "phosphor", "lucide", "health"] as const;
export type IconSet = (typeof ICON_SETS)[number];

/** Each set's own name, as its authors write it. */
export const SET_NAMES: Record<IconSet, string> = {
  tabler: "Tabler", // i18n-ignore: the set's own name
  phosphor: "Phosphor", // i18n-ignore
  lucide: "Lucide", // i18n-ignore
  health: "Healthicons", // i18n-ignore
};

/** One shape of an icon: an SVG element, its attributes and its children. */
export type IconShape = [string, Record<string, string>] | [string, Record<string, string>, IconShape[]];

/** One set, as scripts/folder-icons.mjs builds it. */
export interface IconCatalog {
  set: IconSet;
  viewBox: string;
  /** The attributes every icon of the set draws with (fill, stroke…). */
  root: Record<string, string>;
  /** The set's license: its SPDX id and its whole text, with the copyright. */
  spdx: string;
  license: string;
  /** `[name, the words it is found by, its shapes]`, sorted by name. */
  icons: [string, string, IconShape[]][];
}

const LOADERS: Record<IconSet, () => Promise<{ default: IconCatalog }>> = {
  tabler: () => import("virtual:folder-icons/tabler"),
  phosphor: () => import("virtual:folder-icons/phosphor"),
  lucide: () => import("virtual:folder-icons/lucide"),
  health: () => import("virtual:folder-icons/health"),
};

const loaded = new Map<IconSet, Promise<IconCatalog>>();
const waiting = new Map<IconSet, Set<() => void>>();

/**
 * Calls `then` each time `set` finishes loading, so an icon whose load
 * failed is drawn once a later try (another row, the dialog) gets it.
 * Gives back the function that stops listening.
 */
export function onSetLoaded(set: IconSet, then: () => void): () => void {
  let s = waiting.get(set);
  if (!s) waiting.set(set, (s = new Set()));
  s.add(then);
  return () => s.delete(then);
}

/** One set, loaded the first time it is asked for and kept. */
export function loadSet(set: IconSet): Promise<IconCatalog> {
  let p = loaded.get(set);
  if (!p) {
    p = LOADERS[set]().then((m) => {
      // Told after this call returns, so a listener that asks again gets
      // this same load and not a new one.
      queueMicrotask(() => waiting.get(set)?.forEach((f) => f()));
      return m.default;
    });
    // A load that failed is tried again next time, not kept as failed.
    p.catch(() => loaded.delete(set));
    loaded.set(set, p);
  }
  return p;
}

const NAME = /^[a-z0-9]+(-[a-z0-9]+)*$/;

/** "set:name" split in two, or null when it is not a valid icon. */
export function parseIcon(value: string | null | undefined): { set: IconSet; name: string } | null {
  if (!value || value.length > 80) return null;
  const i = value.indexOf(":");
  if (i < 0) return null;
  const set = value.slice(0, i) as IconSet;
  const name = value.slice(i + 1);
  if (!ICON_SETS.includes(set) || !NAME.test(name)) return null;
  return { set, name };
}

/** The shapes of one icon of a loaded set, found by name. */
export function findIcon(catalog: IconCatalog, name: string): IconShape[] | null {
  let lo = 0;
  let hi = catalog.icons.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const n = catalog.icons[mid][0];
    if (n === name) return catalog.icons[mid][2];
    if (n < name) lo = mid + 1;
    else hi = mid - 1;
  }
  return null;
}

/**
 * The palette, by the names Rust keeps. Each color has a light and a dark
 * shade, both clear against the sidebar and the dialogs in their own theme
 * (see folderStyle.test.ts).
 */
export const PALETTE = {
  red: { light: "#c62828", dark: "#ef9a9a" },
  orange: { light: "#c25100", dark: "#ffb74d" },
  amber: { light: "#8a6a00", dark: "#ffd54f" },
  green: { light: "#2e7d32", dark: "#81c784" },
  teal: { light: "#00796b", dark: "#4db6ac" },
  blue: { light: "#1565c0", dark: "#64b5f6" },
  indigo: { light: "#3949ab", dark: "#9fa8da" },
  purple: { light: "#7b1fa2", dark: "#ce93d8" },
  pink: { light: "#ad1457", dark: "#f48fb1" },
  brown: { light: "#6d4c41", dark: "#bcaaa4" },
  gray: { light: "#616161", dark: "#bdbdbd" },
} as const;
export type PaletteName = keyof typeof PALETTE;
export const PALETTE_NAMES = Object.keys(PALETTE) as PaletteName[];

const HEX = /^#[0-9a-fA-F]{6}$/;

/** A palette color's name, and not a name every object has ("constructor"). */
export function isPaletteName(color: string): color is PaletteName {
  return Object.hasOwn(PALETTE, color);
}

/** The color to draw a folder with in this theme, or null for the default:
 * a palette name in its light or dark shade, or a `#rrggbb` color in lower case. */
export function folderColor(color: string | null | undefined, dark: boolean): string | null {
  if (!color) return null;
  if (isPaletteName(color)) return PALETTE[color][dark ? "dark" : "light"];
  return HEX.test(color) ? color.toLowerCase() : null;
}

/** WCAG contrast between two #rrggbb colors (1 to 21). */
export function contrast(a: string, b: string): number {
  const lum = (hex: string) => {
    const [r, g, bl] = [1, 3, 5].map((i) => {
      const c = parseInt(hex.slice(i, i + 2), 16) / 255;
      return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}

/** The sidebar's background in each theme (styles.css, --qn-sidebar). */
export const SIDEBAR = { light: "#f3f1ed", dark: "#18191c" } as const;

/**
 * The themes the window offers as chips. The icon sets name their icons in
 * English, so each theme is a list of English words an icon's name, tags or
 * category may hold (a word with "-" needs all its parts).
 */
const THEMES = {
  health: ["health", "medical", "medicine", "hospital", "heart", "pill", "stethoscope", "doctor", "nurse", "vaccine", "syringe", "body", "lungs", "tooth", "brain", "blood", "virus", "dna", "ambulance", "first-aid", "clinic"],
  study: ["book", "school", "education", "study", "student", "graduation", "notebook", "pencil", "library", "learn", "teacher", "certificate", "exam", "bookmark"],
  science: ["science", "flask", "atom", "microscope", "test-tube", "chemistry", "physics", "lab", "planet", "telescope", "math", "calculator", "formula", "molecule"],
  work: ["briefcase", "work", "office", "business", "building", "presentation", "chart", "meeting", "calendar", "clipboard", "id", "badge", "tie"],
  money: ["money", "coin", "cash", "bank", "wallet", "credit", "currency", "dollar", "euro", "receipt", "finance", "piggy", "invoice", "tax"],
  home: ["home", "house", "sofa", "bed", "kitchen", "lamp", "door", "garden", "furniture", "key", "family"],
  travel: ["plane", "travel", "airplane", "map", "globe", "luggage", "suitcase", "car", "train", "bus", "ship", "compass", "passport", "mountain", "beach"],
  tech: ["code", "computer", "laptop", "device", "phone", "server", "database", "cloud", "terminal", "cpu", "wifi", "keyboard", "robot", "network"],
  art: ["paint", "palette", "brush", "music", "camera", "photo", "film", "video", "guitar", "piano", "pen", "art", "theater", "microphone"],
  nature: ["leaf", "tree", "plant", "flower", "sun", "moon", "cloud", "animal", "paw", "fish", "bird", "water", "seedling", "weather", "nature"],
  food: ["food", "coffee", "cup", "pizza", "apple", "carrot", "bread", "cake", "wine", "beer", "chef", "restaurant", "cooking", "salad", "egg"],
  sport: ["sport", "ball", "football", "soccer", "basketball", "tennis", "bike", "run", "swim", "trophy", "medal", "fitness", "barbell", "yoga"],
} as const;
export type Theme = keyof typeof THEMES;
export const THEME_NAMES = Object.keys(THEMES) as Theme[];

/** One icon found: its value ("set:name"), its set, name and shapes. */
export interface FoundIcon {
  value: string;
  set: IconSet;
  name: string;
  shapes: IconShape[];
}

/** Lower case with the accents taken off, for matching icon names and tags. */
const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase();

/**
 * The icons of the loaded sets that match the text and the theme: every
 * word typed must start a word of the icon's name, tags or category, and
 * with a theme one of its words must also be one of them. An icon named
 * as typed comes first, then those whose name has the words, then those
 * that only match by a tag. At most
 * `limit`, so the window never draws thousands of buttons at once.
 */
export function searchIcons(catalogs: IconCatalog[], query: string, theme: Theme | null, limit = 120): { icons: FoundIcon[]; more: boolean } {
  const terms = fold(query)
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
  const themeWords = theme ? THEMES[theme].map((w) => w.split("-")) : null;
  // Four tiers: the name is the text itself, the name has every word as
  // typed, the name has words that start with it, only a tag matches.
  const tiers: FoundIcon[][] = [[], [], [], []];
  const whole = terms.join("-");
  let total = 0;
  for (const cat of catalogs) {
    for (const [name, text, shapes] of cat.icons) {
      const words = text.split(" ");
      const has = (t: string) => words.some((w) => w.startsWith(t));
      // A theme's words count whole (or with a plural "s"), so "car" does
      // not bring in "cardiogram".
      const is = (t: string) => words.some((w) => w === t || w === `${t}s` || w === `${t}es`);
      if (!terms.every(has)) continue;
      if (themeWords && !themeWords.some((parts) => parts.every(is))) continue;
      total += 1;
      const found = { value: `${cat.set}:${name}`, set: cat.set, name, shapes };
      const nameWords = name.split("-");
      const tier = !terms.length
        ? 3
        : name === whole
          ? 0
          : terms.every((t) => nameWords.includes(t))
            ? 1
            : terms.every((t) => nameWords.some((w) => w.startsWith(t)))
              ? 2
              : 3;
      tiers[tier].push(found);
    }
  }
  const icons = tiers.flat().slice(0, limit);
  return { icons, more: total > icons.length };
}
