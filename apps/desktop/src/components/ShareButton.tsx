// The visible way into sharing, beside a note's own toolbar (the list's
// right-click menu has it too, but few people look there).
import { IconButton, Tooltip } from "../ui";
import { useT } from "../i18n";

/** The share button on a note's toolbar. */
export function ShareButton({ onClick }: { onClick: () => void }) {
  const { t } = useT();
  return (
    <Tooltip title={t("share:share_note")}>
      <IconButton size="small" label={t("share:share_note")} icon="person_add" onClick={onClick} style={{ flexShrink: 0 }} />
    </Tooltip>
  );
}

/** "Traduzir nota", beside the share button. */
export function TranslateButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  const { t } = useT();
  return (
    <Tooltip title={t("translate:button")}>
      <IconButton size="small" label={t("translate:button")} icon="translate" disabled={disabled} onClick={onClick} style={{ flexShrink: 0 }} />
    </Tooltip>
  );
}

/** "Assistente", beside the share button: opens the text tools. */
export function AssistantButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  const { t } = useT();
  return (
    <Tooltip title={t("tools:button")}>
      <IconButton size="small" label={t("tools:button")} icon="wand_stars" disabled={disabled} onClick={onClick} style={{ flexShrink: 0 }} />
    </Tooltip>
  );
}
