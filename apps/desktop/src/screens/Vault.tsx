// The three doors into the vault. The password and the 24 words never
// leave this device: they are handed to Rust, which derives the keys.
import { useState, type FormEvent, type ReactNode } from "react";
import { Alert, Button, Checkbox, TextField } from "../ui";
import { BrandScene, useOpening } from "../brand/BrandScene";
import icon from "../brand/icon.svg";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import { useAlive } from "../lib/alive";
import { useIdleLock } from "../lib/idle";
import { vaultLocks } from "../lib/session";
import { NewPasswordField, PasswordField, usePasswordCheck, usePasswordSubmit } from "../components/PasswordFields";
import { LanguageMenu } from "../components/LanguagePicker";
import type { AccountDeleteReport, VaultStatus } from "../lib/types";

/** The card every vault screen sits in, beside the brand's picture: the app's name, the
 * language menu, a title and a subtitle. */
function Shell({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
  const opening = useOpening();
  return (
    <div className={opening ? "qn-door qn-opening" : "qn-door"}>
      <BrandScene />
      <div className="qn-door-form">
        <div className="qn-paper qn-outline" style={{ width: "100%", maxWidth: 440, padding: 32, borderRadius: 24 }}>
          <div style={{ display: "flex", flexDirection: "row", gap: 12, alignItems: "center", marginBottom: 16 }}>
            <img src={icon} alt="" width={40} height={40} />
            <div style={{ flex: 1 }}>
              {/* i18n-ignore: the product name */}
              <p className="qn-title qn-door-name">Quark Notes</p>
            </div>
            <LanguageMenu />
          </div>
          <p className="qn-headline" style={{ marginBottom: 4 }}>
            {title}
          </p>
          <p className="qn-text qn-muted" style={{ marginBottom: 24, fontSize: 14 }}>
            {subtitle}
          </p>
          {children}
        </div>
      </div>
    </div>
  );
}

/** One thing sent to the vault: whether it is on its way, and how it failed. The error is
 * put into words at render, so it follows a change of language made on this screen. `done`
 * is not called for an answer that comes after the vault closed or the screen is gone:
 * somebody may already be typing the password. */
function useStep(send: () => Promise<void>, done: () => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const alive = useAlive();
  async function run() {
    // The close is counted before the screen changes: an answer in between still sees it.
    const locks = vaultLocks.now();
    setBusy(true);
    setError(null);
    try {
      await send();
      if (alive.current && locks === vaultLocks.now()) done();
    } catch (err) {
      if (alive.current) setError(err);
    } finally {
      if (alive.current) setBusy(false);
    }
  }
  return { busy, error, run };
}

/** How many of the 24 words are asked back. */
const WORDS_ASKED = 3;

/** `count` different places out of `total`, in order, picked at random. */
function pickPlaces(total: number, count: number): number[] {
  const places = new Set<number>();
  while (places.size < Math.min(count, total)) places.add(Math.floor(Math.random() * total));
  return [...places].sort((a, b) => a - b);
}

/** Asks some of the words just written down, by their number: a paper with a
 * missing or misread word is found now, not on the day it is needed. */
function WordsCheck({ words, onBack, onDone }: { words: string[]; onBack: () => void; onDone: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [places] = useState(() => pickPlaces(words.length, WORDS_ASKED));
  const [typed, setTyped] = useState<Record<number, string>>({});
  const [wrong, setWrong] = useState<number[]>([]);
  // The vault stops asking for the words only once it is told they were
  // checked; until then, closing the app here brings the question back.
  const { busy, error, run } = useStep(() => api.vaultCheckWords(words.join(" ")), onDone);
  const answer = (place: number) => (typed[place] ?? "").trim().toLowerCase();
  return (
    <Shell title={t("vault:check_title")} subtitle={t("vault:check_subtitle")}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          const missed = places.filter((p) => answer(p) !== words[p]);
          setWrong(missed);
          if (missed.length === 0) void run();
        }}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {places.map((p, i) => (
            <TextField
              key={p}
              mono
              autoFocus={i === 0}
              label={t("vault:check_word", { n: p + 1 })}
              value={typed[p] ?? ""}
              onValue={(v) => {
                setTyped((all) => ({ ...all, [p]: v }));
                setWrong((all) => all.filter((x) => x !== p));
              }}
              error={wrong.includes(p)}
              errorText={t("vault:check_wrong")}
              spellCheck={false}
              autoComplete="off"
            />
          ))}
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={busy || places.some((p) => !answer(p))}>
            {t("vault:open_vault")}
          </Button>
          <Button onClick={onBack} disabled={busy} style={{ alignSelf: "center" }}>
            {t("vault:check_back")}
          </Button>
        </div>
      </form>
    </Shell>
  );
}

