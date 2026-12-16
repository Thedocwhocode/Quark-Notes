// The note's voice controls: a microphone that dictates at the cursor, and a
// button that turns an audio file into text with a time on every line. Both
// work only once a Whisper model is ready; until then they open the "Voz"
// dialog. Text lands in the editor like typing, so it syncs and can be undone.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, IconButton, Progress, Snackbar, Tooltip } from "../ui";
import type { EditorView } from "@codemirror/view";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { insertDictation } from "../editor/commands";
import { useT, showMessage, type AppMessage } from "../i18n";

/** What the file picker offers; Rust decides what it can actually read. */
const AUDIO_ACCEPT = ".wav,.mp3,.m4a,.aac,.ogg,.oga,.flac,audio/*";
/** Larger files are refused here, before reading them into memory. */
export const MAX_AUDIO_BYTES = 500_000_000;

/** A file name's extension in lower case, or "" when it has none. */
function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot >= 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** The microphone that dictates at the cursor and the button that transcribes an audio
 * file. Until a Whisper model is ready, both open the "Voz" dialog instead. */
export function VoiceButtons({
  getView,
  disabled = false,
  onSetup,
}: {
  getView: () => EditorView | null;
  /** Read-only notes and the preview-only mode have nowhere to type. */
  disabled?: boolean;
  /** Opens the "Voz" dialog, for when no model is ready yet. */
  onSetup: () => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState<null | "starting" | "stopping" | "transcribing">(null);
  const [error, setError] = useState<string | AppMessage | null>(null);
  const file = useRef<HTMLInputElement>(null);
  const recordingRef = useRef(false);
  recordingRef.current = recording;
  // Read when text arrives, not when dictation started: the note may have
  // turned read-only or gone to preview since.
  const disabledRef = useRef(disabled);
  disabledRef.current = disabled;
  const alive = useRef(false);

  const put = useCallback(
    (text: string, block = false) => {
      if (!text.trim()) return;
      const view = getView();
      if (!view || disabledRef.current || !insertDictation(view, text, block)) {
        setError(t("voice:not_editable"));
      }
    },
    [getView, t],
  );

  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void api
      .onVoice((e) => {
        if (!recordingRef.current) return;
        if (e.kind === "text") put(e.text);
        else if (e.kind === "error") setError(e.message);
      })
      .then((f) => {
        if (gone) f();
        else off = f;
      })
      // Without the listener, dictation still returns its last piece on stop.
      .catch(() => {});
    return () => {
      gone = true;
      off?.();
    };
  }, [api, put]);

  // Leaving the note stops the microphone; what was said last stays unsaid.
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      if (recordingRef.current) void api.dictationStop().catch(() => {});
    };
  }, [api]);

  /** True when a model is loaded; otherwise opens the setup dialog. */
  const ready = async () => {
    const st = await api.voiceStatus();
    if (st.ready) return true;
    onSetup();
    return false;
  };

  const toggle = async () => {
    try {
      if (recording) {
        setBusy("stopping");
        try {
          put(await api.dictationStop());
        } finally {
          // The microphone is released even when the last piece fails.
          setRecording(false);
        }
      } else {
        setBusy("starting");
        if (!(await ready())) return;
        await api.dictationStart();
        if (!alive.current) {
          // The note closed while the microphone was opening.
          void api.dictationStop().catch(() => {});
          return;
        }
        setRecording(true);
        getView()?.focus();
      }
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const pick = async () => {
    try {
      if (await ready()) file.current?.click();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const transcribe = async (f: File | undefined) => {
    if (file.current) file.current.value = "";
    if (!f) return;
    if (f.size > MAX_AUDIO_BYTES) {
      setError(t("voice:too_large", { size: MAX_AUDIO_BYTES / 1_000_000 }));
      return;
    }
    setBusy("transcribing");
    try {
      const bytes = new Uint8Array(await f.arrayBuffer());
      const text = await api.voiceTranscribe(bytes, extensionOf(f.name));
      bytes.fill(0);
      put(text, true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const micLabel = recording ? t("voice:stop_dictation") : t("voice:dictate");
  return (
    <div className="qn-row-flex" style={{ gap: 0, flexShrink: 0 }}>
      <Tooltip title={micLabel}>
        <span>
          <IconButton
            size="small"
            label={micLabel}
            toggle
            selected={recording}
            variant={recording ? "filled" : "standard"}
            tone={recording ? "error" : undefined}
            className={recording ? "qn-voice-recording" : undefined}
            disabled={(disabled && !recording) || busy === "starting" || busy === "stopping" || busy === "transcribing"}
            onClick={() => void toggle()}
            icon={busy === "starting" || busy === "stopping" ? undefined : recording ? "stop_fill" : "mic"}
          >
            {busy === "starting" || busy === "stopping" ? (
              <Progress kind="circular" size={16} aria-label={t("voice:wait")} />
            ) : undefined}
          </IconButton>
        </span>
      </Tooltip>
      <Tooltip title={t("voice:transcribe_file")}>
        <span>
          <IconButton
            size="small"
            label={t("voice:transcribe_file")}
            disabled={disabled || recording || !!busy}
            onClick={() => void pick()}
            icon={busy === "transcribing" ? undefined : "audio_file"}
          >
            {busy === "transcribing" ? <Progress kind="circular" size={16} aria-label={t("voice:transcribing_label")} /> : undefined}
          </IconButton>
        </span>
      </Tooltip>
      <input
        ref={file}
        type="file"
        accept={AUDIO_ACCEPT}
        hidden
        data-testid="arquivo-de-audio"
        onChange={(e) => void transcribe(e.target.files?.[0])}
      />
      <div role="status" aria-live="polite" className="qn-sr-only">
        {recording ? t("voice:recording_status") : busy === "transcribing" ? t("voice:transcribing_status") : ""}
      </div>
      <Snackbar open={!!error} autoHideDuration={6000} onClose={() => setError(null)}>
        <Alert severity="error" onClose={() => setError(null)} variant="filled">
          {error && showMessage(error, locale)}
        </Alert>
      </Snackbar>
    </div>
  );
}
