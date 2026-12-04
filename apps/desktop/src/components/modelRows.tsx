// The pieces a row of a model list shares, in "Perguntar" and in "Voz":
// the outlined frame, filled when the model is the one in use, and the bar
// of a download under way.
import type { ReactNode } from "react";
import { Progress } from "../ui";

/** One model's row: outlined, and filled when it is the one in use; named for the model. */
export function ModelFrame({ label, inUse, children }: { label: string; inUse: boolean; children: ReactNode }) {
  return (
    <div style={{ border: `1px solid ${inUse ? "var(--md-sys-color-primary)" : "var(--md-sys-color-outline-variant)"}`, borderRadius: 24, paddingLeft: 16, paddingRight: 16, paddingTop: 12, paddingBottom: 12, background: inUse ? "color-mix(in srgb, var(--md-sys-color-on-surface) 8%, transparent)" : "transparent" }}
      role="group"
      aria-label={label}>
      {children}
    </div>
  );
}

/** A download under way: `text` says how far it went, and the bar (named `label`) shows bytes done of bytes total. */
export function DownloadProgress({ done, total, text, label }: { done: number; total: number; text: string; label: string }) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 8 }}>
      <p className="qn-text" style={{ fontSize: 13 }}>
        {text}
      </p>
      <Progress value={total ? done / total : 0} aria-label={label} />
    </div>
  );
}
