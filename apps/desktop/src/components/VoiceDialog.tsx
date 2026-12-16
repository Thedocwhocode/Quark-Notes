// "Voz": where the Whisper model is chosen, downloaded and removed, the
// spoken language set, and the voice separator of meetings downloaded.
// The models run on this computer; each file is checked against a pinned
// checksum before use, and no sound ever leaves the machine.
import { useRef, useState } from "react";
import { Alert, Button, Dialog, Icon, Select, Switch } from "../ui";
import { useApi } from "../lib/context";
import { usePolledStatus } from "../lib/polledStatus";
import { hasKey, modelSlug, showMessage, useT } from "../i18n";
import { VOICES_ID, type VoiceLanguage, type VoiceModel, type VoiceShortcut, type VoiceStatus } from "../lib/types";
import { captureKeys, keysLabel } from "../lib/shortcutKeys";
import { megabytes } from "./SemanticDialog";
import { DownloadProgress, ModelFrame } from "./modelRows";

/** The spoken languages, in the order the picker shows them. */
const LANGUAGES: VoiceLanguage[] = ["pt", "en", "es", "zh", "auto"];

/** What one row of "Voz" shows: a model's name, note and size, its buttons, and the bar of its download. */
interface ModelLineProps {
  label: string;
  note: string;
  bytes: number;
  installed: boolean;
  inUse: boolean;
  /** The download of this model under way: [id, bytes done, bytes total]. */
  downloading: [string, number, number] | null;
  /** Another download or a dictation is under way: the buttons wait. */
  busy: boolean;
  onDownload: () => void;
  /** Shows "Usar" when given. */
  onUse?: () => void;
  onDelete: () => void;
}

/**
 * One row of "Voz", shared by the Whisper models and the voice separator:
 * "Baixar" until the file is on disk, then "Apagar" (and "Usar" when the
 * row has one), and the progress while it downloads.
 */
function ModelLine({ label, note, bytes, installed, inUse, downloading, busy, onDownload, onUse, onDelete }: ModelLineProps) {
  const { t, locale } = useT();
  return (
    <ModelFrame label={label} inUse={inUse}>
      <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "center" }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <p className="qn-text" style={{ fontWeight: 650 }}>
            {label}
            {inUse && (
              <span role="img" aria-label={t("voice:in_use")} style={{ display: "inline-flex", marginLeft: 6, verticalAlign: "-3px", color: "var(--md-sys-color-primary)" }}>
                <Icon name="check_circle" size={16} />
              </span>
            )}
          </p>
          <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
            {note} · {megabytes(bytes, locale)}
          </p>
        </div>
        {!installed && !downloading && (
          <Button variant="outlined" disabled={busy} onClick={onDownload}>
            {t("voice:download")}
          </Button>
        )}
        {installed && onUse && (
          <Button variant="outlined" disabled={busy} onClick={onUse}>
            {t("voice:use")}
          </Button>
        )}
        {installed && (
          <Button tone="error" disabled={busy} onClick={onDelete}>
            {t("voice:delete")}
          </Button>
        )}
      </div>
      {downloading && (
        <DownloadProgress
          done={downloading[1]}
          total={downloading[2]}
          text={t("voice:downloading", { done: megabytes(downloading[1], locale), total: megabytes(downloading[2], locale) })}
          label={t("voice:download_label", { model: label })}
        />
      )}
    </ModelFrame>
  );
}

/** One Whisper model in the list, with its buttons to download, use or delete it. */
function ModelRow({ model, status, onAct }: { model: VoiceModel; status: VoiceStatus; onAct: (p: Promise<void>) => void }) {
  const api = useApi();
  const { t } = useT();
  // The model's words in this language; Rust's Portuguese when a new model has none yet.
  const slug = modelSlug(model.id);
  const label = hasKey(`voice:model_${slug}_label`) ? t(`voice:model_${slug}_label`) : model.label;
  const note = hasKey(`voice:model_${slug}_note`) ? t(`voice:model_${slug}_note`) : model.note;
  const inUse = status.chosen === model.id;
  // "Usar" for another model, or to load the chosen one again after its load failed.
  const usable = !inUse || (!status.ready && !status.loading);
  return (
    <ModelLine
      label={label}
      note={note}
      bytes={model.bytes}
      installed={model.installed}
      inUse={inUse}
      downloading={status.downloading?.[0] === model.id ? status.downloading : null}
      busy={!!status.downloading || status.recording}
      onDownload={() => onAct(api.voiceDownload(model.id))}
      onUse={usable ? () => onAct(api.voiceChoose(model.id)) : undefined}
      onDelete={() => onAct(api.voiceRemove(model.id))}
    />
  );
}

/** The voice separator of meetings (phase 20, deliverable 6b): one model,
 * downloaded or deleted here, that tells apart the voices of a meeting's
 * computer sound. It needs no choosing; once on disk, meetings use it. */