/** Around the screens that show or ask for the words: the vault is open behind them, and may
 * close for being unused. `onLocked` then leaves them. */
function OpenBehind({ onLocked, children }: { onLocked: () => void; children: ReactNode }) {
  useIdleLock(useApi(), onLocked);
  return children;
}

/** The 24 words, shown until the person says they are on paper, then some of them asked
 * back. */
function WordsToPaper({ words, onDone }: { words: string[]; onDone: () => void }) {
  const { t } = useT();
  const [saved, setSaved] = useState(false);
  const [checking, setChecking] = useState(false);

  if (checking) return <WordsCheck words={words} onBack={() => setChecking(false)} onDone={onDone} />;

  return (
    <Shell title={t("vault:words_title")} subtitle={t("vault:words_subtitle")}>
      <div className="qn-words" style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 8, padding: 16, borderRadius: 16, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)", marginBottom: 16, fontSize: 14 }}
        data-testid="recovery-words">
        {words.map((w, i) => (
          <div style={{ display: "flex", gap: 8 }} key={i}>
            <span style={{ color: "var(--md-sys-color-on-surface-variant)", width: 20, textAlign: "right" }}>
              {i + 1}
            </span>
            <span>{w}</span>
          </div>
        ))}
      </div>
      <Alert style={{ marginBottom: 16 }} severity="warning">
        {t("vault:words_warning")}
      </Alert>
      <p className="qn-small qn-muted" style={{ marginBottom: 16 }}>
        {t("vault:words_english")}
      </p>
      <Checkbox checked={saved} onChange={setSaved} label={t("vault:words_saved")} />
      <Button
        variant="filled"
        disabled={!saved}
        style={{ width: "100%", marginTop: 16 }}
        onClick={() => setChecking(true)}
      >
        {t("vault:words_next")}
      </Button>
    </Shell>
  );
}

/** The first screen: a new vault with a password typed twice, then its 24 words shown
 * once until the person says they saved them and types some back. Can also go to linking
 * another device. */
export function CreateVault({ onDone, onLocked, onLink }: { onDone: () => void; onLocked: () => void; onLink?: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [words, setWords] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  // The error itself, put into words at render, so it follows a change of
  // language made with the picker on this same screen.
  const [error, setError] = useState<unknown>(null);

  const check = usePasswordCheck(pw);
  const mismatch = pw2.length > 0 && pw !== pw2;
  const valid = !!check?.ok && pw === pw2;

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!valid) return;
    setBusy(true);
    setError(null);
    try {
      setWords(await api.vaultCreate(pw));
      setPw("");
      setPw2("");
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
    }
  }

  if (words) {
    return (
      <OpenBehind onLocked={onLocked}>
        <WordsToPaper words={words} onDone={onDone} />
      </OpenBehind>
    );
  }

  return (
    <Shell title={t("vault:create_title")} subtitle={t("vault:create_subtitle")}>
      <form onSubmit={submit}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <NewPasswordField autoFocus value={pw} onChange={setPw} check={check} />
          <PasswordField label={t("vault:repeat_password")} autoComplete="new-password" value={pw2} onValue={setPw2} error={mismatch} helperText={mismatch ? t("password:mismatch") : " "} />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={!valid || busy}>
            {busy ? t("vault:creating") : t("vault:create")}
          </Button>
          {onLink && (
            <Button onClick={onLink} style={{ alignSelf: "center" }}>
              {t("vault:have_device")}
            </Button>
          )}
        </div>
      </form>
    </Shell>
  );
}

/** After an unlock, when the vault was closed before the 24 words were typed back. They are
 * not kept, so they cannot be shown again: either the paper is proved right, all 24 of
 * them, or the vault gets new ones. */
export function WordsLeft({ onDone, onLocked }: { onDone: () => void; onLocked: () => void }) {
  const [replacing, setReplacing] = useState(false);
  const [words, setWords] = useState<string[] | null>(null);
  return (
    <OpenBehind onLocked={onLocked}>
      {words ? (
        <WordsToPaper words={words} onDone={onDone} />
      ) : replacing ? (
        <NewWords onWords={setWords} onBack={() => setReplacing(false)} />
      ) : (
        <WordsFromPaper onDone={onDone} onReplace={() => setReplacing(true)} />
      )}
    </OpenBehind>
  );
}

