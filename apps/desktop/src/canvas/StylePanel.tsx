// Style and arrange controls for the canvas: what the next shape looks like,
// or what the selected shapes look like when something is selected.
import { Box, Divider, IconButton, Paper, Slider, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from "@mui/material";
import FlipToFrontOutlined from "@mui/icons-material/FlipToFrontOutlined";
import FlipToBackOutlined from "@mui/icons-material/FlipToBackOutlined";
import ArrowUpwardOutlined from "@mui/icons-material/ArrowUpwardOutlined";
import ArrowDownwardOutlined from "@mui/icons-material/ArrowDownwardOutlined";
import ContentCopyOutlined from "@mui/icons-material/ContentCopyOutlined";
import DeleteOutlineOutlined from "@mui/icons-material/DeleteOutlineOutlined";
import LockOutlined from "@mui/icons-material/LockOutlined";
import FormatAlignLeft from "@mui/icons-material/FormatAlignLeft";
import FormatAlignCenter from "@mui/icons-material/FormatAlignCenter";
import FormatAlignRight from "@mui/icons-material/FormatAlignRight";
import type { ReactNode } from "react";
import type { Arrowhead, CanvasState, CanvasStyle, FillStyle, Kind, StrokeStyle, TextAlign, Tool } from "./wasm";

// Open Color shades (MIT), readable on white and after the dark-mode inversion.
export const STROKES = ["#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00", "#6741d9"];
export const FILLS = ["transparent", "#ffc9c9", "#b2f2bb", "#a5d8ff", "#ffec99", "#e5dbff"];

const COLOR_NAMES: Record<string, string> = {
  "#1e1e1e": "Preto",
  "#e03131": "Vermelho",
  "#2f9e44": "Verde",
  "#1971c2": "Azul",
  "#f08c00": "Laranja",
  "#6741d9": "Roxo",
  transparent: "Sem fundo",
  "#ffc9c9": "Rosa",
  "#b2f2bb": "Verde claro",
  "#a5d8ff": "Azul claro",
  "#ffec99": "Amarelo",
  "#e5dbff": "Lilás",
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
export function panelKinds(state: CanvasState): Kind[] {
  if (state.selection > 0) return state.kinds;
  const k = SHAPE_TOOLS[state.tool];
  return k ? [k] : [];
}

const FILLED: Kind[] = ["rectangle", "ellipse", "diamond"];

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Box sx={{ mb: 1.25 }}>
      <Typography sx={{ fontSize: 11.5, fontWeight: 600, color: "text.secondary", mb: 0.5 }}>{label}</Typography>
      {children}
    </Box>
  );
}

function Swatches({ colors, value, onPick, label }: { colors: string[]; value: string; onPick: (c: string) => void; label: string }) {
  return (
    <Box role="radiogroup" aria-label={label} sx={{ display: "flex", gap: 0.5 }}>
      {colors.map((c) => {
        const on = c.toLowerCase() === value.toLowerCase();
        return (
          <Tooltip key={c} title={COLOR_NAMES[c] ?? c}>
            <Box
              component="button"
              role="radio"
              aria-checked={on}
              aria-label={COLOR_NAMES[c] ?? c}
              onClick={() => onPick(c)}
              sx={{
                width: 22,
                height: 22,
                p: 0,
                borderRadius: "5px",
                cursor: "pointer",
                border: "1px solid",
                borderColor: on ? "primary.main" : "divider",
                outline: on ? "2px solid" : "none",
                outlineColor: "primary.main",
                outlineOffset: 1,
                background:
                  c === "transparent"
                    ? "repeating-conic-gradient(#ddd 0% 25%, #fff 0% 50%) 50% / 8px 8px"
                    : c,
              }}
            />
          </Tooltip>
        );
      })}
    </Box>
  );
}

