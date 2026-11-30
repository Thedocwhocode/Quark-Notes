// Changing the vault password. The current one is asked first, so a
// computer left unlocked cannot have its password swapped by whoever sits
// down at it (the same re-authentication MedGap and Vaga Zero ask for).
// The 24 words do not change: they still open the vault afterwards.
import { useEffect, useState, type FormEvent } from "react";
import { Alert, Button, Dialog, DialogActions, DialogContent, DialogTitle, Stack, Typography } from "@mui/material";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { NewPasswordField, PasswordField, usePasswordCheck } from "./PasswordFields";

export function ChangePasswordDialog({ open, onClose, onChanged }: { open: boolean; onClose: () => void; onChanged: () => void }) {
  const api = useApi();
  const [current, setCurrent] = useState("");
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const check = usePasswordCheck(pw);

  useEffect(() => {
    if (!open) {
      setCurrent("");
      setPw("");
      setPw2("");
      setError(null);
    }
  }, [open]);

  const mismatch = pw2.length > 0 && pw !== pw2;
  const valid = !!current && !!check?.ok && pw === pw2;

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!valid) return;
    setBusy(true);
    setError(null);
    try {
      await api.changePassword(current, pw);
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog open={open} onClose={busy ? undefined : onClose} maxWidth="xs" fullWidth>
      <form onSubmit={submit}>
        <DialogTitle>Trocar a senha</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <Typography color="text.secondary" sx={{ fontSize: 14 }}>
              Vale só para este aparelho. As 24 palavras continuam as mesmas.
            </Typography>
            <PasswordField label="Senha atual" autoComplete="current-password" autoFocus value={current} onChange={(e) => setCurrent(e.target.value)} />
            <NewPasswordField label="Nova senha" value={pw} onChange={setPw} check={check} />
            <PasswordField
              label="Repita a nova senha"
              autoComplete="new-password"
              value={pw2}
              onChange={(e) => setPw2(e.target.value)}
              error={mismatch}
              helperText={mismatch ? "As senhas não são iguais." : " "}
            />
            {error && <Alert severity="error">{error}</Alert>}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={onClose} disabled={busy}>
            Cancelar
          </Button>
          <Button type="submit" variant="contained" disabled={!valid || busy}>
            {busy ? "Trocando…" : "Trocar senha"}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
