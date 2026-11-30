// Placeholder until the Rust/WASM canvas lands (next milestone).
import { Box, Typography } from "@mui/material";
import type { NoteSummary } from "../lib/types";

export function CanvasEditor({ noteId }: { noteId: string; onSummary: (n: NoteSummary) => void }) {
  return (
    <Box sx={{ m: "auto", textAlign: "center", color: "text.secondary" }} data-note={noteId}>
      <Typography sx={{ fontWeight: 650 }}>Quadro</Typography>
      <Typography sx={{ fontSize: 14 }}>O canvas infinito chega na próxima etapa.</Typography>
    </Box>
  );
}
