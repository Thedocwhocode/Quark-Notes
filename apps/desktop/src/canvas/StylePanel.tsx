// Style and arrange controls for the canvas: what the next shape looks like,
// or what the selected shapes look like when something is selected.
import type { ReactNode } from "react";
import { Divider, IconButton, Segmented, Slider, Tooltip, type IconName } from "../ui";
import { useT } from "../i18n";
import type { Arrowhead, CanvasState, CanvasStyle, FillStyle, Kind, StrokeStyle, TextAlign, Tool } from "./wasm";

// Open Color shades (MIT), readable on white and after the dark-mode inversion.
const STROKES = ["#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00", "#6741d9"];
const FILLS = ["transparent", "#ffc9c9", "#b2f2bb", "#a5d8ff", "#ffec99", "#e5dbff"];

/** The translation key of each color's name. */
const COLOR_KEYS: Record<string, string> = {
  "#1e1e1e": "black",
  "#e03131": "red",
  "#2f9e44": "green",
  "#1971c2": "blue",
  "#f08c00": "orange",
  "#6741d9": "purple",
  transparent: "transparent",
  "#ffc9c9": "pink",
  "#b2f2bb": "light_green",
  "#a5d8ff": "light_blue",
  "#ffec99": "yellow",
  "#e5dbff": "lilac",
};

const SHAPE_TOOLS: Partial<Record<Tool, Kind>> = {
  rectangle: "rectangle",
  diamond: "diamond",
  ellipse: "ellipse",
  arrow: "arrow",
  line: "line",
  freedraw: "freedraw",
  text: "text",
};

/** Which kinds the panel is about: the selection, or the active tool. */
function panelKinds(state: CanvasState): Kind[] {
  if (state.selection > 0) return state.kinds;
  const k = SHAPE_TOOLS[state.tool];
  return k ? [k] : [];
}

const FILLED: ReadonlySet<Kind> = new Set<Kind>(["rectangle", "ellipse", "diamond"]);

/** A small titled group of controls in the style panel. */
function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div style={{ marginBottom: 10 }}>
      <p className="qn-text" style={{ fontSize: 11.5, fontWeight: 600, color: "var(--md-sys-color-on-surface-variant)", marginBottom: 4 }}>{label}</p>
      {children}
    </div>
  );
}

/** A row of color buttons that work as one radio group, each named by its color. */
function Swatches({ colors, value, onPick, label }: { colors: string[]; value: string; onPick: (c: string) => void; label: string }) {
  const { t } = useT();
  const name = (c: string) => (COLOR_KEYS[c] ? t(`canvas:color_${COLOR_KEYS[c]}`) : c);
  return (
    <div style={{ display: "flex", gap: 4 }} role="radiogroup" aria-label={label}>
      {colors.map((c) => {
        const on = c.toLowerCase() === value.toLowerCase();
        return (
          <Tooltip key={c} title={name(c)}>
            <button
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={name(c)}
              onClick={() => onPick(c)}
              className="qn-swatch"
              style={{
                background:
                  c === "transparent"
                    ? "repeating-conic-gradient(#ddd 0% 25%, #fff 0% 50%) 50% / 8px 8px"
                    : c,
              }}
            />
          </Tooltip>
        );
      })}
    </div>
  );
}

/** A segmented choice between a few values; numbers are carried as string keys and
 * mapped back through the options. */
function Choice<T extends string | number>({
  value,
  options,
  onPick,
  label,
}: {
  value: T;
  options: { value: T; label: string; icon?: IconName }[];
  onPick: (v: T) => void;
  label: string;
}) {
  // Segments carry string keys; numbers map back through the options list.
  return (
    <Segmented
      dense
      aria-label={label}
      value={String(value)}
      onChange={(k) => {
        const o = options.find((x) => String(x.value) === k);
        if (o) onPick(o.value);
      }}
      options={options.map((o) =>
        o.icon
          ? { value: String(o.value), icon: o.icon, label: o.label, title: o.label }
          : { value: String(o.value), text: o.label, label: o.label },
      )}
    />
  );
}

export interface StyleActions {
  onStyle: (s: CanvasStyle) => void;
  onReorder: (forward: boolean, toEnd: boolean) => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onLock: () => void;
}

/** The style and arrange controls for the selected shapes, or for the next shape of the
 * active tool; shows only the controls those kinds of shape have, and nothing for none. */
