// "Voz": where the Whisper model is chosen, downloaded and removed, and the
// spoken language set. The model runs on this computer; each file is checked
// against a pinned checksum before use, and no sound ever leaves the machine.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Box, Stack, Typography } from "@mui/material";
import { Button, Dialog, Icon, Progress, Select } from "../ui";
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
    <Box
      role="group"
      aria-label={model.label}
      sx={{
        border: 1,
        borderColor: inUse ? "primary.main" : "divider",
        borderRadius: 3,
        px: 2,
        py: 1.5,
        bgcolor: inUse ? "action.selected" : "transparent",
      }}
    >
      <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontWeight: 650 }}>
            {model.label}
            {inUse && (
              <span role="img" aria-label="em uso" style={{ display: "inline-flex", marginLeft: 6, verticalAlign: "-3px", color: "var(--md-sys-color-primary)" }}>
                <Icon name="check_circle" size={16} />
              </span>
            )}
          </Typography>
          <Typography color="text.secondary" sx={{ fontSize: 13 }}>
            {model.note} · {megabytes(model.bytes)}
          </Typography>
        </Box>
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
      </Stack>
      {downloading && (
        <Stack spacing={0.5} sx={{ mt: 1 }}>
          <Typography sx={{ fontSize: 13 }}>
            Baixando: {megabytes(downloading[1])} de {megabytes(downloading[2])}
          </Typography>
          <Progress value={downloading[2] ? downloading[1] / downloading[2] : 0} aria-label={`Download do modelo ${model.label}`} />
        </Stack>
      )}
    </Box>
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
        <Stack spacing={2} sx={{ pt: 1 }}>
          <Typography color="text.secondary" sx={{ fontSize: 14 }}>
            Dite notas pelo microfone ou transcreva um arquivo de áudio. O Whisper roda neste
            computador: o som não sai daqui e não é gravado em lugar nenhum.
          </Typography>
          {s && !s.chosen && !s.downloading && (
            <Typography sx={{ fontSize: 14 }}>
              Escolha um modelo para baixar uma vez. O equilibrado serve para quase todo mundo.
            </Typography>
          )}
          <Stack spacing={1}>
            {s?.models.map((m) => <ModelRow key={m.id} model={m} status={s} onAct={act} />)}
          </Stack>
          {s && (
            <Select<VoiceLanguage>
              label="Idioma da fala"
              value={s.language}
              style={{ maxWidth: 260 }}
              options={(Object.keys(LANGUAGE_LABELS) as VoiceLanguage[]).map((l) => ({ value: l, label: LANGUAGE_LABELS[l] }))}
              onChange={(l) => act(api.voiceLanguage(l))}
            />
          )}
          {s?.loading && <Typography sx={{ fontSize: 14 }}>Carregando o modelo…</Typography>}
          {s?.ready && (
            <Typography sx={{ fontSize: 14 }}>
              Pronto. Use o microfone na barra da nota para ditar.
              {!s.microphone && " Esta versão do app não tem acesso ao microfone; dá para transcrever arquivos."}
            </Typography>
          )}
          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
    </Dialog>
  );
}
