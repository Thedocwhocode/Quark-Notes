// "Pergunte às notas": a question answered by a model running on this
// computer, from passages of the user's own notes, with every claim
// pointing at the note it came from. Nothing is sent anywhere; the first
// use downloads one model, checked against a pinned checksum.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
  List,
  ListItemButton,
  ListItemText,
  Stack,
  TextField,
  Typography,
} from "@mui/material";
import CheckCircleOutlined from "@mui/icons-material/CheckCircleOutlined";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { AskModel, AskSource, AskStatus } from "../lib/types";
import { megabytes } from "./SemanticDialog";
import { splitCitations } from "./askCitations";

const CANCELLED = "Pergunta cancelada.";

export function gigabytes(bytes: number): string {
  return `${Math.round(bytes / 1024 ** 3).toLocaleString("pt-BR")} GB`;
}

function ModelRow({
  model,
  status,
  onAct,
}: {
  model: AskModel;
  status: AskStatus;
  onAct: (p: Promise<void>) => void;
}) {
  const api = useApi();
  const inUse = status.chosen === model.id && model.installed;
  const downloading = status.downloading?.[0] === model.id ? status.downloading : null;
  const busy = !!status.downloading || status.asking;
  const recommended = status.recommended === model.id;
  const tight = status.ram > 0 && status.ram < model.min_ram;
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
            {recommended && <Chip size="small" label="Recomendado" color="primary" variant="outlined" sx={{ ml: 1 }} />}
            {inUse && (
              <CheckCircleOutlined
                color="primary"
                sx={{ fontSize: 16, ml: 0.75, verticalAlign: "-3px" }}
                aria-label="em uso"
              />
            )}
          </Typography>
          <Typography color="text.secondary" sx={{ fontSize: 13 }}>
            {model.note} · {megabytes(model.bytes)} · pede {gigabytes(model.min_ram)} de memória
          </Typography>
          {tight && (
            <Typography color="warning.main" sx={{ fontSize: 13 }}>
              Este computador tem menos memória que isso; deve ficar lento.
            </Typography>
          )}
        </Box>
        {!model.installed && !downloading && (
          <Button size="small" variant="outlined" disabled={busy} onClick={() => onAct(api.askDownload(model.id))}>
            Baixar
          </Button>
        )}
        {downloading && (
          <Button size="small" onClick={() => onAct(api.askCancelDownload())}>
            Cancelar
          </Button>
        )}
        {model.installed && !inUse && (
          <Button size="small" variant="outlined" disabled={busy} onClick={() => onAct(api.askChoose(model.id))}>
            Usar
          </Button>
        )}
        {model.installed && (
          <Button size="small" color="error" disabled={busy} onClick={() => onAct(api.askRemove(model.id))}>
            Apagar
          </Button>
        )}
      </Stack>
      {downloading && (
        <Stack spacing={0.5} sx={{ mt: 1 }}>
          <Typography sx={{ fontSize: 13 }}>
            Baixando: {megabytes(downloading[1])} de {megabytes(downloading[2])}
          </Typography>
          <LinearProgress
            variant="determinate"
            value={downloading[2] ? (100 * downloading[1]) / downloading[2] : 0}
            aria-label={`Download do modelo ${model.label}`}
          />
        </Stack>
      )}
    </Box>
  );
}

function AnswerText({
  text,
  sources,
  onOpen,
}: {
  text: string;
  sources: AskSource[];
  onOpen: (s: AskSource) => void;
}) {
  return (
    <Typography component="div" sx={{ whiteSpace: "pre-wrap", lineHeight: 1.6 }} aria-live="polite">
      {splitCitations(text, sources.length).map((p, i) =>
        "text" in p ? (
          <span key={i}>{p.text}</span>
        ) : (
          p.numbers.map((n) => {
            const s = sources[n - 1];
            return (
              <Chip
                key={`${i}-${n}`}
                size="small"
                label={n}
                onClick={() => onOpen(s)}
                aria-label={`Fonte ${n}: ${s.title || "Sem título"}`}
                sx={{ mx: 0.25, height: 20, fontSize: 12, verticalAlign: "1px" }}
              />
            );
          })
        ),
      )}
    </Typography>
  );
}

