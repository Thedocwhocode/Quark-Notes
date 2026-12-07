// The people this vault deals with (trust on first use, with a "verified"
// mark after comparing fingerprints) and this account's devices, where a
// lost one can be revoked.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Chip, Dialog, Switch, Tabs } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Contact, DeviceView } from "../lib/types";
import { useT } from "../i18n";

export interface TrustDialogProps {
  open: boolean;
  online: boolean;
  /** The latest device list the server sent (through a sync event). */
  devices: DeviceView[] | null;
  onClose: () => void;
}

/** Saves when the field loses focus or on Enter, only if it changed. */
function ContactName({
  contact,
  disabled,
  onSave,
}: {
  contact: Contact;
  disabled: boolean;
  onSave: (name: string) => void;
}) {
  const { t } = useT();
  const [value, setValue] = useState(contact.name);
  // Follow a new saved name during render, not in an effect: an effect also runs
  // on mount and could wipe what was typed before it ran.
  const [saved, setSaved] = useState(contact.name);
  if (saved !== contact.name) {
    setSaved(contact.name);
    setValue(contact.name);
  }
  const save = () => {
    if (value.trim() !== contact.name) onSave(value);
  };
  return (
    <input
      className="qn-inline-input"
      placeholder={t("trust:name_placeholder")}
      value={value}
      disabled={disabled}
      maxLength={60}
      aria-label={t("trust:name_aria", { fingerprint: contact.fingerprint })}
      onChange={(e) => setValue(e.target.value)}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
    />
  );
}

/** The people this vault deals with, to name and mark as verified, and this account's
 * devices, where a lost one can be revoked. */
export function TrustDialog({
  open,
  online,
  devices,
  onClose,
}: TrustDialogProps) {
  const api = useApi();
  const { t, fmt } = useT();
  const when = (ms: number): string =>
    ms > 0
      ? fmt.date(ms, {
          dateStyle: "short",
          timeStyle: "short",
        })
      : t("trust:never");
  const [tab, setTab] = useState<"contacts" | "devices">("contacts");
  const [contacts, setContacts] = useState<Contact[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // The list on screen when a fresh one was asked for. Until the server's
  // answer replaces it, that old list (maybe from before a restore) stays
  // hidden, so a "revoked" row is never read as the server's word. A
  // request that fails ends the wait (`failed`): the error shows with the
  // refresh button, and the old list stays hidden.
  const devicesNow = useRef(devices);
  devicesNow.current = devices;
  const [stale, setStale] = useState<{ list: DeviceView[] | null; failed: boolean } | null>(null);
  const fresh = !stale || devices !== stale.list;
  // Which request is the latest, so an older one that fails late does not
  // end the wait for a newer one.
  const asked = useRef(0);

  const refreshDevices = useCallback(() => {
    if (!online) return;
    const n = ++asked.current;
    setStale({ list: devicesNow.current, failed: false });
    api.devicesList().catch((e) => {
      setError(errorText(e));
      if (asked.current === n) setStale((s) => (s ? { ...s, failed: true } : s));
    });
  }, [api, online]);

  useEffect(() => {
    if (!open) return;
    setError(null);
    api.contacts().then(setContacts, (e) => setError(errorText(e)));
    refreshDevices();
  }, [api, open, refreshDevices]);

  const act = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="sm"
      title={t("trust:title")}
      contentStyle={{ minHeight: 300 }}
      actions={
        <>
          {tab === "devices" && (
            <Button disabled={!online} onClick={refreshDevices}>
              {t("trust:refresh")}
            </Button>
          )}
          <div style={{ flex: 1 }}/>
          <Button onClick={onClose}>{t("trust:close")}</Button>
        </>
      }
    >
        <Tabs value={tab === "contacts" ? 0 : 1} onChange={(i) => {
          setTab(i === 0 ? "contacts" : "devices");
          // Opening the devices tab asks the server again, as the button does.
          if (i === 1) refreshDevices();
        }} tabs={[t("trust:tab_contacts"), t("trust:tab_devices")]} />
        {tab === "contacts" ? (
          <>
            <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
              {t("trust:contacts_intro")}
            </p>
            {contacts.length === 0 ? (
              <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>
                {t("trust:no_contacts")}
              </p>
            ) : (
              <div role="list" className="qn-rows">
                {contacts.map((c) => (
                  <div role="listitem" className="qn-row" key={c.code}>
                    <div className="qn-row-main">
                      <ContactName
                        contact={c}
                        disabled={busy}
                        onSave={(name) => act(async () => setContacts(await api.contactName(c.code, name)))}
                      />
                      <div className="qn-row-meta">
                        <span>{c.fingerprint}</span>
                        {c.verified ? <Chip tone="success" label={t("trust:verified")} /> : <Chip label={t("trust:unverified")} />}
                        <span>{t("trust:since", { date: when(c.first_seen) })}</span>
                      </div>
                    </div>
                    <Switch
                      checked={c.verified}
                      disabled={busy}
                      aria-label={t("trust:verified_aria", { fingerprint: c.fingerprint })}
                      onChange={(on) => act(async () => setContacts(await api.contactVerify(c.code, on)))}
                    />
                  </div>
                ))}
              </div>
            )}
          </>
        ) : (
          <>
            <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
              {t("trust:devices_intro")}
            </p>
            {!online && (
              <Alert severity="info">
                {t("trust:devices_offline")}
              </Alert>
            )}
            {online && (!devices || !fresh) && !stale?.failed && (
              <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>{t("trust:loading")}</p>
            )}
            {devices && fresh && (
              <div role="list" className="qn-rows">
                {devices.map((d) => (
                  <div role="listitem" className="qn-row" key={d.id}>
                    <div className="qn-row-main" style={{ opacity: d.revoked ? 0.6 : 1 }}>
                      <code>{d.id.slice(0, 16)}…</code>
                      <div className="qn-row-meta">{t("trust:device_meta", { created: when(d.created_at), seen: when(d.last_seen) })}</div>
                      {/* Known here but gone from a server restored from an
                          older backup: still revocable (the server keeps it). */}
                      {!d.on_server && <div className="qn-row-meta">{t("trust:off_server")}</div>}
                    </div>
                    {d.this_device ? (
                      <Chip tone="primary" label={t("trust:this_device")} />
                    ) : d.revoked ? (
                      <Chip label={t("trust:revoked")} />
                    ) : (
                      <Button tone="error" disabled={busy || !online} onClick={() => act(() => api.deviceRevoke(d.id))}>
                        {t("trust:revoke")}
                      </Button>
                    )}
                  </div>
                ))}
              </div>
            )}
          </>
        )}
        {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
