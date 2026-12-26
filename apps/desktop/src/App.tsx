import { useCallback, useEffect, useState } from "react";
import { applyTokens, DarkContext, Progress } from "./ui";
import type { Api } from "./lib/api";
import { ApiContext } from "./lib/context";
import { useT } from "./i18n";
import { useNoticeZone } from "./lib/reminders";
import type { AccountDeleteReport, VaultStatus } from "./lib/types";
import { AccountDeleted, CreateVault, LinkDevice, Recover, Unlock, WordsLeft } from "./screens/Vault";
import { WorkspaceScreen, type LockedWhy } from "./screens/Workspace";

/** Whether the system asks for a dark theme, following it when it changes. */
function usePrefersDark(): boolean {
  const query = typeof window !== "undefined" && window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
  const [dark, setDark] = useState(query?.matches ?? false);
  useEffect(() => {
    if (!query) return;
    const on = (e: MediaQueryListEvent) => setDark(e.matches);
    query.addEventListener("change", on);
    return () => query.removeEventListener("change", on);
  }, [query]);
  return dark;
}

/** The app's root: picks the screen from the vault's status (create or link, unlock or
 * recover, the 24 words left to check, or the workspace) and gives every screen the API and the theme. */
export function App({ api }: { api: Api }) {
  const { t, locale } = useT();
  const dark = usePrefersDark();
  useNoticeZone(api, locale);
  const [status, setStatus] = useState<VaultStatus | null>(null);
  const [recovering, setRecovering] = useState(false);
  const [linking, setLinking] = useState(false);
  // The vault closed by itself for being unused: the unlock screen says so.
  const [closedWhy, setClosedWhy] = useState<LockedWhy | null>(null);
  // "Apagar a conta" just erased the vault: what it did shows before the
  // first screen.
  const [deleted, setDeleted] = useState<AccountDeleteReport | null>(null);

  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    applyTokens(dark);
  }, [dark]);

  const refresh = useCallback(() => {
    api.vaultStatus().then(setStatus, () => setStatus("none"));
  }, [api]);
  useEffect(refresh, [refresh]);

  const locked = (why?: LockedWhy) => {
    setClosedWhy(why ?? null);
    setStatus("locked");
  };

  let screen;
  if (deleted) {
    screen = (
      <AccountDeleted
        report={deleted}
        onDone={() => {
          // What is on disk decides the next screen: a vault whose own
          // files could not all go still reads as there.
          setDeleted(null);
          refresh();
        }}
      />
    );
  } else if (status === null) {
    // Dark like the brand's picture that opens the app, and like the window
    // before it (backgroundColor in tauri.conf.json): no white flash between.
    screen = (
      <div className="qn-starting">
        <Progress kind="circular" size={28} aria-label={t("app:loading")} />
      </div>
    );
  } else if (status === "none") {
    screen = linking ? (
      <LinkDevice onDone={() => { setLinking(false); setStatus("unlocked"); }} onCancel={() => setLinking(false)} />
    ) : (
      <CreateVault onDone={() => setStatus("unlocked")} onLocked={() => locked("idle")} onLink={() => setLinking(true)} />
    );
  } else if (status === "locked") {
    screen = recovering ? (
      <Recover onDone={() => { setRecovering(false); setStatus("unlocked"); }} onCancel={() => setRecovering(false)} />
    ) : (
      <Unlock
        notice={closedWhy === "idle" ? t("vault:closed_idle") : closedWhy === "update" ? t("vault:closed_update") : null}
        onDone={(now) => {
          setClosedWhy(null);
          setStatus(now);
        }}
        onRecover={() => setRecovering(true)}
      />
    );
  } else if (status === "words_unchecked") {
    screen = <WordsLeft onDone={() => setStatus("unlocked")} onLocked={() => locked("idle")} />;
  } else {
    screen = (
      <WorkspaceScreen
        onLocked={locked}
        onDeleted={(report) => {
          setDeleted(report);
          setStatus(null);
        }}
      />
    );
  }

  return (
    <ApiContext.Provider value={api}>
      <DarkContext.Provider value={dark}>{screen}</DarkContext.Provider>
    </ApiContext.Provider>
  );
}
