// The three doors into the vault. The password and the 24 words never
// leave this device: they are handed to Rust, which derives the keys.
import { useState, type FormEvent, type ReactNode } from "react";
import { Alert, Button, Checkbox, Icon, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { NewPasswordField, PasswordField, usePasswordCheck } from "../components/PasswordFields";

function Shell({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
  return (
    <div style={{ height: "100%", display: "grid", placeItems: "center", background: "var(--md-sys-color-surface)", padding: 16, overflow: "auto" }}>
      <div className="qn-paper qn-outline" style={{ width: "100%", maxWidth: 440, padding: 32, borderRadius: 24 }}>
        <div style={{ display: "flex", flexDirection: "row", gap: 12, alignItems: "center", marginBottom: 16 }}>
          <div style={{ width: 36, height: 36, borderRadius: 16, background: "var(--md-sys-color-primary)", color: "#fff", display: "grid", placeItems: "center" }}>
            <Icon name="lock" />
          </div>
          <p className="qn-title">Quark Notes</p>
        </div>
        <p className="qn-headline" style={{ marginBottom: 4 }}>
          {title}
        </p>
        <p className="qn-text qn-muted" style={{ marginBottom: 24, fontSize: 14 }}>
          {subtitle}
        </p>
        {children}
      </div>
    </div>
  );
}

export function CreateVault({ onDone, onLink }: { onDone: () => void; onLink?: () => void }) {
  const api = useApi();
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [words, setWords] = useState<string[] | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const check = usePasswordCheck(pw);
  const mismatch = pw2.length > 0 && pw !== pw2;
  const valid = !!check?.ok && pw === pw2;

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
        <div className="qn-words" style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 8, padding: 16, borderRadius: 16, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)", marginBottom: 16, fontSize: 14 }}

          data-testid="recovery-words">
          {words.map((w, i) => (
            <div style={{ display: "flex", gap: 8 }} key={i}>
              <span style={{ color: "var(--md-sys-color-on-surface-variant)", width: 20, textAlign: "right" }}>
                {i + 1}
              </span>
              <span>{w}</span>
            </div>
          ))}
        </div>
        <Alert style={{ marginBottom: 16 }} severity="warning">
          Anote em papel e guarde em lugar seguro. Não tire foto nem salve na nuvem.
        </Alert>
        <Checkbox checked={saved} onChange={setSaved} label="Anotei as 24 palavras" />
        <Button
          variant="filled"
          disabled={!saved}
          style={{ width: "100%", marginTop: 16 }}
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

  return (
    <Shell title="Crie seu cofre" subtitle="Suas notas são cifradas neste computador com uma chave derivada desta senha.">
      <form onSubmit={submit}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <NewPasswordField autoFocus value={pw} onChange={setPw} check={check} />
          <PasswordField label="Repita a senha" autoComplete="new-password" value={pw2} onValue={setPw2} error={mismatch} helperText={mismatch ? "As senhas não são iguais." : " "} />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="filled" disabled={!valid || busy}>
            {busy ? "Gerando chaves…" : "Criar cofre"}
          </Button>
          {onLink && (
            <Button onClick={onLink} style={{ alignSelf: "center" }}>
              Já uso o Quark Notes em outro aparelho
            </Button>
          )}
        </div>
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
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <PasswordField label="Senha" autoComplete="current-password" autoFocus value={pw} onValue={setPw} />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="filled" disabled={!pw || busy}>
            {busy ? "Abrindo…" : "Abrir"}
          </Button>
          <Button onClick={onRecover} style={{ alignSelf: "center" }}>
            Esqueci a senha
          </Button>
        </div>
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
  const check = usePasswordCheck(pw);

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
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <TextField label="24 palavras" multiline rows={3} autoFocus mono value={phrase} onValue={setPhrase} helperText={`${count} de 24`} spellCheck={false} autoComplete="off" />
          <NewPasswordField label="Nova senha" value={pw} onChange={setPw} check={check} />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="filled" disabled={count !== 24 || !check?.ok || busy}>
            {busy ? "Recuperando…" : "Recuperar"}
          </Button>
          <Button onClick={onCancel}>Voltar</Button>
        </div>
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
  const check = usePasswordCheck(pw);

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
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <TextField
            label="Endereço do servidor"
            placeholder="wss://sync.exemplo.com/v1/sync"
            autoFocus
            value={server}
            onValue={setServer}
          />
          <TextField
            label="24 palavras do cofre"
            multiline
            rows={3}
            mono
            value={phrase}
            onValue={setPhrase}
            helperText={`${count} de 24`}
            spellCheck={false}
            autoComplete="off"
          />
          <NewPasswordField
            label="Senha para este aparelho"
            value={pw}
            onChange={setPw}
            check={check}
            help="Pelo menos 12 caracteres. Pode ser diferente da do outro aparelho."
          />
          {error && <Alert severity="error">{error}</Alert>}
          <Button type="submit" variant="filled" disabled={!serverOk || count !== 24 || !check?.ok || busy}>
            {busy ? "Buscando o cofre…" : "Vincular este aparelho"}
          </Button>
          <Button onClick={onCancel}>Voltar</Button>
        </div>
      </form>
    </Shell>
  );
}