/** All 24 words typed from the paper, or a way to get new ones. */
function WordsFromPaper({ onDone, onReplace }: { onDone: () => void; onReplace: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [phrase, setPhrase] = useState("");
  const count = countWords(phrase);
  const { busy, error, run } = useStep(() => api.vaultCheckWords(phrase.trim().toLowerCase()), onDone);
  return (
    <Shell title={t("vault:left_title")} subtitle={t("vault:left_subtitle")}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void run();
        }}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <PhraseField value={phrase} onValue={setPhrase} autoFocus />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={count !== 24 || busy}>
            {t("vault:open_vault")}
          </Button>
          <Button onClick={onReplace} disabled={busy} style={{ alignSelf: "center" }}>
            {t("vault:left_no_paper")}
          </Button>
        </div>
      </form>
    </Shell>
  );
}

/** Asks for the password and gets new 24 words for the vault. */
function NewWords({ onWords, onBack }: { onWords: (words: string[]) => void; onBack: () => void }) {
  const api = useApi();
  const { t } = useT();
  const { pw, setPw, busy, error, submit } = usePasswordSubmit(async (password) => {
    onWords(await api.vaultReplaceUncheckedWords(password));
  });
  return (
    <Shell title={t("vault:new_words_title")} subtitle={t("vault:new_words_subtitle")}>
      <form onSubmit={submit}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <PasswordField label={t("password:label")} autoComplete="current-password" autoFocus value={pw} onValue={setPw} />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={!pw || busy}>
            {busy ? t("vault:creating") : t("vault:new_words_get")}
          </Button>
          <Button onClick={onBack} disabled={busy} style={{ alignSelf: "center" }}>
            {t("vault:back")}
          </Button>
        </div>
      </form>
    </Shell>
  );
}

/** Opens the vault with its password, with a way to "Esqueci a senha". `onDone` hears
 * whether the vault still asks for its 24 words. */
export function Unlock({ onDone, onRecover, notice = null }: { onDone: (status: VaultStatus) => void; onRecover: () => void; notice?: string | null }) {
  const api = useApi();
  const { t } = useT();
  // A refusal stays under the box, in the language picked on this same
  // screen; once the vault opens, `onDone` moves on to the notes.
  const { pw, setPw, busy, error, submit } = usePasswordSubmit(async (password) => {
    await api.vaultUnlock(password);
    onDone(await api.vaultStatus());
  });

  return (
    <Shell title={t("vault:unlock_title")} subtitle={t("vault:unlock_subtitle")}>
      <form onSubmit={submit}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {notice && <Alert severity="info">{notice}</Alert>}
          <PasswordField label={t("password:label")} autoComplete="current-password" autoFocus value={pw} onValue={setPw} />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={!pw || busy}>
            {busy ? t("vault:unlocking") : t("vault:unlock")}
          </Button>
          <Button onClick={onRecover} style={{ alignSelf: "center" }}>
            {t("vault:forgot")}
          </Button>
        </div>
      </form>
    </Shell>
  );
}

/** How many words were typed so far. */
const countWords = (phrase: string) => phrase.trim().split(/\s+/).filter(Boolean).length;

/** The box for all 24 words, counting them. */
function PhraseField({ label, value, onValue, autoFocus }: { label?: string; value: string; onValue: (v: string) => void; autoFocus?: boolean }) {
  const { t } = useT();
  return (
    <TextField
      label={label ?? t("vault:words_label")}
      multiline
      rows={3}
      autoFocus={autoFocus}
      mono
      value={value}
      onValue={onValue}
      helperText={t("vault:words_typed", { n: countWords(value) })}
      spellCheck={false}
      autoComplete="off"
    />
  );
}

/**
 * The 24 words and the new password that "Recuperar" and "Vincular" both
 * ask for, and the submit that hands them to `send` (the words trimmed and
 * in lower case). Both fields are emptied once it goes through.
 */
function usePhraseForm(send: (phrase: string, pw: string) => Promise<void>, onDone: () => void) {
  const [phrase, setPhrase] = useState("");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  // The error itself, put into words at render, so it follows a change of
  // language made with the picker on this same screen.
  const [error, setError] = useState<unknown>(null);
  const count = countWords(phrase);
  const check = usePasswordCheck(pw);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await send(phrase.trim().toLowerCase(), pw);
      setPhrase("");
      setPw("");
      onDone();
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
    }
  }

  return { phrase, setPhrase, pw, setPw, busy, error, count, check, submit };
}

