// "Organizar": the person says in words what to do with the shapes on the
// board ("ligue a coleta à análise e alinhe tudo à esquerda"), and the
// model on this computer turns it into loose actions: connect, align,
// distribute, add. The model sees only a numbered list of the shapes (what
// each is and the words in it); the core checks every line against that
// list, and the board carries the actions out as one step, so Ctrl+Z takes
// them all back.
import { useState } from "react";
import { Alert, Button, Dialog, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useModelDialog } from "../lib/modelJob";
import { JobProgress } from "../components/JobProgress";
import { vaultLocks } from "../lib/session";
import { useT, type I18n } from "../i18n";
import type { InsertResult } from "./DiagramDialog";

/** A shape on the board as the board lists it for the actions. */
export interface ListedShape {
  id: string;
  kind: string;
  label: string;
  /** Every element that moves with it, as listed: handed back so the board can tell when the shape changed since. */
  members: string[];
}

/** What the board needs back of each listed shape to carry the actions out. */
export type ListedUnit = Pick<ListedShape, "id" | "members">;

/** The most shapes one request may name, as the core allows. */
export const MAX_SHAPES = 40;
/** The longest request, in characters, as the core allows. */
const MAX_REQUEST = 500;

/** The board's complaint, in the window's language, with its line if it has one. */
export function actionsProblemText(t: I18n["t"], code: string, line: number | null): string {
  const known = [
    "actions_empty",
    "actions_too_long",
    "actions_too_many",
    "actions_syntax",
    "actions_unknown_shape",
    "actions_same_shape",
    "actions_too_few",
    "actions_bad_label",
    "actions_busy",
    "actions_gone",
  ];
  // A key that ends in "_many" or "_few" reads as a plural form, so these
  // two have longer names in the files.
  const renamed: Record<string, string> = {
    actions_too_many: "actions_too_many_lines",
    actions_too_few: "actions_too_few_shapes",
  };
  const key = renamed[code] ?? code;
  const what = known.includes(code) ? t(`arrange:${key}`) : t("arrange:actions_unknown");
  return line == null ? what : t("arrange:at_line", { line, what });
}

/** "Organizar": the person writes what to do with the board's shapes, the local model
 * turns it into actions on the listed shapes, and `onApply` carries them out as one step. */
export function ArrangeDialog({
  open,
  noteId,
  list,
  onClose,
  onApply,
  onDone,
}: {
  open: boolean;
  /** The board's note: a sensitive board is arranged only by the model on this computer. */
  noteId: string;
  /** The shapes the actions may name now: the ones picked, or all of them. */
  list: () => { shapes: ListedShape[]; picked: boolean };
  onClose: () => void;
  /** Carries the actions out on the listed shapes, in their order (or says why it cannot). */
  onApply: (actions: string, shapes: ListedUnit[]) => InsertResult;
  /** Called once the actions are on the board, with how many there were. */
  onDone: (count: number) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [request, setRequest] = useState("");
  const [seen, setSeen] = useState<{ shapes: ListedShape[]; picked: boolean }>({ shapes: [], picked: false });
  // A request belongs to the opening it started in; leaving the screen
  // while one runs stops it, since nobody could press "Parar" any more.
  // `list` is read once per opening: the picture of the board the person
  // saw when they opened the window.
  const { status, noModel, running, loading, error, setError, stop, run } = useModelDialog(api, open, {
    opened: () => setSeen(list()),
  });
  const tooMany = seen.shapes.length > MAX_SHAPES;
  const tooLong = [...request].length > MAX_REQUEST;

  const ask = async () => {
    // The list is taken again at the moment of asking: the numbers the
    // model answers with point into this list, and into no other.
    const now = list();
    setSeen(now);
    if (now.shapes.length > MAX_SHAPES) return;
    const locks = vaultLocks.now();
    await run(
      (tag) =>
        api.boardArrange(
          noteId,
          now.shapes.map((s) => ({ kind: s.kind, label: s.label })),
          request.trim(),
          tag,
        ),
      (out) => {
        const r = onApply(
          out.actions,
          now.shapes.map((s) => ({ id: s.id, members: s.members })),
        );
        if (r.ok) onDone(r.count);
        else setError(actionsProblemText(t, r.code, r.line));
      },
      // Asked to lock meanwhile: the answer is for a vault that is closing.
      { still: () => locks === vaultLocks.now() },
    );
  };

  const count = seen.shapes.length;
  const scope = seen.picked
    ? count === 0
      ? t("arrange:scope_picked_none")
      : t("arrange:scope_picked", { count })
    : count === 0
      ? t("arrange:scope_empty")
      : t("arrange:scope_all", { count });

  return (
    <Dialog
      open={open}
      onClose={running ? undefined : onClose}
      title={t("arrange:title")}
      actions={
        running ? (
          <Button variant="outlined" onClick={stop}>
            {t("arrange:stop")}
          </Button>
        ) : (
          <>
            <Button onClick={onClose}>{t("arrange:close")}</Button>
            <Button
              variant="filled"
              disabled={noModel || !status || !request.trim() || tooMany || tooLong}
              onClick={() => void ask()}
            >
              {t("arrange:make")}
            </Button>
          </>
        )
      }
    >
      <p className="qn-text qn-muted" style={{ marginBottom: 8 }}>
        {t("arrange:intro")}
      </p>
      <p className="qn-text" style={{ marginBottom: 16, fontSize: 13 }} role="status">
        {scope}
      </p>
      {noModel && (
        <Alert severity="info" style={{ marginBottom: 16 }}>
          {t("arrange:no_model")}
        </Alert>
      )}
      {tooMany && (
        <Alert severity="warning" style={{ marginBottom: 16 }}>
          {t("arrange:too_many_shapes", { max: MAX_SHAPES })}
        </Alert>
      )}
      <TextField
        label={t("arrange:request")}
        value={request}
        onValue={setRequest}
        multiline
        rows={3}
        disabled={running}
        placeholder={t("arrange:placeholder")}
        style={{ width: "100%" }}
      />
      {tooLong && (
        <p className="qn-text" style={{ fontSize: 13, marginTop: 4, color: "var(--md-sys-color-error)" }}>
          {t("arrange:too_long", { max: MAX_REQUEST })}
        </p>
      )}
      {running && (
        <JobProgress label={t("arrange:progress_label")} text={loading ? t("arrange:loading") : t("arrange:working")} />
      )}
      {error && (
        <Alert severity="error" style={{ marginTop: 16 }}>
          {error}
        </Alert>
      )}
    </Dialog>
  );
}
