// The three doors into the vault. The password and the 24 words never
// leave this device: they are handed to Rust, which derives the keys.
import { useState, type FormEvent, type ReactNode } from "react";
import {
  Alert,
  Box,
  Button,
  Checkbox,
  FormControlLabel,
  LinearProgress,
  Link,
  Paper,
  Stack,
  TextField,
  Typography,
} from "@mui/material";
import LockOutlined from "@mui/icons-material/LockOutlined";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";

const MIN_PASSWORD = 8;

function Shell({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
  return (
    <Box sx={{ height: "100%", display: "grid", placeItems: "center", bgcolor: "background.default", p: 2, overflow: "auto" }}>
      <Paper variant="outlined" sx={{ width: "100%", maxWidth: 440, p: 4, borderRadius: 3 }}>
        <Stack direction="row" spacing={1.5} sx={{ alignItems: "center", mb: 2 }}>
          <Box sx={{ width: 36, height: 36, borderRadius: 2, bgcolor: "primary.main", color: "#fff", display: "grid", placeItems: "center" }}>
            <LockOutlined fontSize="small" />
          </Box>
          <Typography variant="h6">Quark Notes</Typography>
        </Stack>
        <Typography variant="h5" sx={{ mb: 0.5 }}>
          {title}
        </Typography>
        <Typography color="text.secondary" sx={{ mb: 3, fontSize: 14 }}>
          {subtitle}
        </Typography>
        {children}
      </Paper>
    </Box>
  );
}

/** Rough strength meter: length and variety. Only a hint; the KDF does the real work. */
export function passwordStrength(pw: string): number {
  let s = Math.min(pw.length, 20) / 20;
  const kinds = [/[a-z]/, /[A-Z]/, /\d/, /[^\w\s]/, /\s/].filter((r) => r.test(pw)).length;
  s = s * 0.7 + (kinds / 5) * 0.3;
  return Math.round(s * 100);
}

export function CreateVault({ onDone, onLink }: { onDone: () => void; onLink?: () => void }) {
  const api = useApi();
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [words, setWords] = useState<string[] | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const mismatch = pw2.length > 0 && pw !== pw2;
  const valid = pw.length >= MIN_PASSWORD && pw === pw2;

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!valid) return;
    setBusy(true);
    setError(null);
    try {
      setWords(await api.vaultCreate(pw));
      setPw("");
      setPw2("");
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  if (words) {
    return (
      <Shell title="Suas 24 palavras" subtitle="É a única forma de recuperar o cofre se você esquecer a senha. Ninguém, nem nós, consegue recuperá-lo por você.">
        <Box
          className="qn-words"
          data-testid="recovery-words"
          sx={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 1, p: 2, borderRadius: 2, bgcolor: "action.hover", mb: 2, fontSize: 14 }}
        >
          {words.map((w, i) => (
            <Box key={i} sx={{ display: "flex", gap: 1 }}>
              <Box component="span" sx={{ color: "text.secondary", width: 20, textAlign: "right" }}>
                {i + 1}
              </Box>
              <span>{w}</span>
            </Box>
          ))}
        </Box>
        <Alert severity="warning" sx={{ mb: 2 }}>
          Anote em papel e guarde em lugar seguro. Não tire foto nem salve na nuvem.
        </Alert>
        <FormControlLabel control={<Checkbox checked={saved} onChange={(e) => setSaved(e.target.checked)} />} label="Anotei as 24 palavras" />
        <Button
          fullWidth
          variant="contained"
          size="large"
          disabled={!saved}
          sx={{ mt: 2 }}
          onClick={() => {
            setWords(null);
            onDone();
          }}
        >
          Abrir o cofre
        </Button>
      </Shell>
    );
  }

  const strength = passwordStrength(pw);
  return (
    <Shell title="Crie seu cofre" subtitle="Suas notas são cifradas neste computador com uma chave derivada desta senha.">
      <form onSubmit={submit}>
        <Stack spacing={2}>
          <TextField label="Senha" type="password" autoFocus value={pw} onChange={(e) => setPw(e.target.value)} helperText={`Pelo menos ${MIN_PASSWORD} caracteres. Uma frase longa é melhor.`} />
          {pw && <LinearProgress variant="determinate" value={strength} color={strength > 66 ? "success" : strength > 40 ? "warning" : "error"} sx={{ borderRadius: 1, mt: "-8px !important" }} />}
          <TextField label="Repita a senha" type="password" value={pw2} onChange={(e) => setPw2(e.target.value)} error={mismatch} helperText={mismatch ? "As senhas não são iguais." : " "} />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="contained" size="large" disabled={!valid || busy}>
            {busy ? "Gerando chaves…" : "Criar cofre"}
          </Button>
          {onLink && (
            <Link component="button" type="button" onClick={onLink} sx={{ alignSelf: "center", fontSize: 14 }}>
              Já uso o Quark Notes em outro aparelho
            </Link>
          )}
        </Stack>
      </form>
    </Shell>
  );
}