export function StylePanel({ state, ...a }: { state: CanvasState } & StyleActions) {
  const { t } = useT();
  const kinds = panelKinds(state);
  if (kinds.length === 0) return null;
  const s = state.style;
  const set = (patch: Partial<CanvasStyle>) => a.onStyle({ ...s, ...patch });
  const onlyText = kinds.every((k) => k === "text");
  const hasFill = kinds.some((k) => FILLED.has(k));
  const hasText = kinds.includes("text");
  const hasArrow = kinds.includes("arrow");
  const sketchy = kinds.some((k) => k !== "text" && k !== "freedraw");

  return (
    <div className="qn-paper qn-cv-style" style={{ padding: 12, width: 244, border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 20, boxShadow: "0 6px 24px rgba(0,0,0,0.08)" }}

      aria-label={t("canvas:style")}
      onPointerDown={(e) => e.stopPropagation()}>
      <Section label={t("canvas:stroke")}>
        <Swatches label={t("canvas:stroke_color")} colors={STROKES} value={s.strokeColor} onPick={(c) => set({ strokeColor: c })} />
      </Section>
      {hasFill && (
        <>
          <Section label={t("canvas:background")}>
            <Swatches label={t("canvas:background_color")} colors={FILLS} value={s.backgroundColor} onPick={(c) => set({ backgroundColor: c })} />
          </Section>
          {s.backgroundColor !== "transparent" && (
            <Section label={t("canvas:fill")}>
              <Choice<FillStyle>
                label={t("canvas:fill")}
                value={s.fillStyle}
                onPick={(v) => set({ fillStyle: v })}
                options={[
                  { value: "hachure", label: t("canvas:fill_hachure") },
                  { value: "cross-hatch", label: t("canvas:fill_cross_hatch") },
                  { value: "solid", label: t("canvas:fill_solid") },
                ]}
              />
            </Section>
          )}
        </>
      )}
      {!onlyText && (
        <>
          <Section label={t("canvas:stroke_width")}>
            <Choice<number>
              label={t("canvas:stroke_width")}
              value={s.strokeWidth}
              onPick={(v) => set({ strokeWidth: v })}
              options={[
                { value: 1, label: t("canvas:width_thin") },
                { value: 2, label: t("canvas:width_medium") },
                { value: 4, label: t("canvas:width_thick") },
              ]}
            />
          </Section>
          <Section label={t("canvas:stroke_style")}>
            <Choice<StrokeStyle>
              label={t("canvas:stroke_style")}
              value={s.strokeStyle}
              onPick={(v) => set({ strokeStyle: v })}
              options={[
                { value: "solid", label: t("canvas:stroke_solid") },
                { value: "dashed", label: t("canvas:stroke_dashed") },
                { value: "dotted", label: t("canvas:stroke_dotted") },
              ]}
            />
          </Section>
        </>
      )}
      {sketchy && (
        <Section label={t("canvas:sloppiness")}>
          <Choice<number>
            label={t("canvas:sloppiness")}
            value={s.roughness}
            onPick={(v) => set({ roughness: v })}
            options={[
              { value: 0, label: t("canvas:sloppiness_precise") },
              { value: 1, label: t("canvas:hand_drawn") },
              { value: 2, label: t("canvas:sloppiness_scribble") },
            ]}
          />
        </Section>
      )}
      {hasArrow && (
        <Section label={t("canvas:arrowheads")}>
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <Choice<Arrowhead | "none">
              label={t("canvas:arrow_start")}
              value={s.startArrowhead ?? "none"}
              onPick={(v) => set({ startArrowhead: v === "none" ? null : v })}
              options={[
                { value: "none", label: "—" },
                { value: "arrow", label: "←" },
                { value: "dot", label: "●" },
              ]}
            />
            <Choice<Arrowhead | "none">
              label={t("canvas:arrow_end")}
              value={s.endArrowhead ?? "none"}
              onPick={(v) => set({ endArrowhead: v === "none" ? null : v })}
              options={[
                { value: "none", label: "—" },
                { value: "arrow", label: "→" },
                { value: "triangle", label: "▶" },
                { value: "bar", label: "⊣" },
              ]}
            />
          </div>
        </Section>
      )}
      {hasText && (
        <>
          <Section label={t("canvas:font")}>
            <Choice<number>
              label={t("canvas:font")}
              value={s.fontFamily}
              onPick={(v) => set({ fontFamily: v })}
              options={[
                { value: 1, label: t("canvas:hand_drawn") },
                { value: 2, label: t("canvas:font_normal") },
                { value: 3, label: t("canvas:font_code") },
              ]}
            />
          </Section>
          <Section label={t("canvas:size")}>
            <Choice<number>
              label={t("canvas:text_size")}
              value={s.fontSize}
              onPick={(v) => set({ fontSize: v })}
              options={[
                { value: 16, label: t("canvas:size_s") },
                { value: 20, label: t("canvas:size_m") },
                { value: 28, label: t("canvas:size_l") },
                { value: 36, label: t("canvas:size_xl") },
              ]}
            />
          </Section>
          <Section label={t("canvas:alignment")}>
            <Choice<TextAlign>
              label={t("canvas:alignment")}
              value={s.textAlign}
              onPick={(v) => set({ textAlign: v })}
              options={[
                { value: "left", label: t("canvas:align_left"), icon: "format_align_left" },
                { value: "center", label: t("canvas:align_center"), icon: "format_align_center" },
                { value: "right", label: t("canvas:align_right"), icon: "format_align_right" },
              ]}
            />
          </Section>
        </>
      )}
      <Section label={t("canvas:opacity")}>
        <Slider
          aria-label={t("canvas:opacity")}
          min={10}
          max={100}
          step={10}
          value={s.opacity}
          onChange={(v) => set({ opacity: v })}
          style={{ width: "100%" }}
        />
      </Section>
      {state.selection > 0 && (
        <>
          <Divider style={{ margin: "8px 0" }} />
          <div style={{ display: "flex", justifyContent: "space-between" }}>
            {[
              { label: t("canvas:send_to_back"), icon: "flip_to_back" as IconName, run: () => a.onReorder(false, true) },
              { label: t("canvas:send_backward"), icon: "arrow_downward" as IconName, run: () => a.onReorder(false, false) },
              { label: t("canvas:bring_forward"), icon: "arrow_upward" as IconName, run: () => a.onReorder(true, false) },
              { label: t("canvas:bring_to_front"), icon: "flip_to_front" as IconName, run: () => a.onReorder(true, true) },
              { label: t("canvas:duplicate"), icon: "content_copy" as IconName, run: a.onDuplicate },
              { label: t("canvas:lock"), icon: "lock" as IconName, run: a.onLock },
              { label: t("canvas:delete"), icon: "delete" as IconName, run: a.onDelete },
            ].map((b) => (
              <Tooltip key={b.label} title={b.label}>
                <IconButton size="small" label={b.label} icon={b.icon} onClick={b.run} />
              </Tooltip>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
