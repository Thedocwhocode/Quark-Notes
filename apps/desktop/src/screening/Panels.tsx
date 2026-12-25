// The screening's two smaller tabs (phase 16, deliverable 3): the searches
// brought in, each with its database, day, file format and how many
// records it held; and the reasons for excluding, which the full-text
// stage asks for and the PRISMA diagram counts one by one.
//
// Analogy: the two lists taped inside a review's binder. One says where
// every record came from; the other is the agreed list of reasons a
// record may be turned away for, in the order the team reads them.
import { useState } from "react";
import { Button, IconButton, TextField, Tooltip } from "../ui";
import { TitleField } from "../components/TitleField";
import { useT } from "../i18n";
import { newId } from "../lib/newId";
import type { ScreeningOp, ScreeningSource, ScreeningView } from "../lib/types";
import { MAX_REASONS, MAX_REASON_LABEL, MAX_SOURCES, shiftReason } from "./model";

/** The searches, with a button to bring in another and to edit each. */
export function SourcesPanel({
  sources,
  readOnly,
  onNew,
  onEdit,
}: {
  sources: ScreeningSource[];
  readOnly: boolean;
  onNew: () => void;
  onEdit: (s: ScreeningSource) => void;
}) {
  const { t } = useT();
  return (
    <div className="qn-sc-panel">
      <p className="qn-mx-dialog-note">{t("screening:sources_body")}</p>
      {sources.length === 0 ? (
        <p className="qn-mx-empty">{readOnly ? t("screening:sources_empty_read_only") : t("screening:sources_empty")}</p>
      ) : (
        <ul className="qn-sc-list">
          {sources.map((s) => (
            <li key={s.id} className="qn-sc-item">
              <span className="qn-sc-item-text">
                <strong>{s.name}</strong>
                <span className="qn-mx-article-meta">
                  {[s.date, s.format.toUpperCase(), t("screening:records", { count: s.found })].filter(Boolean).join(" · ")}
                </span>
              </span>
              {!readOnly && (
                <IconButton size="small" icon="edit" label={t("screening:source_edit_named", { name: s.name })} onClick={() => onEdit(s)} />
              )}
            </li>
          ))}
        </ul>
      )}
      {!readOnly && (
        <Button variant="tonal" icon="upload_file" disabled={sources.length >= MAX_SOURCES} onClick={onNew}>
          {t("screening:import")}
        </Button>
      )}
    </div>
  );
}

/** The reasons for excluding, renamed in place, moved and removed; a new
 * one goes last. */
export function ReasonsPanel({
  view,
  readOnly,
  write,
}: {
  view: ScreeningView;
  readOnly: boolean;
  write: (op: ScreeningOp) => void;
}) {
  const { t } = useT();
  const [draft, setDraft] = useState("");
  // The reason whose removal waits for a second press.
  const [removing, setRemoving] = useState<string | null>(null);
  const label = draft.replace(/\p{Cc}/gu, " ").trim();
  const full = view.reasons.length >= MAX_REASONS;
  const add = () => {
    if (!label || full) return;
    write({ op: "addReason", id: newId(), label, after: view.reasons.at(-1)?.id });
    setDraft("");
  };
  return (
    <div className="qn-sc-panel">
      <p className="qn-mx-dialog-note">{t("screening:reasons_body")}</p>
      {view.reasons.length === 0 && <p className="qn-mx-empty">{t("screening:reasons_empty")}</p>}
      <ul className="qn-sc-list">
        {view.reasons.map((r, i) => (
          <li key={r.id} className="qn-sc-item">
            <TitleField
              className="qn-sc-reason"
              value={r.label}
              readOnly={readOnly}
              maxLength={MAX_REASON_LABEL}
              label={t("screening:reason_label", { n: i + 1 })}
              required
              onCommit={(text) => write({ op: "setReason", id: r.id, label: text.trim() })}
            />
            {!readOnly && (
              <>
                <IconButton
                  size="small"
                  icon="arrow_upward"
                  label={t("matrix:move_up", { title: r.label })}
                  disabled={i === 0}
                  onClick={() => {
                    const op = shiftReason(view, r.id, -1);
                    if (op) write(op);
                  }}
                />
                <IconButton
                  size="small"
                  icon="arrow_downward"
                  label={t("matrix:move_down", { title: r.label })}
                  disabled={i === view.reasons.length - 1}
                  onClick={() => {
                    const op = shiftReason(view, r.id, 1);
                    if (op) write(op);
                  }}
                />
                <Tooltip title={removing === r.id ? t("screening:reason_remove_warning") : t("screening:reason_remove")}>
                  <Button
                    variant="text"
                    tone="error"
                    aria-label={removing === r.id ? t("screening:reason_remove_confirm_named", { label: r.label }) : t("screening:reason_remove_named", { label: r.label })}
                    onClick={() => {
                      if (removing !== r.id) return setRemoving(r.id);
                      setRemoving(null);
                      write({ op: "removeReason", id: r.id });
                    }}
                  >
                    {removing === r.id ? t("screening:reason_remove_confirm") : t("screening:reason_remove")}
                  </Button>
                </Tooltip>
              </>
            )}
          </li>
        ))}
      </ul>
      {!readOnly && (
        <form
          className="qn-field-row"
          onSubmit={(e) => {
            e.preventDefault();
            add();
          }}
        >
          <TextField
            label={t("screening:reason_new")}
            placeholder={t("screening:reason_new_placeholder")}
            value={draft}
            maxLength={MAX_REASON_LABEL}
            disabled={full}
            onValue={setDraft}
          />
          <Button type="submit" variant="tonal" icon="add" disabled={!label || full}>
            {t("screening:reason_add")}
          </Button>
        </form>
      )}
      {full && <p className="qn-mx-dialog-note">{t("screening:reasons_full", { max: MAX_REASONS })}</p>}
    </div>
  );
}
