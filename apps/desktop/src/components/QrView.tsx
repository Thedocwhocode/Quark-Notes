// The QR code tab (phase 13, deliverable 6; docs/PLANO-DE-MATURIDADE.md,
// phase 13 item 8): a link or a text goes in, the drawing shows as it is
// typed, and it can be copied as a picture or saved as SVG or PNG in the
// Downloads folder. The code is made in Rust on this computer; nothing is
// stored or sent, and a line under the field reminds that whoever reads the
// code reads the whole text.
//
// Analogy: a rubber stamp made on the spot. The tab carves it from what you
// typed, lets you press it on paper (copy) or keep the stamp (save), and
// throws the carving away when you leave.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Icon, Select, TextField } from "../ui";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import { useApi } from "../lib/context";
import type { QrFormat, QrLevel } from "../lib/types";

/** The correction levels, from the lightest drawing to the sturdiest. */
const LEVELS: QrLevel[] = ["low", "medium", "quartile", "high"];

/** How long typing must pause before the drawing is made again, in ms. */
const PAUSE_MS = 250;

/** What the preview shows: nothing yet, the drawing, or why there is none. */
type Preview = { kind: "empty" } | { kind: "svg"; svg: string } | { kind: "error"; text: string };

/** What the last copy or save came to, shown under the buttons. */
type Outcome = { kind: "copied" } | { kind: "saved"; path: string } | { kind: "error"; text: string };

/** The QR code tab. */
export function QrView() {
  const { t } = useT();
  const api = useApi();
  const [text, setText] = useState("");
  const [level, setLevel] = useState<QrLevel>("medium");
  const [preview, setPreview] = useState<Preview>({ kind: "empty" });
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [busy, setBusy] = useState(false);
  // Each drawing asked for takes a number; only the newest may show, so a
  // slow answer for an older text never covers the one for the newer.
  const asked = useRef(0);

  useEffect(() => {
    const mine = ++asked.current;
    if (!text.trim()) {
      setPreview({ kind: "empty" });
      return;
    }
    const timer = setTimeout(() => {
      api.qrSvg(text, level).then(
        (svg) => {
          if (mine === asked.current) setPreview({ kind: "svg", svg });
        },
        (e: unknown) => {
          if (mine === asked.current) setPreview({ kind: "error", text: errorText(e) });
        },
      );
    }, PAUSE_MS);
    return () => clearTimeout(timer);
  }, [api, text, level]);

  // A changed text or level makes the last copy or save old news.
  useEffect(() => setOutcome(null), [text, level]);

  /** Runs one copy or save at a time, with the text and level on screen.
   * If the text or level changes while it runs, its outcome is dropped:
   * it would speak of a drawing that is no longer the one shown. */
  async function act(run: () => Promise<Outcome>) {
    const mine = asked.current;
    setBusy(true);
    setOutcome(null);
    try {
      const done = await run();
      if (mine === asked.current) setOutcome(done);
    } catch (e) {
      if (mine === asked.current) setOutcome({ kind: "error", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  }

  /** Puts the PNG on the clipboard as a picture. A system whose web view
   * cannot hold a picture there gets a sentence pointing to "Save PNG". */
  async function copy(): Promise<Outcome> {
    const bytes = await api.qrPng(text, level);
    try {
      const blob = new Blob([bytes], { type: "image/png" });
      await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
      return { kind: "copied" };
    } catch {
      return { kind: "error", text: t("qr:copy_failed") };
    }
  }

  /** Saves the drawing in the Downloads folder. */
  async function save(format: QrFormat): Promise<Outcome> {
    return { kind: "saved", path: await api.saveQr(text, level, format) };
  }

  const ready = preview.kind === "svg" && !busy;

  return (
    <div style={{ height: "100%", overflow: "auto", padding: 24, display: "flex", flexDirection: "column", gap: 16, maxWidth: 720 }}>
      <span className="qn-headline">{t("qr:title")}</span>
      <TextField label={t("qr:text")} value={text} onValue={setText} multiline rows={4} spellCheck={false} />
      <p className="qn-caption qn-muted" style={{ display: "flex", gap: 8, alignItems: "center", margin: 0 }}>
        <Icon name="warning" />
        {t("qr:privacy")}
      </p>
      <Select
        label={t("qr:level")}
        value={level}
        onChange={setLevel}
        options={LEVELS.map((l) => ({ value: l, label: t(`qr:level_${l}`) }))}
        style={{ maxWidth: 320 }}
      />

      <section aria-label={t("qr:preview")} style={{ display: "flex", flexDirection: "column", gap: 12, alignItems: "flex-start" }}>
        {preview.kind === "svg" ? (
          // The drawing comes from Rust, never holds the typed text, and an
          // <img> does not run scripts, so it shows as a picture and nothing more.
          <img
            src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(preview.svg)}`}
            alt={t("qr:preview_alt")}
            width={256}
            height={256}
            style={{ background: "#fff", borderRadius: 8, imageRendering: "pixelated" }}
          />
        ) : preview.kind === "error" ? (
          <span className="qn-text" style={{ color: "var(--md-sys-color-error)" }}>
            {preview.text}
          </span>
        ) : (
          <span className="qn-text qn-muted">{t("qr:empty")}</span>
        )}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <Button variant="filled" icon="content_copy" disabled={!ready} onClick={() => void act(copy)}>
            {t("qr:copy")}
          </Button>
          <Button variant="tonal" icon="download" disabled={!ready} onClick={() => void act(() => save("png"))}>
            {t("qr:save_png")}
          </Button>
          <Button variant="tonal" icon="download" disabled={!ready} onClick={() => void act(() => save("svg"))}>
            {t("qr:save_svg")}
          </Button>
        </div>
      </section>

      {outcome?.kind === "copied" && <Alert severity="success">{t("qr:copied")}</Alert>}
      {outcome?.kind === "saved" && <Alert severity="success">{t("qr:saved", { path: outcome.path })}</Alert>}
      {outcome?.kind === "error" && (
        <Alert severity="error" onClose={() => setOutcome(null)}>
          {outcome.text}
        </Alert>
      )}
    </div>
  );
}
