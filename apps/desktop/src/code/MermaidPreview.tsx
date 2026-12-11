// The drawing beside a code note whose language is Mermaid (phase 11): the
// note's text is turned into a diagram on this device, a moment after the
// typing stops. Mermaid is loaded only the first time a diagram is shown, as
// its own chunk, so notes that never draw one never download it.
//
// Safety: Mermaid runs in its strictest mode (no clicks, no scripts, labels
// as plain SVG text, none of which a diagram's own `%%{init}%%` line can
// loosen), and the finished drawing is shown as a picture (an <img> of the
// SVG), so even a drawing that slipped something past Mermaid
// could run nothing and load nothing: a picture can't run code.
//
// Analogy: a draftsman at the next desk. You dictate "A goes to B"; when
// you pause, they redraw the sketch and hold it up. If what you said makes
// no sense, they tell you which line, and keep the last sketch on the desk.
import { useEffect, useRef, useState } from "react";
import { Button, useDark } from "../ui";
import { useT } from "../i18n";
import { errorText } from "../lib/api";

/** How long the typing must pause before the drawing is redone. */
const WAIT_MS = 400;

/** The most text Mermaid draws (its own `maxTextSize`, kept as the default). */
const MAX_TEXT = 50_000;

/** The most arrows one drawing may have (Mermaid's `maxEdges`, kept as the default). */
const MAX_EDGES = 500;

/** The longest error shown; Mermaid's messages can quote the whole line. */
const MAX_ERROR = 600;

/** Settings a diagram's own `%%{init: …}%%` line may not change: Mermaid's
 * own list, plus the labels mode and the sanitizer's settings. */
const LOCKED = ["secure", "securityLevel", "startOnLoad", "maxTextSize", "suppressErrorRendering", "maxEdges", "htmlLabels", "dompurifyConfig"];

type Mermaid = (typeof import("mermaid"))["default"];

// One Mermaid for the whole app, loaded on first use.
let loading: Promise<Mermaid> | null = null;
/** Mermaid itself, loaded (once) as its own chunk the first time a diagram is drawn. */
function loadMermaid(): Promise<Mermaid> {
  loading ??= import("mermaid").then(
    (m) => m.default,
    (e: unknown) => {
      // A failed load is tried again next time, not remembered forever.
      loading = null;
      throw e;
    },
  );
  return loading;
}

// Mermaid keeps one global setup and draws in a scratch element of the
// page, so drawings are made one at a time, in order.
let queue: Promise<unknown> = Promise.resolve();
let drawn = 0;

/** Draws `text` as SVG text in the app's light or dark colors. Throws
 * Mermaid's error when the text is not a diagram it can draw. */
export function drawMermaid(text: string, dark: boolean): Promise<string> {
  const job = queue.then(async () => {
    const mermaid = await loadMermaid();
    mermaid.initialize({
      startOnLoad: false,
      secure: LOCKED,
      securityLevel: "strict",
      htmlLabels: false,
      suppressErrorRendering: true,
      maxTextSize: MAX_TEXT,
      maxEdges: MAX_EDGES,
      theme: dark ? "dark" : "default",
    });
    const id = `qn-mermaid-${++drawn}`;
    try {
      return (await mermaid.render(id, text)).svg;
    } finally {
      // Mermaid removes its scratch element itself; this covers the cases
      // where an error left it behind.
      document.getElementById(id)?.remove();
      document.getElementById(`d${id}`)?.remove();
    }
  });
  // The next drawing waits for this one, whether it worked or not.
  queue = job.catch(() => undefined);
  return job;
}

/** The SVG as a picture address (a blob, which has no length limit as a
 * data address has): shown by an <img>, it can't run anything. The caller
 * frees it with `URL.revokeObjectURL` once it is no longer shown. */
function asPicture(svg: string): string {
  return URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
}

export interface MermaidPreviewProps {
  /** The note's text, as typed. */
  text: string;
  /** Puts the starter diagram in the note; absent when it can't be edited. */
  onStarter?: () => void;
  /** How long typing must pause before redrawing (tests use 0). */
  wait?: number;
}

/** The drawing of `text`, redone a moment after it stops changing. The last
 * good drawing stays while the text has an error, under the error message. */
export function MermaidPreview({ text, onStarter, wait = WAIT_MS }: MermaidPreviewProps) {
  const { t } = useT();
  const dark = useDark();
  const [picture, setPicture] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Only the newest request may show its result; older ones finish unseen.
  const asked = useRef(0);
  const empty = text.trim() === "";

  // Each picture address is freed once a newer one replaces it, or when the
  // drawing goes away.
  useEffect(
    () => () => {
      if (picture) URL.revokeObjectURL(picture);
    },
    [picture],
  );

  useEffect(() => {
    if (empty) {
      asked.current += 1;
      setPicture(null);
      setProblem(null);
      setBusy(false);
      return;
    }
    const mine = ++asked.current;
    // Text past Mermaid's limit is refused here with a plain message: Mermaid
    // itself would draw a picture of its error in place of the last good one.
    if (text.length > MAX_TEXT) {
      setProblem(t("code:diagram_too_big", { max: MAX_TEXT.toLocaleString() }));
      setBusy(false);
      return;
    }
    const timer = setTimeout(() => {
      setBusy(true);
      drawMermaid(text, dark).then(
        (svg) => {
          if (mine !== asked.current) return;
          setPicture(asPicture(svg));
          setProblem(null);
          setBusy(false);
        },
        (e: unknown) => {
          if (mine !== asked.current) return;
          const message = errorText(e);
          setProblem(message.length > MAX_ERROR ? `${message.slice(0, MAX_ERROR)}…` : message);
          setBusy(false);
        },
      );
    }, wait);
    return () => {
      clearTimeout(timer);
      // A drawing still on its way when the text changes or the preview
      // goes away is never shown, so it never makes a picture address that
      // nothing would free.
      asked.current += 1;
    };
  }, [text, dark, empty, wait, t]);

  return (
    <section className="qn-mermaid" aria-label={t("code:diagram_label")} aria-busy={busy}>
      {empty ? (
        <div className="qn-mermaid-empty">
          <p>{t("code:diagram_empty")}</p>
          {onStarter && (
            <Button variant="tonal" icon="account_tree" onClick={onStarter}>
              {t("code:diagram_starter")}
            </Button>
          )}
        </div>
      ) : (
        <>
          {problem && (
            <div className="qn-mermaid-error" role="status">
              {/* Only says the last drawing stays when there is one. */}
              <p>{picture ? t("code:diagram_error_kept") : t("code:diagram_error")}</p>
              <pre>{problem}</pre>
            </div>
          )}
          {picture ? (
            <img className="qn-mermaid-picture" src={picture} alt={t("code:diagram_alt")} />
          ) : (
            !problem && <p className="qn-mermaid-wait">{t("code:diagram_drawing")}</p>
          )}
        </>
      )}
    </section>
  );
}
