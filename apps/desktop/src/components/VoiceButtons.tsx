// The note's voice controls: a microphone that dictates at the cursor, and a
// button that turns an audio file into text with a time on every line. Both
// work only once a Whisper model is ready; until then they open the "Voz"
// dialog. Text lands in the editor like typing, so it syncs and can be undone.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Box, CircularProgress, IconButton, Snackbar, Tooltip } from "@mui/material";
import MicNoneOutlined from "@mui/icons-material/MicNoneOutlined";
import StopRounded from "@mui/icons-material/StopRounded";
import AudioFileOutlined from "@mui/icons-material/AudioFileOutlined";
import type { EditorView } from "@codemirror/view";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { insertDictation } from "../editor/commands";

/** What the file picker offers; Rust decides what it can actually read. */
export const AUDIO_ACCEPT = ".wav,.mp3,.m4a,.aac,.ogg,.oga,.flac,audio/*";
/** Larger files are refused here, before reading them into memory. */
export const MAX_AUDIO_BYTES = 500_000_000;

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot >= 0 ? name.slice(dot + 1).toLowerCase() : "";
}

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
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState<null | "starting" | "stopping" | "transcribing">(null);
  const [error, setError] = useState<string | null>(null);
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
        setError("A nota não está aberta para edição, então o texto ditado não entrou.");
      }
    },
    [getView],
  );

  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void api
      .onVoice((e) => {
        if (!recordingRef.current) return;
        if (e.kind === "text") put(e.text);
        else setError(e.message);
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
      setError("Esse arquivo é grande demais. O limite é de 500 MB, cerca de uma hora de áudio.");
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

  const micLabel = recording ? "Parar o ditado" : "Ditar com o microfone";
  return (
    <Box sx={{ display: "flex", alignItems: "center", flexShrink: 0 }}>
      <Tooltip title={micLabel}>
        <span>
          <IconButton
            size="small"
            aria-label={micLabel}
            aria-pressed={recording}
            disabled={(disabled && !recording) || busy === "starting" || busy === "stopping" || busy === "transcribing"}
            onClick={() => void toggle()}
            sx={
              recording
                ? {
                    color: "error.contrastText",
                    bgcolor: "error.main",
                    "&:hover": { bgcolor: "error.dark" },
                    animation: "qn-voz-pulso 1.6s ease-in-out infinite",
                    "@keyframes qn-voz-pulso": {
                      "0%, 100%": { boxShadow: "0 0 0 0 rgba(211,47,47,0.45)" },
                      "50%": { boxShadow: "0 0 0 6px rgba(211,47,47,0)" },
                    },
                    "@media (prefers-reduced-motion: reduce)": { animation: "none" },
                  }
                : undefined
            }
          >
            {busy === "starting" || busy === "stopping" ? (
              <CircularProgress size={16} aria-label="Aguarde" />
            ) : recording ? (
              <StopRounded sx={{ fontSize: 19 }} />
            ) : (
              <MicNoneOutlined sx={{ fontSize: 19 }} />
            )}
          </IconButton>
        </span>
      </Tooltip>
      <Tooltip title="Transcrever um arquivo de áudio">
        <span>
          <IconButton
            size="small"
            aria-label="Transcrever um arquivo de áudio"
            disabled={disabled || recording || !!busy}
            onClick={() => void pick()}
          >
            {busy === "transcribing" ? (
              <CircularProgress size={16} aria-label="Transcrevendo" />
            ) : (
              <AudioFileOutlined sx={{ fontSize: 19 }} />
            )}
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
      <Box role="status" aria-live="polite" sx={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}>
        {recording ? "Gravando. Fale e o texto aparece na nota." : busy === "transcribing" ? "Transcrevendo o áudio." : ""}
      </Box>
      <Snackbar open={!!error} autoHideDuration={6000} onClose={() => setError(null)}>
        <Alert severity="error" onClose={() => setError(null)} variant="filled">
          {error}
        </Alert>
      </Snackbar>
    </Box>
  );
}
