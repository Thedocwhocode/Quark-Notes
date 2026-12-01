// "Voz": where the Whisper model is chosen, downloaded and removed, and the
// spoken language set. The model runs on this computer; each file is checked
// against a pinned checksum before use, and no sound ever leaves the machine.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Icon, Progress, Select } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { hasKey, modelSlug, showMessage, useT } from "../i18n";
import type { VoiceLanguage, VoiceModel, VoiceStatus } from "../lib/types";
import { megabytes } from "./SemanticDialog";

/** The spoken languages, in the order the picker shows them. */
const LANGUAGES: VoiceLanguage[] = ["pt", "en", "es", "zh", "auto"];

function ModelRow({
  model,
  status,
  onAct,
}: {
  model: VoiceModel;
  status: VoiceStatus;
  onAct: (p: Promise<void>) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  // The model's words in this language; Rust's Portuguese when a new model has none yet.
  const slug = modelSlug(model.id);
  const label = hasKey(`voice:model_${slug}_label`) ? t(`voice:model_${slug}_label`) : model.label;
  const note = hasKey(`voice:model_${slug}_note`) ? t(`voice:model_${slug}_note`) : model.note;
  const inUse = status.chosen === model.id;
  const downloading = status.downloading?.[0] === model.id ? status.downloading : null;
  const busy = !!status.downloading || status.recording;
  return (
    <div style={{ border: `1px solid ${inUse ? "var(--md-sys-color-primary)" : "var(--md-sys-color-outline-variant)"}`, borderRadius: 24, paddingLeft: 16, paddingRight: 16, paddingTop: 12, paddingBottom: 12, background: inUse ? "color-mix(in srgb, var(--md-sys-color-on-surface) 8%, transparent)" : "transparent" }}
      role="group"
      aria-label={label}>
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
            {note} · {megabytes(model.bytes, locale)}
          </p>
        </div>
        {!model.installed && !downloading && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.voiceDownload(model.id))}>
            {t("voice:download")}
          </Button>
        )}
        {model.installed && (!inUse || (!status.ready && !status.loading)) && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.voiceChoose(model.id))}>
            {t("voice:use")}
          </Button>
        )}
        {model.installed && (
          <Button tone="error" disabled={busy} onClick={() => onAct(api.voiceRemove(model.id))}>
            {t("voice:delete")}
          </Button>
        )}
      </div>
      {downloading && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 8 }}>
          <p className="qn-text" style={{ fontSize: 13 }}>
            {t("voice:downloading", { done: megabytes(downloading[1], locale), total: megabytes(downloading[2], locale) })}
          </p>
          <Progress value={downloading[2] ? downloading[1] / downloading[2] : 0} aria-label={t("voice:download_label", { model: label })} />
        </div>
      )}
    </div>
  );
}

export function VoiceDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const api = useApi();
  const { t, locale } = useT();
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);

  // Only the newest request may update the dialog; an older one that
  // answers late would show a state that has already passed.
  const latest = useRef(0);
  const refresh = useCallback(() => {
    const request = ++latest.current;
    api.voiceStatus().then(
      (st) => {
        if (request !== latest.current) return;
        setStatus(st);
        setStatusError(null);
      },
      (e) => {
        if (request === latest.current) setStatusError(errorText(e));
      },
    );
  }, [api]);

  useEffect(() => {
    if (!open) return;
    refresh();
    const timer = setInterval(refresh, 1000);
    return () => clearInterval(timer);
  }, [open, refresh]);

  const act = (p: Promise<void>) =>
    p.then(
      () => {
        setActionError(null);
        refresh();
      },
      (e) => setActionError(errorText(e)),
    );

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
          {error && <Alert severity="error">{showMessage(error, locale)}</Alert>}
        </div>
    </Dialog>
  );
}
