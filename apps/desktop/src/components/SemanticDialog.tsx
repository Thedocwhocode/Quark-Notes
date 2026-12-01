// "Busca por sentido": finds notes by what they mean, not only by the
// words typed. The model runs on this computer; it is downloaded once,
// checked against pinned checksums, and the vectors it makes are stored
// inside the encrypted vault. Nothing leaves the computer.
import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Dialog, Progress, Switch } from "../ui";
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
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title="Busca por sentido"
      actions={
        <>
          {s?.installed && (
            <Button tone="error" onClick={() => act(api.semanticRemove())} disabled={!!downloading}>
              Apagar o modelo
            </Button>
          )}
          <Button onClick={onClose}>Fechar</Button>
          {s && !s.installed && (
            <Button variant="filled" onClick={() => act(api.semanticDownload())} disabled={!!downloading}>
              {downloading ? "Baixando…" : "Baixar modelo"}
            </Button>
          )}
        </>
      }
    >
        <div style={{ display: "flex", flexDirection: "column", gap: 16, paddingTop: 8 }}>
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            Encontra notas pelo que elas querem dizer: "hipertensão" acha a nota que fala em
            "pressão alta". O modelo roda neste computador e o que ele gera fica dentro do cofre
            cifrado. Nada sai daqui.
          </p>
          {s && !s.installed && !downloading && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              Precisa baixar o modelo uma vez ({megabytes(s.download_bytes)}). Cada arquivo é
              conferido antes de ser usado.
            </p>
          )}
          {downloading && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <p className="qn-text" style={{ fontSize: 14 }}>
                Baixando: {megabytes(downloading[0])} de {megabytes(downloading[1])}
              </p>
              <Progress aria-label="Download do modelo" value={downloading[1] ? downloading[0] / downloading[1] : 0} />
            </div>
          )}
          {s?.installed && (
            <Switch checked={s.enabled} onChange={(on) => act(api.semanticEnable(on))} label="Usar na barra de busca" />
          )}
          {s?.loading && <p className="qn-text" style={{ fontSize: 14 }}>Carregando o modelo…</p>}
          {indexing && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <p className="qn-text" style={{ fontSize: 14 }}>
                Preparando as notas: {s.indexed} de {s.total}. Dá para continuar usando o app.
              </p>
              <Progress aria-label="Notas preparadas" value={s.indexed / s.total} />
            </div>
          )}
          {s?.ready && !indexing && <p className="qn-text" style={{ fontSize: 14 }}>Pronto: {s.indexed} notas preparadas.</p>}
          {(actionError ?? statusError ?? s?.error) && (
            <Alert severity="error">{actionError ?? statusError ?? s?.error}</Alert>
          )}
        </div>
    </Dialog>
  );
}
