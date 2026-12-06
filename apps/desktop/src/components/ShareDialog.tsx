// Shares one note with other people by their share codes, lists who already
// has it and what each may do, and folds the server's copy of its history.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, IconButton, Segmented, Select, TextField, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Member, NoteSummary, Role } from "../lib/types";
import { useT } from "../i18n";

/** Shares `note` with people by share code, lists who has it and their role, and folds
 * the server's history of it. Changing anything needs sync online. A new `version`
 * (bumped when a sync may have changed who has it) reads the list again. */
export function ShareDialog({
  note,
  online,
  version,
  onClose,
}: {
  note: NoteSummary | null;
  online: boolean;
  version: number;
  onClose: () => void;
}) {
  const api = useApi();
  const { t } = useT();
  const roleLabel: Record<Role, string> = {
    editor: t("share:role_editor"),
    reader: t("share:role_reader"),
  };
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [role, setRole] = useState<Role>("editor");
  const [members, setMembers] = useState<Member[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!note) return;
    setCode("");
    setName("");
    setRole("editor");
    setError(null);
    setNotice(null);
    api.noteMembers(note.id).then(setMembers, (e) => setError(errorText(e)));
  }, [api, note]);

  // Something synced that may change who has the note (an invite that waited
  // for a key card went out, a person added on another device): the list is
  // read again, keeping what is being typed. The note comes from a ref so that
  // opening another note reads it once, above.
  const noteRef = useRef(note);
  noteRef.current = note;
  useEffect(() => {
    const id = noteRef.current?.id;
    if (!id || version === 0) return;
    let alive = true;
    api.noteMembers(id).then(
      (m) => alive && noteRef.current?.id === id && setMembers(m),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, version]);

  const run = async (f: () => Promise<Member[]>, after?: string) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      setMembers(await f());
      setCode("");
      setName("");
      if (after) setNotice(after);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  // Forgets the note's earlier versions: here at once, and on the server
  // with the next sync (offline too, the server's copy just waits).
  const forgetVersions = async () => {
    if (!note) return;
    setBusy(true);
    setError(null);
    try {
      await api.noteForgetVersions(note.id);
      setNotice(t("share:versions_forgotten"));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={!!note}
      onClose={onClose}
      size="sm"
      title={t("share:title", { title: note?.title || t("notes:untitled") })}
      contentStyle={{ gap: 16 }}
      actions={
        <>
          <Tooltip title={t("share:forget_versions_hint")}>
            <span>
              <Button disabled={busy} onClick={forgetVersions}>
                {t("share:forget_versions")}
              </Button>
            </span>
          </Tooltip>
          <div style={{ flex: 1 }}/>
          <Button onClick={onClose}>{t("share:close")}</Button>
        </>
      }
    >
        <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("share:intro")}
        </p>
        {!online && (
          <Alert severity="info">
            {t("share:offline")}
          </Alert>
        )}
        <form style={{ display: "flex", flexDirection: "column", gap: 8 }}


          onSubmit={(e) => {
            e.preventDefault();
            if (!note || !code.trim()) return;
            const c = code.trim();
            void run(async () => {
              const shared = await api.noteShare(note.id, c, role);
              if (!name.trim()) return shared;
              await api.contactName(c, name);
              return api.noteMembers(note.id);
            });
          }}>
          <div style={{ display: "flex", gap: 8 }}>
            <TextField
              label={t("share:code_label")}
              placeholder="qn1:…" // i18n-ignore: the code's own prefix
              value={code}
              onValue={setCode}
              disabled={busy || !online}
            />
            <Button
              type="submit"
              variant="filled"
              disabled={busy || !online || !code.trim()}
              style={{ alignSelf: "center" }}
            >
              {t("share:submit")}
            </Button>
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <TextField
            label={t("share:name_label")}
            placeholder={t("share:name_placeholder")}
            value={name}
            onValue={setName}
            maxLength={60}
            style={{ flex: 1 }}
            disabled={busy || !online}
          />
          <Segmented<Role>
            value={role}
            onChange={setRole}
            aria-label={t("share:role_aria")}
            options={(["editor", "reader"] as Role[]).map((r) => ({ value: r, text: roleLabel[r], disabled: busy || !online }))}
          />
          </div>
        </form>
        <div>
          <p className="qn-text" style={{ fontWeight: 650, fontSize: 14 }}>
            {t("share:with_access")}
          </p>
          {members.length === 0 ? (
            <p className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)", marginTop: 4 }}>
              {t("share:only_you")}
            </p>
          ) : (
            <div role="list" className="qn-rows">
              {members.map((m) => (
                <div role="listitem" className="qn-row" key={m.code}>
                  <div className="qn-row-main">
                    <span>{m.name || t("share:no_name")}</span>
                    <span className="qn-row-meta">{t("share:fingerprint", { fingerprint: m.fingerprint })}</span>
                    {m.waiting && <span className="qn-row-meta">{t("share:waiting")}</span>}
                  </div>
                  <Select<Role>
                    dense
                    value={m.role}
                    disabled={busy || !online}
                    aria-label={t("share:member_role_aria", { name: m.name || m.fingerprint })}
                    options={(["editor", "reader"] as Role[]).map((r) => ({ value: r, label: roleLabel[r] }))}
                    onChange={(r) => note && run(() => api.noteSetRole(note.id, m.code, r))}
                  />
                  <Tooltip title={t("share:remove_hint")}>
                    <span>
                      <IconButton
                        label={t("share:unshare")}
                        icon="person_remove"
                        disabled={busy || !online}
                        onClick={() =>
                          note &&
                          run(
                            () => api.noteUnshare(note.id, m.code),
                            t("share:removed"),
                          )
                        }
                      />
                    </span>
                  </Tooltip>
                </div>
              ))}
            </div>
          )}
          <p className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
            {t("share:remove_note")}
          </p>
        </div>
        {notice && <Alert severity="success">{notice}</Alert>}
        {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
