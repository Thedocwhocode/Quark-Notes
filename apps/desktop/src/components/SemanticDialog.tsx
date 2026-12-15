// "Busca por sentido": finds notes by what they mean, not only by the
// words typed. The model runs on this computer; it is downloaded once,
// checked against pinned checksums, and the vectors it makes are stored
// inside the encrypted vault. Nothing leaves the computer.
//
// Two models can do it (phase 20, deliverable 2b): EmbeddingGemma 2, the
// default where the app's local server runs, and e5-small, which runs
// inside the app anywhere. Picking one already on disk switches at once;
// picking one that is not shows its size and the download button.
//
// EmbeddingGemma 2 can also read the notes' images (deliverable 3c), once
// its image reader is downloaded: the section below the switch offers it,
// turns it on or off and shows how many images are read.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Progress, Segmented, Switch } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { getLocale, useT, showMessage } from "../i18n";
import type { SemanticImages, SemanticModel, SemanticStatus } from "../lib/types";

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
  // From the press of "Baixar" until a status read after the download
  // began: the switch is held from the press itself, not a second later
  // when the next status shows the download (an "off" made in between
  // would be undone when the download ends).
  const [downloadAsked, setDownloadAsked] = useState(false);
  // Status reads are numbered: an answer older than one already shown is
  // dropped, so a slow read from before a press cannot undo what a newer
  // one showed. `asked` is the last read sent before the download began
  // (Infinity while the command is still on its way): only a later read
  // lets go of the hold.
  const requests = useRef(0);
  const shownRead = useRef(0);
  const asked = useRef<number | null>(null);

  const refresh = useCallback(() => {
    const n = ++requests.current;
    api.semanticStatus().then(
      (st) => {
        if (n < shownRead.current) return;
        shownRead.current = n;
        setStatus(st);
        setStatusError(null);
        if (asked.current !== null && n > asked.current) {
          asked.current = null;
          setDownloadAsked(false);
        }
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
  // A download under way, or asked for and not yet shown by a status.
  const busy = !!downloading || downloadAsked;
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
  const download = () => {
    setDownloadAsked(true);
    asked.current = Infinity;
    act(
      api.semanticDownload(shown).then(
        () => {
          asked.current = requests.current;
        },
        (e: unknown) => {
          asked.current = null;
          setDownloadAsked(false);
          throw e;
        },
      ),
    );
  };
  const indexing = s?.ready && s.total > 0 && s.indexed < s.total;
  // The images are read after the notes, and the PDFs after both, one at a time.
  const images = s?.images;
  // Images set aside until the next start are not being read, so they never hold the PDFs back.
  const readingImages =
    !!s?.ready && !indexing && !!images?.ready && images.indexed + images.set_aside < images.total;
  const pdfTotal = s?.pdf_total ?? 0;
  const pdfDone = s?.pdf_indexed ?? 0;
  const readingPdfs = s?.ready && !indexing && !readingImages && pdfTotal > 0 && pdfDone < pdfTotal;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title={t("semantic:title")}
      actions={
        <>
          {/* Deletes the chosen model, the one shown: hidden while another,
              not on disk yet, is picked, so it never reads as deleting that one. */}
          {s?.installed && !switching && (
            <Button tone="error" onClick={() => act(api.semanticRemove())} disabled={busy}>
              {t("semantic:delete_model")}
            </Button>
          )}
          <Button onClick={onClose}>{t("semantic:close")}</Button>
          {s && !shownInstalled && (
            <Button variant="filled" onClick={download} disabled={busy}>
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
                  disabled: !m.runs_here || busy,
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
            // Held while a model downloads, from the press on: the download
            // turns search on when it ends (the backend, too, keeps an "off"
            // made meanwhile).
            <Switch
              checked={s.enabled}
              onChange={(on) => act(api.semanticEnable(on))}
              label={t("semantic:use_in_search")}
              disabled={busy}
            />
          )}
          {s?.installed && s.model === "gemma" && !switching && images?.available && (
            <ImageSection images={images} busy={busy} reading={readingImages} act={act} />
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

/** The images of the notes, under EmbeddingGemma 2: the image reader's size and download
 * button before it is here, then the switch, how many images are read and the delete button. */
function ImageSection({
  images,
  busy,
  reading,
  act,
}: {
  images: SemanticImages;
  /** A model download is under way: images wait for it. */
  busy: boolean;
  /** The images are being read now (the notes are done). */
  reading: boolean;
  act: (p: Promise<void>) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const loading = images.downloading;
  return (
    <section aria-label={t("semantic:images_title")} style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <h3 className="qn-text" style={{ fontSize: 14, fontWeight: 600, margin: 0 }}>
        {t("semantic:images_title")}
      </h3>
      {!images.installed && !loading && (
        <>
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            {t("semantic:images_intro", { size: megabytes(images.download_bytes, locale) })}
          </p>
          <div>
            <Button variant="tonal" onClick={() => act(api.semanticImagesDownload())} disabled={busy}>
              {t("semantic:images_download")}
            </Button>
          </div>
        </>
      )}
      {loading && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <p className="qn-text" style={{ fontSize: 14 }}>
            {t("semantic:images_downloading", { done: megabytes(loading[0], locale), total: megabytes(loading[1], locale) })}
          </p>
          <Progress aria-label={t("semantic:images_download_label")} value={loading[1] ? loading[0] / loading[1] : 0} />
        </div>
      )}
      {images.installed && (
        <>
          <Switch
            checked={images.enabled}
            onChange={(on) => act(api.semanticImages(on))}
            label={t("semantic:images_use")}
            disabled={busy}
          />
          {reading && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <p className="qn-text" style={{ fontSize: 14 }}>
                {t("semantic:indexing_images", { done: images.indexed, total: images.total })}
              </p>
              <Progress aria-label={t("semantic:indexing_images_label")} value={images.indexed / images.total} />
            </div>
          )}
          {images.ready && !reading && images.total > 0 && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              {t("semantic:ready_images", { count: images.indexed })}
            </p>
          )}
          {images.ready && images.set_aside > 0 && (
            <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
              {t("semantic:images_set_aside", { count: images.set_aside })}
            </p>
          )}
          {/* The figures in the PDFs' pages are read last, one PDF at a time. */}
          {images.ready && images.pdf_total > 0 && (
            <p className="qn-text" style={{ fontSize: 14 }}>
              {t("semantic:figures_read", { done: images.pdf_indexed, total: images.pdf_total })}
            </p>
          )}
          {images.ready && images.pdf_set_aside > 0 && (
            <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
              {t("semantic:figures_set_aside", { count: images.pdf_set_aside })}
            </p>
          )}
          <div>
            <Button tone="error" onClick={() => act(api.semanticImagesRemove())} disabled={busy}>
              {t("semantic:images_delete")}
            </Button>
          </div>
        </>
      )}
    </section>
  );
}