function Choice<T extends string | number>({
  value,
  options,
  onPick,
  label,
}: {
  value: T;
  options: { value: T; label: string; icon?: ReactNode }[];
  onPick: (v: T) => void;
  label: string;
}) {
  return (
    <ToggleButtonGroup
      size="small"
      exclusive
      value={value}
      aria-label={label}
      onChange={(_, v: T | null) => v !== null && onPick(v)}
      sx={{ "& .MuiToggleButton-root": { px: 1, py: 0.25, fontSize: 12, minWidth: 34 } }}
    >
      {options.map((o) => (
        <ToggleButton key={String(o.value)} value={o.value} aria-label={o.label}>
          {o.icon ? <Tooltip title={o.label}><Box sx={{ display: "flex" }}>{o.icon}</Box></Tooltip> : o.label}
        </ToggleButton>
      ))}
    </ToggleButtonGroup>
  );
}

export interface StyleActions {
  onStyle: (s: CanvasStyle) => void;
  onReorder: (forward: boolean, toEnd: boolean) => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onLock: () => void;
}

export function StylePanel({ state, ...a }: { state: CanvasState } & StyleActions) {
  const kinds = panelKinds(state);
  if (kinds.length === 0) return null;
  const s = state.style;
  const set = (patch: Partial<CanvasStyle>) => a.onStyle({ ...s, ...patch });
  const onlyText = kinds.every((k) => k === "text");
  const hasFill = kinds.some((k) => FILLED.includes(k));
  const hasText = kinds.includes("text");
  const hasArrow = kinds.includes("arrow");
  const sketchy = kinds.some((k) => k !== "text" && k !== "freedraw");

  return (
    <Paper
      elevation={0}
      aria-label="Estilo"
      onPointerDown={(e) => e.stopPropagation()}
      sx={{ p: 1.5, width: 244, border: 1, borderColor: "divider", borderRadius: 2.5, boxShadow: "0 6px 24px rgba(0,0,0,0.08)" }}
    >
      <Section label="Traço">
        <Swatches label="Cor do traço" colors={STROKES} value={s.strokeColor} onPick={(c) => set({ strokeColor: c })} />
      </Section>
      {hasFill && (
        <>
          <Section label="Fundo">
            <Swatches label="Cor de fundo" colors={FILLS} value={s.backgroundColor} onPick={(c) => set({ backgroundColor: c })} />
          </Section>
          {s.backgroundColor !== "transparent" && (
            <Section label="Preenchimento">
              <Choice<FillStyle>
                label="Preenchimento"
                value={s.fillStyle}
                onPick={(v) => set({ fillStyle: v })}
                options={[
                  { value: "hachure", label: "Hachura" },
                  { value: "cross-hatch", label: "Cruzada" },
                  { value: "solid", label: "Sólido" },
                ]}
              />
            </Section>
          )}
        </>
      )}
      {!onlyText && (
        <>
          <Section label="Espessura">
            <Choice<number>
              label="Espessura"
              value={s.strokeWidth}
              onPick={(v) => set({ strokeWidth: v })}
              options={[
                { value: 1, label: "Fina" },
                { value: 2, label: "Média" },
                { value: 4, label: "Grossa" },
              ]}
            />
          </Section>
          <Section label="Estilo do traço">
            <Choice<StrokeStyle>
              label="Estilo do traço"
              value={s.strokeStyle}
              onPick={(v) => set({ strokeStyle: v })}
              options={[
                { value: "solid", label: "Contínuo" },
                { value: "dashed", label: "Tracejado" },
                { value: "dotted", label: "Pontilhado" },
              ]}
            />
          </Section>
        </>
      )}
      {sketchy && (
        <Section label="Traçado">
          <Choice<number>
            label="Traçado"
            value={s.roughness}
            onPick={(v) => set({ roughness: v })}
            options={[
              { value: 0, label: "Preciso" },
              { value: 1, label: "À mão" },
              { value: 2, label: "Rabisco" },
            ]}
          />
        </Section>
      )}
      {hasArrow && (
        <Section label="Pontas da seta">
          <Box sx={{ display: "flex", gap: 0.75, flexWrap: "wrap" }}>
            <Choice<Arrowhead | "none">
              label="Início da seta"
              value={s.startArrowhead ?? "none"}
              onPick={(v) => set({ startArrowhead: v === "none" ? null : v })}
              options={[
                { value: "none", label: "—" },
                { value: "arrow", label: "←" },
                { value: "dot", label: "●" },
              ]}
            />
            <Choice<Arrowhead | "none">
              label="Fim da seta"
              value={s.endArrowhead ?? "none"}
              onPick={(v) => set({ endArrowhead: v === "none" ? null : v })}
              options={[
                { value: "none", label: "—" },
                { value: "arrow", label: "→" },
                { value: "triangle", label: "▶" },
                { value: "bar", label: "⊣" },
              ]}
            />
          </Box>
        </Section>
      )}
      {hasText && (
        <>
          <Section label="Fonte">
            <Choice<number>
              label="Fonte"
              value={s.fontFamily}
              onPick={(v) => set({ fontFamily: v })}
              options={[
                { value: 1, label: "À mão" },
                { value: 2, label: "Normal" },
                { value: 3, label: "Código" },
              ]}
            />
          </Section>
          <Section label="Tamanho">
            <Choice<number>
              label="Tamanho do texto"
              value={s.fontSize}
              onPick={(v) => set({ fontSize: v })}
              options={[
                { value: 16, label: "P" },
                { value: 20, label: "M" },
                { value: 28, label: "G" },
                { value: 36, label: "GG" },
              ]}
            />
          </Section>
          <Section label="Alinhamento">
            <Choice<TextAlign>
              label="Alinhamento"
              value={s.textAlign}
              onPick={(v) => set({ textAlign: v })}
              options={[
                { value: "left", label: "Esquerda", icon: <FormatAlignLeft fontSize="small" /> },
                { value: "center", label: "Centro", icon: <FormatAlignCenter fontSize="small" /> },
                { value: "right", label: "Direita", icon: <FormatAlignRight fontSize="small" /> },
              ]}
            />
          </Section>
        </>
      )}
      <Section label="Opacidade">
        <Slider
          size="small"
          aria-label="Opacidade"
          min={10}
          max={100}
          step={10}
          value={s.opacity}
          onChange={(_, v) => set({ opacity: v as number })}
          sx={{ mx: 0.5, width: "calc(100% - 8px)" }}
        />
      </Section>
      {state.selection > 0 && (
        <>
          <Divider sx={{ my: 1 }} />
          <Box sx={{ display: "flex", justifyContent: "space-between" }}>
            {[
              { label: "Enviar para trás", icon: <FlipToBackOutlined fontSize="small" />, run: () => a.onReorder(false, true) },
              { label: "Recuar", icon: <ArrowDownwardOutlined fontSize="small" />, run: () => a.onReorder(false, false) },
              { label: "Avançar", icon: <ArrowUpwardOutlined fontSize="small" />, run: () => a.onReorder(true, false) },
              { label: "Trazer para frente", icon: <FlipToFrontOutlined fontSize="small" />, run: () => a.onReorder(true, true) },
              { label: "Duplicar", icon: <ContentCopyOutlined fontSize="small" />, run: a.onDuplicate },
              { label: "Travar", icon: <LockOutlined fontSize="small" />, run: a.onLock },
              { label: "Apagar", icon: <DeleteOutlineOutlined fontSize="small" />, run: a.onDelete },
            ].map((b) => (
              <Tooltip key={b.label} title={b.label}>
                <IconButton size="small" aria-label={b.label} onClick={b.run}>
                  {b.icon}
                </IconButton>
              </Tooltip>
            ))}
          </Box>
        </>
      )}
    </Paper>
  );
}
