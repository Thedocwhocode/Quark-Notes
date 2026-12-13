// The manuscript's two small dialogs (phase 17, deliverable 1): the word
// goal of the whole or of one section, and the title of a new chapter,
// which the vault writes as a text note of its own in the manuscript's
// folder.
//
// Analogy: the pencilled target on a binder's divider, and the blank
// divider slipped in at the back with the new chapter's name on its tab.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, TextField } from "../ui";
import { useT } from "../i18n";
import { MAX_TITLE, MAX_WORD_GOAL, readGoal } from "./model";

/** Whose goal the dialog sets: the whole manuscript's, or one section's
 * (named by its title). */
export type GoalTarget = { kind: "whole"; goal: number } | { kind: "section"; id: string; title: string; goal: number };

/** The goal dialog for `target` (closed while `null`). `onSave` gets the
 * goal typed, 0 for none; an unreadable number keeps Salvar off. */
export function GoalDialog({
  target,
  onClose,
  onSave,
}: {
  target: GoalTarget | null;
  onClose: () => void;
  onSave: (words: number) => void;
}) {
  const { t, locale } = useT();
  const [typed, setTyped] = useState("");
  // The field starts from the goal each time the dialog opens on a target,
  // and only then, so another device's change does not wipe what is typed.
  // `target` is new at every render, so it is read through a ref and only
  // a new session (another target, or a reopening) resets the field.
  const latest = useRef(target);
  latest.current = target;
  const session = target && (target.kind === "whole" ? "whole" : target.id);
  useEffect(() => {
    const opened = latest.current;
    if (opened) setTyped(opened.goal > 0 ? String(opened.goal) : "");
  }, [session]);
  if (!target) return <Dialog open={false} />;
  const words = readGoal(typed);
  return (
    <Dialog
      open
      onClose={onClose}
      size="xs"
      title={target.kind === "whole" ? t("manuscript:goal_whole") : t("manuscript:goal_section", { title: target.title })}
      onSubmit={() => {
        if (words === null) return;
        onSave(words);
        onClose();
      }}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button type="submit" variant="filled" disabled={words === null}>
            {t("manuscript:save")}
          </Button>
        </>
      }
    >
      <TextField
        autoFocus
        label={t("manuscript:goal_words")}
        value={typed}
        onValue={setTyped}
        error={words === null}
        errorText={t("manuscript:goal_bad", { max: MAX_WORD_GOAL.toLocaleString(locale) })}
        helperText={t("manuscript:goal_hint")}
      />
    </Dialog>
  );
}

/** A dialog that asks for a name and then does something with it that
 * may fail: a new chapter, a version kept, a version renamed. It opens on
 * `initial`; `onMake` gets the name on one line, trimmed, and resolves to
 * an error text, or null once the work is done: the dialog closes only
 * then, so a failed attempt keeps the name on screen with the reason. The
 * answer counts only in the opening that asked for it. */
export function NamingDialog({
  open,
  title,
  confirm,
  label,
  placeholder,
  hint,
  initial = "",
  maxLength,
  onClose,
  onMake,
}: {
  open: boolean;
  title: string;
  confirm: string;
  label: string;
  placeholder?: string;
  hint?: string;
  initial?: string;
  maxLength: number;
  onClose: () => void;
  onMake: (name: string) => Promise<string | null>;
}) {
  const { t } = useT();
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  // Which opening of the dialog this is: each open and each close counts
  // one more. Work asked for in one opening finishes in that opening only;
  // should the person cancel and open the dialog again meanwhile, the late
  // answer neither closes the new one nor shows its error there. `initial`
  // is read only as the dialog opens, so a name computed at each render (a
  // date) does not wipe what is being typed.
  const opening = useRef(0);
  const first = useRef(initial);
  first.current = initial;
  useEffect(() => {
    opening.current += 1;
    if (open) {
      setName(first.current);
      setFailed(null);
      setBusy(false);
    }
  }, [open]);
  // A pasted line break or tab becomes a space: the vault refuses them in
  // a name and would do nothing.
  const clean = name.replace(/\p{Cc}/gu, " ").trim();
  const make = async () => {
    if (!clean || busy) return;
    setBusy(true);
    setFailed(null);
    const mine = opening.current;
    const err = await onMake(clean);
    if (opening.current !== mine) return;
    setBusy(false);
    if (err === null) onClose();
    else setFailed(err);
  };
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="sm"
      title={title}
      onSubmit={() => void make()}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button type="submit" variant="filled" disabled={!clean || busy}>
            {confirm}
          </Button>
        </>
      }
    >
      {failed && <Alert severity="error">{failed}</Alert>}
      <TextField autoFocus label={label} placeholder={placeholder} helperText={hint} value={name} maxLength={maxLength} onValue={setName} />
    </Dialog>
  );
}

/** The dialog that names a new chapter, open while `open`; see
 * `NamingDialog` for how `onMake` answers. */
export function ChapterDialog({
  open,
  onClose,
  onMake,
}: {
  open: boolean;
  onClose: () => void;
  onMake: (title: string) => Promise<string | null>;
}) {
  const { t } = useT();
  return (
    <NamingDialog
      open={open}
      onClose={onClose}
      onMake={onMake}
      title={t("manuscript:chapter_new")}
      confirm={t("manuscript:chapter_make")}
      label={t("manuscript:chapter_title")}
      placeholder={t("manuscript:chapter_placeholder")}
      hint={t("manuscript:chapter_hint")}
      maxLength={MAX_TITLE}
    />
  );
}
