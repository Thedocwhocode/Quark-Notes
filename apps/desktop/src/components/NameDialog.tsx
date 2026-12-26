import { useEffect, useState } from "react";
import { Button, Dialog, TextField } from "../ui";
import { useT } from "../i18n";

export interface NameDialogProps {
  open: boolean;
  title: string;
  initial?: string;
  confirm: string;
  onClose: () => void;
  onSubmit: (name: string) => void;
}

/** A small dialog that asks for a name (a folder's, say), starting from `initial`. */
export function NameDialog({ open, title, initial = "", confirm, onClose, onSubmit }: NameDialogProps) {
  const { t } = useT();
  const [name, setName] = useState(initial);
  useEffect(() => {
    if (open) setName(initial);
  }, [open, initial]);
  const valid = name.trim().length > 0;
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title={title}
      onSubmit={() => {
        if (valid) onSubmit(name.trim());
      }}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button type="submit" variant="filled" disabled={!valid}>
            {confirm}
          </Button>
        </>
      }
    >
      <TextField autoFocus label={t("ui:name")} value={name} onValue={setName} />
    </Dialog>
  );
}

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  body: string;
  confirm: string;
  onClose: () => void;
  onConfirm: () => void;
  /** False for an action that loses nothing: its button is not red. */
  destructive?: boolean;
}

/** A small dialog that asks the person to confirm an action before it happens. */
export function ConfirmDialog({ open, title, body, confirm, onClose, onConfirm, destructive = true }: ConfirmDialogProps) {
  const { t } = useT();
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title={title}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button tone={destructive ? "error" : undefined} variant="filled" onClick={onConfirm}>
            {confirm}
          </Button>
        </>
      }
    >
      {body}
    </Dialog>
  );
}
