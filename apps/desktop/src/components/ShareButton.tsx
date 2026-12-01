// The visible way into sharing, beside a note's own toolbar (the list's
// right-click menu has it too, but few people look there).
import { IconButton, Tooltip } from "../ui";
import { useT } from "../i18n";

export function ShareButton({ onClick }: { onClick: () => void }) {
  const { t } = useT();
  return (
    <Tooltip title={t("share:share_note")}>
      <IconButton size="small" label={t("share:share_note")} icon="person_add" onClick={onClick} style={{ flexShrink: 0 }} />
    </Tooltip>
  );
}
