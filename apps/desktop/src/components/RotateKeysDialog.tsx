// Changing the master key: the vault gets a new key, a new identity and new
// 24 words, for when the old words may have leaked. Like a lock change with
// the locksmith at the door: first you prove you live here (the password),
// then you get the new key (the words) and try it in the lock (typing them
// back) before the old one stops working. Until that last step nothing
// changes, and cancelling leaves the old words as they were.
import { useEffect, useState } from "react";
import { Alert, Button, Checkbox, Dialog, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import { PasswordField } from "./PasswordFields";

type Step = "intro" | "words" | "confirm";

/** Changes the master key in three steps: the password, the new 24 words, and typing them
 * back. Nothing changes until the last step, and cancelling keeps the old words. */
export function RotateKeysDialog({ open, onClose, onDone }: { open: boolean; onClose: () => void; onDone: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [step, setStep] = useState<Step>("intro");
  const [password, setPassword] = useState("");
  const [words, setWords] = useState<string[]>([]);
  const [saved, setSaved] = useState(false);
  const [typed, setTyped] = useState("");
  const [pending, setPending] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The window can close (the vault locked) while an answer is on its way.
  const alive = useAlive();

  useEffect(() => {
    if (open) {
      // Only the answer to this opening counts: closing and opening again,
      // or a new api, drops a slower answer to an earlier one.
      let current = true;
      api.masterRotationPending().then(
        (p) => {
          if (current) setPending(p);
        },
        () => {
          if (current) setPending(false);
        },
      );
      return () => {
        current = false;
      };
    }
    setStep("intro");
    setPassword("");
    setWords([]);
    setSaved(false);
    setTyped("");
    setError(null);
  }, [open, api]);

  const count = typed.trim().split(/\s+/).filter(Boolean).length;

  async function run(f: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      if (alive.current) setError(errorText(e));
    } finally {
      if (alive.current) setBusy(false);
    }
  }

  const begin = () =>
    run(async () => {
      const next = await api.masterRotationBegin(password);
      if (!alive.current) return;
      setWords(next);
      setPassword("");
      setStep("words");
    });

  const confirm = () =>
    run(async () => {
      await api.masterRotationConfirm(typed.trim().toLowerCase());
      if (alive.current) onDone();
    });

  // Leaving after the words were shown drops the change: those words then
  // open nothing, and the old ones keep working.
  const cancel = () => {
    if (step === "intro") {
      onClose();
      return;
    }
    void run(async () => {
      await api.masterRotationCancel();
      if (alive.current) onClose();
    });
  };

  const submit = step === "intro" ? begin : step === "confirm" ? confirm : () => setStep("confirm");
  const canSubmit =
    !busy && (step === "intro" ? !!password : step === "words" ? saved : count === 24);

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : cancel}
      size="sm"
      title={t("keys:title")}
      onSubmit={() => {
        if (canSubmit) void submit();
      }}
      actions={
        <>
          <Button onClick={cancel} disabled={busy}>
            {t("ui:cancel")}
          </Button>
          {step === "confirm" && (
            <Button onClick={() => setStep("words")} disabled={busy}>
              {t("keys:back")}
            </Button>
          )}
          <Button type="submit" variant="filled" disabled={!canSubmit}>
            {step === "intro"
              ? busy
                ? t("keys:generating")
                : t("keys:generate")
              : step === "words"
                ? t("keys:next")
                : busy
                  ? t("keys:changing")
                  : t("keys:change")}
          </Button>
        </>
      }
    >
      <div className="qn-stack">
        {step === "intro" && (
          <>
            <p className="qn-small">{t("keys:intro")}</p>
            <ul className="qn-small qn-muted" style={{ margin: 0, paddingLeft: 20 }}>
              <li>{t("keys:effect_words")}</li>
              <li>{t("keys:effect_devices")}</li>
              <li>{t("keys:effect_people")}</li>
            </ul>
            {pending && <Alert severity="info">{t("keys:pending")}</Alert>}
            <PasswordField label={t("password:current")} autoComplete="current-password" autoFocus value={password} onValue={setPassword} />
          </>
        )}
        {step === "words" && (
          <>
            <p className="qn-small">{t("keys:words_intro")}</p>
            <div
              data-testid="new-recovery-words"
              style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 8, padding: 16, borderRadius: 16, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)", fontSize: 14 }}
            >
              {words.map((w, i) => (
                <div style={{ display: "flex", gap: 8 }} key={i}>
                  <span style={{ color: "var(--md-sys-color-on-surface-variant)", width: 20, textAlign: "right" }}>{i + 1}</span>
                  <span>{w}</span>
                </div>
              ))}
            </div>
            <Alert severity="warning">{t("keys:words_warning")}</Alert>
            <p className="qn-small qn-muted">{t("vault:words_english")}</p>
            <Checkbox checked={saved} onChange={setSaved} label={t("keys:words_saved")} />
          </>
        )}
        {step === "confirm" && (
          <>
            <p className="qn-small">{t("keys:confirm_intro")}</p>
            <TextField
              label={t("keys:confirm_label")}
              multiline
              rows={3}
              autoFocus
              mono
              value={typed}
              onValue={setTyped}
              helperText={t("vault:words_typed", { n: count })}
              spellCheck={false}
              autoComplete="off"
            />
            <p className="qn-small qn-muted">{t("keys:confirm_after")}</p>
          </>
        )}
        {error && <Alert severity="error">{error}</Alert>}
      </div>
    </Dialog>
  );
}
