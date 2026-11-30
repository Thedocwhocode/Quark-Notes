// The visible way into sharing, beside a note's own toolbar (the list's
// right-click menu has it too, but few people look there).
import { IconButton, Tooltip } from "@mui/material";
import PersonAddAltOutlined from "@mui/icons-material/PersonAddAltOutlined";

export function ShareButton({ onClick }: { onClick: () => void }) {
  return (
    <Tooltip title="Compartilhar esta nota">
      <IconButton
        size="small"
        aria-label="Compartilhar esta nota"
        onClick={onClick}
        sx={{ flexShrink: 0 }}
      >
        <PersonAddAltOutlined sx={{ fontSize: 19 }} />
      </IconButton>
    </Tooltip>
  );
}
