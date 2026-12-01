// "Voz": where the Whisper model is chosen, downloaded and removed, and the
// spoken language set. The model runs on this computer; each file is checked
// against a pinned checksum before use, and no sound ever leaves the machine.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Icon, Progress, Select } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { VoiceLanguage, VoiceModel, VoiceStatus } from "../lib/types";
import { megabytes } from "./SemanticDialog";

export const LANGUAGE_LABELS: Record<VoiceLanguage, string> = {
  pt: "Português",
  en: "Inglês",
  es: "Espanhol",
  zh: "Chinês",
  auto: "Detectar sozinho",
};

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
  const inUse = status.chosen === model.id;
  const downloading = status.downloading?.[0] === model.id ? status.downloading : null;
  const busy = !!status.downloading || status.recording;
  return (
    <div style={{ border: `1px solid ${inUse ? "var(--md-sys-color-primary)" : "var(--md-sys-color-outline-variant)"}`, borderRadius: 24, paddingLeft: 16, paddingRight: 16, paddingTop: 12, paddingBottom: 12, background: inUse ? "color-mix(in srgb, var(--md-sys-color-on-surface) 8%, transparent)" : "transparent" }}
      role="group"
      aria-label={model.label}>
      <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "center" }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <p className="qn-text" style={{ fontWeight: 650 }}>
            {model.label}
            {inUse && (
              <span role="img" aria-label="em uso" style={{ display: "inline-flex", marginLeft: 6, verticalAlign: "-3px", color: "var(--md-sys-color-primary)" }}>
                <Icon name="check_circle" size={16} />
              </span>
            )}
          </p>
          <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
            {model.note} · {megabytes(model.bytes)}
          </p>
        </div>
        {!model.installed && !downloading && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.voiceDownload(model.id))}>
            Baixar
          </Button>
        )}
        {model.installed && (!inUse || (!status.ready && !status.loading)) && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.voiceChoose(model.id))}>
            Usar
          </Button>
        )}
        {model.installed && (
          <Button tone="error" disabled={busy} onClick={() => onAct(api.voiceRemove(model.id))}>
            Apagar
          </Button>
        )}
      </div>
      {downloading && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 8 }}>
          <p className="qn-text" style={{ fontSize: 13 }}>
            Baixando: {megabytes(downloading[1])} de {megabytes(downloading[2])}
          </p>
          <Progress value={downloading[2] ? downloading[1] / downloading[2] : 0} aria-label={`Download do modelo ${model.label}`} />
        </div>
      )}
    </div>
  );
}

export function VoiceDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const api = useApi();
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
    const t = setInterval(refresh, 1000);
    return () => clearInterval(t);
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
    <Dialog open={open} onClose={onClose} size="sm" title="Voz" actions={<Button onClick={onClose}>Fechar</Button>}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16, paddingTop: 8 }}>
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            Dite notas pelo microfone ou transcreva um arquivo de áudio. O Whisper roda neste
            computador: o som não sai daqui e não é gravado em lugar nenhum.
          </p>
          {s && !s.chosen && !s.downloading && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              Escolha um modelo para baixar uma vez. O equilibrado serve para quase todo mundo.
            </p>
          )}
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {s?.models.map((m) => <ModelRow key={m.id} model={m} status={s} onAct={act} />)}
          </div>
          {s && (
            <Select<VoiceLanguage>
              label="Idioma da fala"
              value={s.language}
              style={{ maxWidth: 260 }}
              options={(Object.keys(LANGUAGE_LABELS) as VoiceLanguage[]).map((l) => ({ value: l, label: LANGUAGE_LABELS[l] }))}
              onChange={(l) => act(api.voiceLanguage(l))}
            />
          )}
          {s?.loading && <p className="qn-text" style={{ fontSize: 14 }}>Carregando o modelo…</p>}
          {s?.ready && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              Pronto. Use o microfone na barra da nota para ditar.
              {!s.microphone && " Esta versão do app não tem acesso ao microfone; dá para transcrever arquivos."}
            </p>
          )}
          {error && <Alert severity="error">{error}</Alert>}
        </div>
    </Dialog>
  );
}
