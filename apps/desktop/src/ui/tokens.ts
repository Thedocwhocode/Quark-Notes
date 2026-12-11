// The Material 3 color roles, typography and shapes the app draws with,
// generated from the brand colors and set as CSS variables on the page.
// Every Material Web component reads these (`--md-sys-*`), and so does our
// own CSS, so light and dark switch in one place.
import {
  argbFromHex,
  DynamicScheme,
  Hct,
  hexFromArgb,
  MaterialDynamicColors,
  TonalPalette,
  Variant,
} from "@material/material-color-utilities";

/** The app's brand: a warm terracotta, with an indigo second voice. */
const BRAND = { primary: "#c8462b", secondary: "#3f5bb8" } as const;

const ROLES = [
  "primary", "onPrimary", "primaryContainer", "onPrimaryContainer",
  "secondary", "onSecondary", "secondaryContainer", "onSecondaryContainer",
  "tertiary", "onTertiary", "tertiaryContainer", "onTertiaryContainer",
  "error", "onError", "errorContainer", "onErrorContainer",
  "background", "onBackground",
  "surface", "onSurface", "surfaceVariant", "onSurfaceVariant",
  "surfaceDim", "surfaceBright",
  "surfaceContainerLowest", "surfaceContainerLow", "surfaceContainer",
  "surfaceContainerHigh", "surfaceContainerHighest",
  "inverseSurface", "inverseOnSurface", "inversePrimary",
  "outline", "outlineVariant", "shadow", "scrim", "surfaceTint",
] as const;

/** A camelCase name in kebab-case, for the CSS variable names. */
const kebab = (s: string) => s.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());

/** The scheme for one mode: brand hues kept (fidelity), neutrals warm. */
function scheme(dark: boolean): DynamicScheme {
  const primary = Hct.fromInt(argbFromHex(BRAND.primary));
  const secondary = Hct.fromInt(argbFromHex(BRAND.secondary));
  return new DynamicScheme({
    sourceColorHct: primary,
    variant: Variant.FIDELITY,
    contrastLevel: 0,
    isDark: dark,
    primaryPalette: TonalPalette.fromHueAndChroma(primary.hue, Math.max(primary.chroma, 48)),
    secondaryPalette: TonalPalette.fromHueAndChroma(secondary.hue, Math.max(secondary.chroma, 36)),
    tertiaryPalette: TonalPalette.fromHueAndChroma((primary.hue + 60) % 360, 24),
    neutralPalette: TonalPalette.fromHueAndChroma(primary.hue, 4),
    neutralVariantPalette: TonalPalette.fromHueAndChroma(primary.hue, 8),
  });
}

/** Every color role as `--md-sys-color-<role>: #rrggbb`. */
export function colorTokens(dark: boolean): Record<string, string> {
  const s = scheme(dark);
  const colors = new MaterialDynamicColors();
  const out: Record<string, string> = {};
  for (const role of ROLES) {
    out[`--md-sys-color-${kebab(role)}`] = hexFromArgb(colors[role]().getArgb(s));
  }
  return out;
}

const SANS = '"Inter Variable", "Inter", system-ui, -apple-system, "Segoe UI", sans-serif';

/** Type and shape: Inter everywhere, corners a little softer than M3's. */
const STATIC_TOKENS: Record<string, string> = {
  "--md-ref-typeface-brand": SANS,
  "--md-ref-typeface-plain": SANS,
  "--md-sys-shape-corner-extra-small": "4px",
  "--md-sys-shape-corner-small": "8px",
  "--md-sys-shape-corner-medium": "12px",
  "--md-sys-shape-corner-large": "16px",
  "--md-sys-shape-corner-extra-large": "28px",
  "--md-icon-size": "20px",
};

/**
 * Frosted glass for the floating surfaces (menus, dialogs, panels, notices),
 * per mode. The surface color is laid over the page at `alpha`, and the page
 * seen through it is first blurred, then squeezed by `contrast` and
 * `brightness` into a narrow band: almost white behind light glass, dark
 * gray behind dark glass. Whatever sits behind (a photo, black text, a white
 * page), text on the glass keeps at least 4.5:1, checked
 * against the darkest and lightest backdrop that band allows (glass.test.ts).
 */
const GLASS = {
  light: { alpha: 0.7, contrast: 0.3, brightness: 2.5 },
  dark: { alpha: 0.7, contrast: 0.4, brightness: 0.4 },
} as const;

/** How much the backdrop is blurred, and how much its colors are lifted before the squeeze. */
const GLASS_BLUR = "24px";
const GLASS_SATURATE = "180%";

/** `#rrggbb` as a CSS color with that opacity. */
function translucent(hex: string, alpha: number): string {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return `rgb(${r} ${g} ${b} / ${alpha})`;
}

/**
 * The raw glass values for one mode. ui.css decides when they are used: only
 * where the WebView can blur the backdrop, and never when the system asks for
 * less transparency, more contrast or forced colors (then the solid surface
 * colors stay).
 */
export function glassTokens(dark: boolean, colors: Record<string, string> = colorTokens(dark)): Record<string, string> {
  const g = dark ? GLASS.dark : GLASS.light;
  return {
    "--qn-glass-container": translucent(colors["--md-sys-color-surface-container"], g.alpha),
    "--qn-glass-container-high": translucent(colors["--md-sys-color-surface-container-high"], g.alpha),
    // Saturate comes first: the contrast and brightness after it bound the
    // backdrop whatever the saturation did.
    "--qn-glass-filter": `blur(${GLASS_BLUR}) saturate(${GLASS_SATURATE}) contrast(${g.contrast}) brightness(${g.brightness})`,
    // A faint light edge, as on a pane of glass catching the light.
    "--qn-glass-edge": `inset 0 0 0 1px rgb(255 255 255 / ${dark ? 0.08 : 0.5})`,
  };
}

/** Applies the tokens for one mode to `root` (the page by default). */
export function applyTokens(dark: boolean, root: HTMLElement = document.documentElement) {
  const colors = colorTokens(dark);
  for (const [k, v] of Object.entries({ ...STATIC_TOKENS, ...colors, ...glassTokens(dark, colors) })) {
    root.style.setProperty(k, v);
  }
  root.style.colorScheme = dark ? "dark" : "light";
}