export function Unlock({ onDone, onRecover }: { onDone: () => void; onRecover: () => void }) {
  const api = useApi();
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.vaultUnlock(pw);
      setPw("");
      onDone();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Shell title="Bem-vindo de volta" subtitle="Digite a senha para abrir o cofre.">
      <form onSubmit={submit}>
        <Stack spacing={2}>
          <TextField label="Senha" type="password" autoFocus value={pw} onChange={(e) => setPw(e.target.value)} />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="contained" size="large" disabled={!pw || busy}>
            {busy ? "Abrindo…" : "Abrir"}
          </Button>
          <Link component="button" type="button" onClick={onRecover} sx={{ alignSelf: "center", fontSize: 14 }}>
            Esqueci a senha
          </Link>
        </Stack>
      </form>
    </Shell>
  );
}

export function Recover({ onDone, onCancel }: { onDone: () => void; onCancel: () => void }) {
  const api = useApi();
  const [phrase, setPhrase] = useState("");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const count = phrase.trim().split(/\s+/).filter(Boolean).length;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.vaultRecover(phrase.trim().toLowerCase(), pw);
      setPhrase("");
      setPw("");
      onDone();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Shell title="Recuperar o cofre" subtitle="Digite as 24 palavras na ordem e escolha uma nova senha.">
      <form onSubmit={submit}>
        <Stack spacing={2}>
          <TextField label="24 palavras" multiline minRows={3} autoFocus value={phrase} onChange={(e) => setPhrase(e.target.value)} helperText={`${count} de 24`} slotProps={{ htmlInput: { className: "qn-words", spellCheck: false } }} />
          <TextField label="Nova senha" type="password" value={pw} onChange={(e) => setPw(e.target.value)} helperText={`Pelo menos ${MIN_PASSWORD} caracteres.`} />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="contained" size="large" disabled={count !== 24 || pw.length < MIN_PASSWORD || busy}>
            {busy ? "Recuperando…" : "Recuperar"}
          </Button>
          <Button onClick={onCancel}>Voltar</Button>
        </Stack>
      </form>
    </Shell>
  );
}

export function LinkDevice({ onDone, onCancel }: { onDone: () => void; onCancel: () => void }) {
  const api = useApi();
  const [server, setServer] = useState("");
  const [phrase, setPhrase] = useState("");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const count = phrase.trim().split(/\s+/).filter(Boolean).length;
  const serverOk = /^wss?:\/\/\S+$/.test(server.trim());

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.vaultLink(server.trim(), phrase.trim().toLowerCase(), pw);
      setPhrase("");
      setPw("");
      onDone();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Shell
      title="Usar um cofre que já existe"
      subtitle="Traga suas notas de outro aparelho. Lá, a sincronização precisa estar ligada no mesmo servidor."
    >
      <form onSubmit={submit}>
        <Stack spacing={2}>
          <TextField
            label="Endereço do servidor"
            placeholder="wss://sync.exemplo.com/v1/sync"
            autoFocus
            value={server}
            onChange={(e) => setServer(e.target.value)}
          />
          <TextField
            label="24 palavras do cofre"
            multiline
            minRows={3}
            value={phrase}
            onChange={(e) => setPhrase(e.target.value)}
            helperText={`${count} de 24`}
            slotProps={{ htmlInput: { className: "qn-words", spellCheck: false } }}
          />
          <TextField
            label="Senha para este aparelho"
            type="password"
            value={pw}
            onChange={(e) => setPw(e.target.value)}
            helperText={`Pelo menos ${MIN_PASSWORD} caracteres. Pode ser diferente da do outro aparelho.`}
          />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="contained" size="large" disabled={!serverOk || count !== 24 || pw.length < MIN_PASSWORD || busy}>
            {busy ? "Buscando o cofre…" : "Vincular este aparelho"}
          </Button>
          <Button onClick={onCancel}>Voltar</Button>
        </Stack>
      </form>
    </Shell>
  );
}