/** "Recuperar o cofre", reached from "Esqueci a senha": the 24 recovery words open the vault with a new password. */
export function Recover({ onDone, onCancel }: { onDone: () => void; onCancel: () => void }) {
  const api = useApi();
  const { t } = useT();
  const { phrase, setPhrase, pw, setPw, busy, error, count, check, submit } = usePhraseForm(
    (words, password) => api.vaultRecover(words, password),
    onDone,
  );

  return (
    <Shell title={t("vault:recover_title")} subtitle={t("vault:recover_subtitle")}>
      <form onSubmit={submit}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <PhraseField value={phrase} onValue={setPhrase} autoFocus />
          <NewPasswordField label={t("password:new_password")} value={pw} onChange={setPw} check={check} />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={count !== 24 || !check?.ok || busy}>
            {busy ? t("vault:recovering") : t("vault:recover")}
          </Button>
          <Button onClick={onCancel}>{t("vault:back")}</Button>
        </div>
      </form>
    </Shell>
  );
}

/** Sets this computer up as another device of an existing account, with the sync server's
 * address, the 24 words and a password for this device. */
export function LinkDevice({ onDone, onCancel }: { onDone: () => void; onCancel: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [server, setServer] = useState("");
  const { phrase, setPhrase, pw, setPw, busy, error, count, check, submit } = usePhraseForm(
    (words, password) => api.vaultLink(server.trim(), words, password),
    onDone,
  );
  const serverOk = /^wss?:\/\/\S+$/.test(server.trim());

  return (
    <Shell
      title={t("vault:link_title")}
      subtitle={t("vault:link_subtitle")}
    >
      <form onSubmit={submit}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <TextField
            label={t("vault:server")}
            placeholder={t("vault:server_placeholder")}
            autoFocus
            value={server}
            onValue={setServer}
          />
          <PhraseField label={t("vault:link_words")} value={phrase} onValue={setPhrase} />
          <NewPasswordField
            label={t("vault:link_password")}
            value={pw}
            onChange={setPw}
            check={check}
            help={t("vault:link_help")}
          />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={!serverOk || count !== 24 || !check?.ok || busy}>
            {busy ? t("vault:linking") : t("vault:link")}
          </Button>
          {/* The link may still succeed: leaving would let it open a vault over another choice. */}
          <Button onClick={onCancel} disabled={busy}>{t("vault:back")}</Button>
        </div>
      </form>
    </Shell>
  );
}

/**
 * The screen after "Apagar a conta" (phase 20, 8d2b): what the server and
 * this computer deleted, what is left, and the receipt, saved in Downloads
 * or shown here to copy when it could not be. `onDone` goes on to the
 * first screen (a new vault or linking).
 */
export function AccountDeleted({ report, onDone }: { report: AccountDeleteReport; onDone: () => void }) {
  const { t } = useT();
  const [copied, setCopied] = useState<boolean | null>(null);
  const server = report.onServer;
  const copy = () =>
    navigator.clipboard.writeText(report.receiptText).then(
      () => setCopied(true),
      () => setCopied(false),
    );
  return (
    <Shell title={t("vault:deleted_title")} subtitle={t("vault:deleted_subtitle")}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <Alert severity="success">
          {server.state === "deleted"
            ? t("vault:deleted_server", { notes: server.notes, devices: server.devices, invites: server.invites })
            : t(`vault:deleted_server_${server.state}`)}
        </Alert>
        {report.erased.kept.length > 0 ? (
          // The vault's own files are still there: it may still open.
          <Alert severity="error">{t("vault:deleted_kept", { files: report.erased.kept.join(", ") })}</Alert>
        ) : (
          <p className="qn-text" style={{ margin: 0, fontSize: 14 }}>{t("vault:deleted_device")}</p>
        )}
        {report.erased.left.length > 0 && <Alert severity="warning">{t("vault:deleted_left", { files: report.erased.left.join(", ") })}</Alert>}
        {report.receipt ? (
          <p className="qn-text" style={{ margin: 0, fontSize: 14, overflowWrap: "anywhere" }}>{t("vault:deleted_receipt", { path: report.receipt })}</p>
        ) : (
          <Alert severity="warning">
            {t("vault:deleted_receipt_unsaved", { why: report.receiptError ? errorText(report.receiptError) : "" })}
          </Alert>
        )}
        <pre className="qn-caption" style={{ margin: 0, maxHeight: 160, overflow: "auto", padding: 8, borderRadius: 8, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {report.receiptText}
        </pre>
        <Button onClick={copy} style={{ alignSelf: "flex-start" }}>
          {copied ? t("vault:deleted_copied") : t("vault:deleted_copy")}
        </Button>
        {copied === false && <Alert severity="error">{t("vault:deleted_copy_failed")}</Alert>}
        <p className="qn-caption qn-muted" style={{ margin: 0 }}>{t("vault:deleted_stays")}</p>
        <Button variant="filled" onClick={onDone}>
          {t("vault:deleted_continue")}
        </Button>
      </div>
    </Shell>
  );
}