export function AskDialog({
  open,
  onClose,
  onOpenNote,
}: {
  open: boolean;
  onClose: () => void;
  /** Opens the note a citation points at. */
  onOpenNote: (noteId: string) => void;
}) {
  const api = useApi();
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [managing, setManaging] = useState(false);
  const [question, setQuestion] = useState("");
  const [asked, setAsked] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [sources, setSources] = useState<AskSource[]>([]);
  const [cited, setCited] = useState<number[] | null>(null);
  const [asking, setAsking] = useState(false);
  const [loadingModel, setLoadingModel] = useState(false);

  // Only the newest status request may update the dialog.
  const latest = useRef(0);
  const refresh = useCallback(() => {
    const request = ++latest.current;
    api.askStatus().then(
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

  // The answer arrives in pieces while askQuestion is still running.
  useEffect(() => {
    if (!open) return;
    let off: (() => void) | undefined;
    let alive = true;
    void api.onAsk((e) => {
      if (e.tipo === "carregando") setLoadingModel(true);
      else if (e.tipo === "pronto") setLoadingModel(false);
      else if (e.tipo === "fontes") {
        setLoadingModel(false);
        setSources(e.fontes);
      } else if (e.tipo === "texto") setText((t) => t + e.texto);
    }).then((f) => {
      if (alive) off = f;
      else f();
    });
    return () => {
      alive = false;
      off?.();
    };
  }, [api, open]);

  // A question running when the dialog closes is stopped: the answer
  // arrives in pieces that only the open dialog listens to.
  useEffect(() => {
    if (!open && asking) void api.askCancel().catch(() => undefined);
  }, [api, open, asking]);

  const usable = !!status?.chosen && !!status.models.find((m) => m.id === status.chosen)?.installed;

  // Warm the model up while the question is typed.
  const prepared = useRef(false);
  useEffect(() => {
    if (open && usable && status?.server_found && status.cpu_ok && !prepared.current) {
      prepared.current = true;
      void api.askPrepare().catch(() => undefined);
    }
    if (!open) prepared.current = false;
  }, [api, open, usable, status?.server_found, status?.cpu_ok]);

  const act = (p: Promise<void>) =>
    p.then(
      () => {
        setActionError(null);
        refresh();
      },
      (e) => setActionError(errorText(e)),
    );

  const ask = async (e?: FormEvent) => {
    e?.preventDefault();
    const q = question.trim();
    if (!q || asking) return;
    setAsked(q);
    setText("");
    setSources([]);
    setCited(null);
    setActionError(null);
    setAsking(true);
    try {
      // The text and the sources came as events; the reply only says
      // which sources the text cites.
      const a = await api.askQuestion(q);
      setText((t) => t.trim());
      setCited(a.cited);
    } catch (err) {
      const msg = errorText(err);
      if (msg !== CANCELLED) setActionError(msg);
    } finally {
      setAsking(false);
      setLoadingModel(false);
    }
  };

  const openSource = (s: AskSource) => {
    onOpenNote(s.note_id);
    onClose();
  };

  const s = status;
  const error = actionError ?? statusError ?? s?.error;
  const showModels = !!s && (managing || !usable);

  return (
    <Dialog open={open} onClose={onClose} maxWidth="md" fullWidth>
      <DialogTitle>Pergunte às notas</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          {s && !s.server_found && (
            <Alert severity="warning">
              Esta instalação não trouxe o llama-server, o programa que roda o modelo. Instale a
              versão completa do Quark Notes para usar as perguntas.
            </Alert>
          )}
          {s && s.server_found && !s.cpu_ok && (
            <Alert severity="warning">
              Este processador não tem as instruções (AVX2) que o modelo local usa. Por enquanto,
              perguntar às notas precisa de um computador mais novo.
            </Alert>
          )}
          {showModels && s && (
            <>
              <Typography color="text.secondary" sx={{ fontSize: 14 }}>
                Um modelo de linguagem roda neste computador e responde só com o que está nas suas
                notas, dizendo de qual nota veio cada parte. Nada sai daqui. Baixe um modelo uma vez.
              </Typography>
              <Typography sx={{ fontSize: 14 }}>
                Este computador tem {gigabytes(s.ram)} de memória e {s.cpus}{" "}
                {s.cpus === 1 ? "processador" : "processadores"}; o recomendado cabe nele com folga.
              </Typography>
              <Stack spacing={1}>
                {s.models.map((m) => (
                  <ModelRow key={m.id} model={m} status={s} onAct={act} />
                ))}
              </Stack>
              {usable && (
                <Box>
                  <Button onClick={() => setManaging(false)}>Voltar às perguntas</Button>
                </Box>
              )}
            </>
          )}
          {!showModels && s && (
            <>
              <Box component="form" onSubmit={ask}>
                <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
                  <TextField
                    autoFocus
                    fullWidth
                    size="small"
                    label="Sua pergunta"
                    placeholder="Quando é o retorno no cardiologista?"
                    value={question}
                    onChange={(e) => setQuestion(e.target.value)}
                    disabled={asking}
                    slotProps={{ htmlInput: { maxLength: 500 } }}
                  />
                  {asking ? (
                    <Button variant="outlined" onClick={() => void api.askCancel()}>
                      Parar
                    </Button>
                  ) : (
                    <Button type="submit" variant="contained" disabled={!question.trim() || !s.server_found || !s.cpu_ok}>
                      Perguntar
                    </Button>
                  )}
                </Stack>
              </Box>
              {asking && loadingModel && (
                <Stack spacing={0.5}>
                  <Typography sx={{ fontSize: 14 }}>
                    Carregando o modelo na memória. Só a primeira pergunta espera por isso.
                  </Typography>
                  <LinearProgress aria-label="Carregando o modelo" />
                </Stack>
              )}
              {asking && !loadingModel && !text && <LinearProgress aria-label="Pensando" />}
              {asked && (text || cited) && (
                <Box sx={{ border: 1, borderColor: "divider", borderRadius: 3, p: 2 }}>
                  <Typography color="text.secondary" sx={{ fontSize: 13, mb: 1 }}>
                    {asked}
                  </Typography>
                  <AnswerText text={text} sources={sources} onOpen={openSource} />
                </Box>
              )}
              {sources.length > 0 && (
                <Box>
                  <Typography sx={{ fontWeight: 650, fontSize: 14 }}>Trechos lidos</Typography>
                  <List dense disablePadding aria-label="Trechos lidos">
                    {sources.map((src) => {
                      const used = !cited || cited.includes(src.n);
                      return (
                        <ListItemButton key={src.n} onClick={() => openSource(src)} sx={{ borderRadius: 2, opacity: used ? 1 : 0.6 }}>
                          <ListItemText
                            primary={`[${src.n}] ${src.title || "Sem título"}`}
                            secondary={src.text.length > 180 ? `${src.text.slice(0, 180)}…` : src.text}
                            slotProps={{ secondary: { sx: { fontSize: 12 } } }}
                          />
                        </ListItemButton>
                      );
                    })}
                  </List>
                </Box>
              )}
              <Typography color="text.secondary" sx={{ fontSize: 12 }}>
                As respostas vêm só das suas notas, mas um modelo pode errar: confira nas fontes.
              </Typography>
            </>
          )}
          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        {usable && !showModels && <Button onClick={() => setManaging(true)}>Modelos</Button>}
        <Button onClick={onClose}>Fechar</Button>
      </DialogActions>
    </Dialog>
  );
}
