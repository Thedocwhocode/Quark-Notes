// The thesis details (phase 17, deliverable 2): what the cover, the title
// page, the catalogue card, the approval page and the abstracts' keyword
// lines are made from when the manuscript goes out as an ABNT PDF. The
// title is the manuscript's own; everything here is optional, and a field
// left empty leaves its line out of the PDF.
//
// The vault checks the details again (crates/qn-core/src/thesis.rs); the
// dialog only keeps them in a shape it takes (model.ts, `readThesis`).
//
// Analogy: the form the graduate office hands out before the binding:
// name, programme, advisor, board, city and year, filled in once and
// copied by the print shop onto the cover, the title page and the
// approval sheet.
import { useEffect, useRef, useState } from "react";
import { Button, Dialog, Select, Switch, TextField } from "../ui";
import { useT } from "../i18n";
import { THESIS_KINDS, type ThesisDetails, type ThesisKind } from "../lib/types";
import {
  MAX_EXAMINERS,
  MAX_KEYWORD,
  MAX_KEYWORDS,
  MAX_THESIS_FICHA,
  MAX_THESIS_FIELD,
  MAX_THESIS_NATURE,
  THESIS_LINES,
  readThesis,
  thesisForm,
  type ThesisForm,
} from "./model";

/** The thesis details dialog, open while `details` is not null; `onSave`
 * gets the details as the vault will keep them and the details the dialog
 * opened with, so only what was changed here is written. */
export function ThesisDialog({
  details,
  onClose,
  onSave,
}: {
  details: ThesisDetails | null;
  onClose: () => void;
  onSave: (details: ThesisDetails, before: ThesisDetails) => void;
}) {
  const { t } = useT();
  const [form, setForm] = useState<ThesisForm | null>(null);
  // What the dialog opened with: the form starts from it, and only the
  // fields that differ from it are saved.
  const [opened, setOpened] = useState<ThesisDetails | null>(null);
  // The form starts from the details each time the dialog opens, and only
  // then, so another device's change does not wipe what is being typed.
  const latest = useRef(details);
  latest.current = details;
  const open = details !== null;
  useEffect(() => {
    const start = open ? latest.current : null;
    setOpened(start);
    setForm(start ? thesisForm(start) : null);
  }, [open]);
  if (!open || !form || !opened) return <Dialog open={false} />;

  const { details: read, problem } = readThesis(form, opened);
  const set = <K extends keyof ThesisForm>(key: K) => (value: ThesisForm[K]) => setForm({ ...form, [key]: value });
  const kinds = THESIS_KINDS.map((k) => ({ value: k, label: t(`manuscript:kind_${k}`) }));
  return (
    <Dialog
      open
      onClose={onClose}
      size="md"
      title={t("manuscript:thesis_title")}
      onSubmit={() => {
        if (problem) return;
        onSave(read, opened);
        onClose();
      }}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button type="submit" variant="filled" disabled={problem !== null}>
            {t("manuscript:save")}
          </Button>
        </>
      }
    >
      <div className="qn-ms-thesis">
        <p className="qn-ms-thesis-hint">{t("manuscript:thesis_hint")}</p>
        <Select<ThesisKind>
          label={t("manuscript:kind_label")}
          value={form.kind === "" ? "tese" : form.kind}
          options={kinds}
          onChange={set("kind")}
        />
        {THESIS_LINES.map((key) => (
          <TextField
            key={key}
            label={t(`manuscript:thesis_${key}`)}
            value={form[key]}
            onValue={set(key)}
            maxLength={key === "nature" ? MAX_THESIS_NATURE : MAX_THESIS_FIELD}
            multiline={key === "nature"}
            rows={key === "nature" ? 3 : undefined}
            helperText={key === "nature" ? t("manuscript:thesis_nature_hint") : undefined}
          />
        ))}
        <TextField
          label={t("manuscript:thesis_examiners")}
          value={form.examiners}
          onValue={set("examiners")}
          multiline
          rows={3}
          error={problem === "examiners"}
          errorText={t("manuscript:thesis_list_bad", { max: MAX_EXAMINERS, longest: MAX_THESIS_FIELD })}
          helperText={t("manuscript:thesis_examiners_hint")}
        />
        <TextField
          label={t("manuscript:thesis_keywords")}
          value={form.keywords}
          onValue={set("keywords")}
          error={problem === "keywords"}
          errorText={t("manuscript:thesis_list_bad", { max: MAX_KEYWORDS, longest: MAX_KEYWORD })}
          helperText={t("manuscript:thesis_keywords_hint")}
        />
        <TextField
          label={t("manuscript:thesis_keywordsEn")}
          value={form.keywordsEn}
          onValue={set("keywordsEn")}
          error={problem === "keywordsEn"}
          errorText={t("manuscript:thesis_list_bad", { max: MAX_KEYWORDS, longest: MAX_KEYWORD })}
        />
        <TextField
          label={t("manuscript:thesis_ficha")}
          value={form.ficha}
          onValue={set("ficha")}
          multiline
          rows={5}
          maxLength={MAX_THESIS_FICHA}
          mono
          helperText={t("manuscript:thesis_ficha_hint")}
        />
        <Switch checked={form.sans} onChange={set("sans")} label={t("manuscript:thesis_sans")} />
      </div>
    </Dialog>
  );
}
