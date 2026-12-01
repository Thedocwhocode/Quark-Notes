// The visible way into sharing, beside a note's own toolbar (the list's
// right-click menu has it too, but few people look there).
import { Tooltip } from "@mui/material";
import { IconButton } from "../ui";

export function ShareButton({ onClick }: { onClick: () => void }) {
  return (
    <Tooltip title="Compartilhar esta nota">
      <IconButton size="small" label="Compartilhar esta nota" icon="person_add" onClick={onClick} style={{ flexShrink: 0 }} />
    </Tooltip>
  );
}
