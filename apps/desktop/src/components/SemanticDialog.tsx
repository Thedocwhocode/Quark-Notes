// "Busca por sentido": finds notes by what they mean, not only by the
// words typed. The model runs on this computer; it is downloaded once,
// checked against pinned checksums, and the vectors it makes are stored
// inside the encrypted vault. Nothing leaves the computer.
import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Dialog, DialogActions, DialogContent, DialogTitle, FormControlLabel, LinearProgress, Stack, Switch, Typography } from "@mui/material";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { SemanticStatus } from "../lib/types";

export function megabytes(bytes: number): string {
  return `${Math.round(bytes / 1_000_000).toLocaleString("pt-BR")} MB`;
}

export function SemanticDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const api = useApi();
  const [status, setStatus] = useState<SemanticStatus | null>(null);
  // A failed button press stays until a later press works; a failed status
  // read clears as soon as one works.
  const [actionError, setActionError] = useState<string | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);

  const refresh = useCallback(() => {
    api.semanticStatus().then(
      (st) => {
        setStatus(st);
        setStatusError(null);
      },
      (e) => setStatusError(errorText(e)),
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
  const downloading = s?.downloading;
  const indexing = s?.ready && s.total > 0 && s.indexed < s.total;

  return (
    <Dialog open={open} onClose={onClose} maxWidth="xs" fullWidth>
      <DialogTitle>Busca por sentido</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <Typography color="text.secondary" sx={{ fontSize: 14 }}>
            Encontra notas pelo que elas querem dizer: "hipertensão" acha a nota que fala em
            "pressão alta". O modelo roda neste computador e o que ele gera fica dentro do cofre
            cifrado. Nada sai daqui.
          </Typography>
          {s && !s.installed && !downloading && (
            <Typography sx={{ fontSize: 14 }}>
              Precisa baixar o modelo uma vez ({megabytes(s.download_bytes)}). Cada arquivo é
              conferido antes de ser usado.
            </Typography>
          )}
          {downloading && (
            <Stack spacing={0.5}>
              <Typography sx={{ fontSize: 14 }}>
                Baixando: {megabytes(downloading[0])} de {megabytes(downloading[1])}
              </Typography>
              <LinearProgress variant="determinate" value={downloading[1] ? (100 * downloading[0]) / downloading[1] : 0} />
            </Stack>
          )}
          {s?.installed && (
            <FormControlLabel
              control={<Switch checked={s.enabled} onChange={(e) => act(api.semanticEnable(e.target.checked))} />}
              label="Usar na barra de busca"
            />
          )}
          {s?.loading && <Typography sx={{ fontSize: 14 }}>Carregando o modelo…</Typography>}
          {indexing && (
            <Stack spacing={0.5}>
              <Typography sx={{ fontSize: 14 }}>
                Preparando as notas: {s.indexed} de {s.total}. Dá para continuar usando o app.
              </Typography>
              <LinearProgress variant="determinate" value={(100 * s.indexed) / s.total} />
            </Stack>
          )}
          {s?.ready && !indexing && <Typography sx={{ fontSize: 14 }}>Pronto: {s.indexed} notas preparadas.</Typography>}
          {(actionError ?? statusError ?? s?.error) && (
            <Alert severity="error">{actionError ?? statusError ?? s?.error}</Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        {s?.installed && (
          <Button color="error" onClick={() => act(api.semanticRemove())} disabled={!!downloading}>
            Apagar o modelo
          </Button>
        )}
        <Button onClick={onClose}>Fechar</Button>
        {s && !s.installed && (
          <Button variant="contained" onClick={() => act(api.semanticDownload())} disabled={!!downloading}>
            {downloading ? "Baixando…" : "Baixar modelo"}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
