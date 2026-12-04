// The notice a window shows while the model on this computer works on its
// job: a bar and one line under it.
import type { ReactNode } from "react";
import { Progress } from "../ui";

/** A model job under way: the bar (named `label`; moving when `value` is left out) and `text` under it. */
export function JobProgress({ label, value, text }: { label: string; value?: number; text: ReactNode }) {
  return (
    <div style={{ marginTop: 16 }} role="status">
      <Progress value={value} aria-label={label} />
      <p className="qn-text qn-muted" style={{ fontSize: 13, marginTop: 8 }}>
        {text}
      </p>
    </div>
  );
}
