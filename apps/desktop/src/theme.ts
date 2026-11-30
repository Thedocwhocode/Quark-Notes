import { createTheme } from "@mui/material/styles";

const sans = '"Inter Variable", "Inter", system-ui, -apple-system, "Segoe UI", sans-serif';

export function makeTheme(mode: "light" | "dark") {
  const light = mode === "light";
  return createTheme({
    palette: {
      mode,
      primary: { main: light ? "#c8462b" : "#ef7a5c" },
      secondary: { main: light ? "#3f5bb8" : "#8ea6f5" },
      background: { default: light ? "#fbfaf8" : "#16171a", paper: light ? "#ffffff" : "#1d1e22" },
      text: { primary: light ? "#24262b" : "#e7e5e1", secondary: light ? "#6c6f76" : "#9a9ca3" },
      divider: light ? "rgba(36,38,43,0.09)" : "rgba(255,255,255,0.08)",
    },
    shape: { borderRadius: 8 },
    typography: {
      fontFamily: sans,
      button: { textTransform: "none", fontWeight: 600 },
      h5: { fontWeight: 700, letterSpacing: "-0.01em" },
      h6: { fontWeight: 650, letterSpacing: "-0.01em" },
    },
    components: {
      MuiButtonBase: { defaultProps: { disableRipple: true } },
      MuiTooltip: {
        defaultProps: { arrow: true, enterDelay: 400 },
        styleOverrides: { tooltip: { fontSize: 12, lineHeight: 1.4, maxWidth: 260 } },
      },
      MuiPaper: { styleOverrides: { root: { backgroundImage: "none" } } },
      MuiListItemButton: { styleOverrides: { root: { borderRadius: 6 } } },
      MuiMenu: { styleOverrides: { paper: { border: `1px solid ${light ? "rgba(36,38,43,0.09)" : "rgba(255,255,255,0.08)"}` } } },
    },
  });
}
