// "Busca por sentido": finds notes by what they mean, not only by the
// words typed. The model runs on this computer; it is downloaded once,
// checked against pinned checksums, and the vectors it makes are stored
// inside the encrypted vault. Nothing leaves the computer.
//
// Two models can do it (phase 20, deliverable 2b): EmbeddingGemma 2, the
// default where the app's local server runs, and e5-small, which runs
// inside the app anywhere. Picking one already on disk switches at once;
// picking one that is not shows its size and the download button.
import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Dialog, Progress, Segmented, Switch } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { getLocale, useT, showMessage } from "../i18n";
import type { SemanticModel, SemanticStatus } from "../lib/types";

/** A byte count as whole megabytes (of 1,000,000 bytes), written for `locale`. */
export function megabytes(bytes: number, locale: string = getLocale()): string {
  return `${Math.round(bytes / 1_000_000).toLocaleString(locale)} MB`;
}

/** "Busca por sentido": downloads, switches on or off and removes the local search model,
 * and shows how far indexing has got. */
export function SemanticDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const api = useApi();
  const { t, locale } = useT();
  const [status, setStatus] = useState<SemanticStatus | null>(null);
  // A failed button press stays until a later press works; a failed status
  // read clears as soon as one works.
  const [actionError, setActionError] = useState<string | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  // A model picked that is not on disk yet: shown until it is downloaded
  // (the backend then chooses it) or another is picked.
  const [picked, setPicked] = useState<SemanticModel | null>(null);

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
  const downloading = s?.downloading;
  const shown = picked && picked !== s?.model ? picked : s?.model;
  const shownChoice = s?.models?.find((m) => m.model === shown);
  // The download button and its size are for the model shown.
  const shownInstalled = shownChoice ? shownChoice.installed : !!s?.installed;
  const shownBytes = shownChoice ? shownChoice.download_bytes : (s?.download_bytes ?? 0);
  const switching = !!s && shown !== s.model;

  const pick = (m: SemanticModel) => {
    const choice = s?.models?.find((c) => c.model === m);
    if (choice?.installed) {
      setPicked(null);
      act(api.semanticChoose(m));
    } else {
      setPicked(m);
    }
  };
  const indexing = s?.ready && s.total > 0 && s.indexed < s.total;
  // The PDFs are read after the notes, one at a time.
  const pdfTotal = s?.pdf_total ?? 0;
  const pdfDone = s?.pdf_indexed ?? 0;
  const readingPdfs = s?.ready && !indexing && pdfTotal > 0 && pdfDone < pdfTotal;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title={t("semantic:title")}
      actions={
        <>
          {s?.installed && (
            <Button tone="error" onClick={() => act(api.semanticRemove())} disabled={!!downloading}>
              {t("semantic:delete_model")}
            </Button>
          )}
          <Button onClick={onClose}>{t("semantic:close")}</Button>
          {s && !shownInstalled && (
            <Button variant="filled" onClick={() => act(api.semanticDownload(shown))} disabled={!!downloading}>
              {downloading ? t("semantic:downloading_button") : t("semantic:download_model")}
            </Button>
          )}
        </>
      }
    >
        <div style={{ display: "flex", flexDirection: "column", gap: 16, paddingTop: 8 }}>
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            {t("semantic:intro")}
          </p>
          {s?.models && s.models.length > 1 && shown && (
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <Segmented<SemanticModel>
                aria-label={t("semantic:model_label")}
                value={shown}
                onChange={pick}
                options={s.models.map((m) => ({
                  value: m.model,
                  text: t(`semantic:model_${m.model}`),
                  disabled: !m.runs_here || !!downloading,
                  title: m.runs_here ? undefined : t("semantic:gemma_unavailable"),
                }))}
              />
              <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
                {t(`semantic:about_${shown}`, {
                  size: megabytes(shownBytes, locale),
                })}
              </p>
              {s.models.some((m) => m.model === "gemma" && !m.runs_here) && (
                <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
                  {t("semantic:gemma_unavailable")}
                </p>
              )}
            </div>
          )}
          {s && !shownInstalled && !downloading && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              {switching
                ? t("semantic:switch_needs_download", { size: megabytes(shownBytes, locale) })
                : t("semantic:needs_download", { size: megabytes(shownBytes, locale) })}
            </p>
          )}
          {downloading && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <p className="qn-text" style={{ fontSize: 14 }}>
                {t("semantic:downloading", { done: megabytes(downloading[0], locale), total: megabytes(downloading[1], locale) })}
              </p>
              <Progress aria-label={t("semantic:download_label")} value={downloading[1] ? downloading[0] / downloading[1] : 0} />
            </div>
          )}
          {s?.installed && (
            // Held while a model downloads: the download turns search on
            // when it ends, and would undo an "off" made meanwhile.
            <Switch
              checked={s.enabled}
              onChange={(on) => act(api.semanticEnable(on))}
              label={t("semantic:use_in_search")}
              disabled={!!downloading}
            />
          )}
          {s?.loading && <p className="qn-text" style={{ fontSize: 14 }}>{t("semantic:loading")}</p>}
          {indexing && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <p className="qn-text" style={{ fontSize: 14 }}>
                {t("semantic:indexing", { done: s.indexed, total: s.total })}
              </p>
              <Progress aria-label={t("semantic:indexing_label")} value={s.indexed / s.total} />
            </div>
          )}
          {readingPdfs && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <p className="qn-text" style={{ fontSize: 14 }}>
                {t("semantic:indexing_pdfs", { done: pdfDone, total: pdfTotal })}
              </p>
              <Progress aria-label={t("semantic:indexing_pdfs_label")} value={pdfDone / pdfTotal} />
            </div>
          )}
          {s?.ready && !indexing && <p className="qn-text" style={{ fontSize: 14 }}>{t("semantic:ready", { count: s.indexed })}</p>}
          {s?.ready && !indexing && !readingPdfs && pdfTotal > 0 && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              {t("semantic:ready_pdfs", { count: pdfDone })}
            </p>
          )}
          {(actionError ?? statusError ?? s?.error) && (
            <Alert severity="error">{showMessage((actionError ?? statusError ?? s?.error)!, locale)}</Alert>
          )}
        </div>
    </Dialog>
  );
}
