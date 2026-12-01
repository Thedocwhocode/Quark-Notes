import { useCallback, useEffect, useMemo, useState } from "react";
import { CssBaseline, ThemeProvider, Box } from "@mui/material";
import { makeTheme } from "./theme";
import { applyTokens, Progress } from "./ui";
import type { Api } from "./lib/api";
import { ApiContext } from "./lib/context";
import type { VaultStatus } from "./lib/types";
import { CreateVault, LinkDevice, Recover, Unlock } from "./screens/Vault";
import { WorkspaceScreen } from "./screens/Workspace";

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

export function App({ api }: { api: Api }) {
  const dark = usePrefersDark();
  const theme = useMemo(() => makeTheme(dark ? "dark" : "light"), [dark]);
  const [status, setStatus] = useState<VaultStatus | null>(null);
  const [recovering, setRecovering] = useState(false);
  const [linking, setLinking] = useState(false);

  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    applyTokens(dark);
  }, [dark]);

  const refresh = useCallback(() => {
    api.vaultStatus().then(setStatus, () => setStatus("none"));
  }, [api]);
  useEffect(refresh, [refresh]);

  let screen;
  if (status === null) {
    screen = (
      <Box sx={{ height: "100%", display: "grid", placeItems: "center" }}>
        <Progress kind="circular" size={28} aria-label="Carregando" />
      </Box>
    );
  } else if (status === "none") {
    screen = linking ? (
      <LinkDevice onDone={() => { setLinking(false); setStatus("unlocked"); }} onCancel={() => setLinking(false)} />
    ) : (
      <CreateVault onDone={() => setStatus("unlocked")} onLink={() => setLinking(true)} />
    );
  } else if (status === "locked") {
    screen = recovering ? (
      <Recover onDone={() => { setRecovering(false); setStatus("unlocked"); }} onCancel={() => setRecovering(false)} />
    ) : (
      <Unlock onDone={() => setStatus("unlocked")} onRecover={() => setRecovering(true)} />
    );
  } else {
    screen = <WorkspaceScreen onLocked={() => setStatus("locked")} />;
  }

  return (
    <ApiContext.Provider value={api}>
      <ThemeProvider theme={theme}>
        <CssBaseline />
        {screen}
      </ThemeProvider>
    </ApiContext.Provider>
  );
}