function VoicesRow({ status, onAct }: { status: VoiceStatus; onAct: (p: Promise<void>) => void }) {
  const api = useApi();
  const { t } = useT();
  return (
    <ModelLine
      label={t("voice:voices_label")}
      note={t("voice:voices_note")}
      bytes={status.voices.bytes}
      installed={status.voices.installed}
      inUse={status.voices.installed}
      downloading={status.downloading?.[0] === VOICES_ID ? status.downloading : null}
      busy={!!status.downloading}
      onDownload={() => onAct(api.voicesDownload())}
      onDelete={() => onAct(api.voicesRemove())}
    />
  );
}

/** The dictation shortcut (phase 20, deliverable 4): off until turned on
 * here. On, its keys start dictation from any app and stop it on the next
 * press. The keys are picked by pressing them in the field; Escape leaves
 * them as they were. Escape and a chosen combination put the focus back on
 * "Mudar teclas", so the keyboard does not fall to the top of the dialog;
 * clicking elsewhere leaves the focus where the click put it. */
function ShortcutSection({ shortcut, onAct }: { shortcut: VoiceShortcut; onAct: (p: Promise<void>) => void }) {
  const api = useApi();
  const { t } = useT();
  const [picking, setPicking] = useState(false);
  const [hint, setHint] = useState<string | null>(null);
  const change = useRef<HTMLElement | null>(null);
  /** Closes the key field; `refocus` returns the focus to the button that opened it. */
  const close = (refocus: boolean) => {
    setPicking(false);
    setHint(null);
    if (refocus) change.current?.focus();
  };
  const save = (on: boolean, keys: string) => onAct(api.voiceShortcut(on, keys).then(() => undefined));
  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
      close(true);
      return;
    }
    const got = captureKeys(e);
    if (got.kind === "waiting") return;
    if (got.kind === "refused") {
      setHint(got.reason === "key" ? t("voice:shortcut_bad_key") : t("voice:shortcut_needs_modifier"));
      return;
    }
    close(true);
    save(shortcut.on, got.keys);
  };
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <Switch checked={shortcut.on} label={t("voice:shortcut_switch")} onChange={(on) => save(on, shortcut.keys)} />
      <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "center" }}>
        <p className="qn-text" style={{ fontSize: 14, flex: 1 }}>
          {t("voice:shortcut_keys", { keys: keysLabel(shortcut.keys) })}
        </p>
        <Button variant="outlined" ref={change} onClick={() => setPicking(true)}>
          {t("voice:shortcut_change")}
        </Button>
      </div>
      {picking && (
        <div
          role="textbox"
          tabIndex={0}
          aria-label={t("voice:shortcut_press")}
          ref={(el) => el?.focus()}
          onKeyDown={onKeyDown}
          onBlur={() => close(false)}
          className="qn-text"
          style={{ fontSize: 14, padding: "8px 12px", borderRadius: 8, border: "2px solid var(--md-sys-color-primary)" }}
        >
          {t("voice:shortcut_press")}
        </div>
      )}
      {hint && <Alert severity="warning">{hint}</Alert>}
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
        {t("voice:shortcut_where")}
      </p>
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
        {t("voice:shortcut_clipboard")}
      </p>
      {shortcut.listening && (
        <p className="qn-text" style={{ fontSize: 14 }}>
          {t("voice:shortcut_listening")}
        </p>
      )}
    </div>
  );
}

/** "Voz": chooses, downloads and removes the Whisper model and sets the spoken language. */
export function VoiceDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const api = useApi();
  const { t, locale } = useT();
  const { status, statusError, actionError, act } = usePolledStatus<VoiceStatus>(open, () => api.voiceStatus());

  const s = status;
  const error = actionError ?? statusError ?? s?.error;

  return (
    <Dialog open={open} onClose={onClose} size="sm" title={t("voice:title")} actions={<Button onClick={onClose}>{t("voice:close")}</Button>}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16, paddingTop: 8 }}>
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            {t("voice:intro")}
          </p>
          {s && !s.chosen && !s.downloading && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              {t("voice:choose_model")}
            </p>
          )}
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {s?.models.map((m) => <ModelRow key={m.id} model={m} status={s} onAct={act} />)}
          </div>
          {s && (
            <Select<VoiceLanguage>
              label={t("voice:language_label")}
              value={s.language}
              style={{ maxWidth: 260 }}
              options={LANGUAGES.map((l) => ({ value: l, label: t(`voice:language_${l}`) }))}
              onChange={(l) => act(api.voiceLanguage(l))}
            />
          )}
          {s?.loading && <p className="qn-text" style={{ fontSize: 14 }}>{t("voice:loading")}</p>}
          {s?.ready && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              {s.microphone ? t("voice:ready") : t("voice:ready_no_mic")}
            </p>
          )}
          {s && <ShortcutSection shortcut={s.shortcut} onAct={act} />}
          {s && <VoicesRow status={s} onAct={act} />}
          {s?.shortcut.error && <Alert severity="warning">{showMessage(s.shortcut.error, locale)}</Alert>}
          {error && <Alert severity="error">{showMessage(error, locale)}</Alert>}
        </div>
    </Dialog>
  );
}
