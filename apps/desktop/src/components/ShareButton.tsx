// The visible way into sharing, beside a note's own toolbar (the list's
// right-click menu has it too, but few people look there), and the other
// buttons that sit beside it.
import { IconButton, Tooltip, type IconName } from "../ui";
import { useT } from "../i18n";

/** One icon button on a note's toolbar, with its label as the tooltip. */
function NoteToolButton({ label, icon, onClick, disabled }: { label: string; icon: IconName; onClick: () => void; disabled?: boolean }) {
  return (
    <Tooltip title={label}>
      <IconButton size="small" label={label} icon={icon} disabled={disabled} onClick={onClick} style={{ flexShrink: 0 }} />
    </Tooltip>
  );
}

/** The share button on a note's toolbar. */
export function ShareButton({ onClick }: { onClick: () => void }) {
  const { t } = useT();
  return <NoteToolButton label={t("share:share_note")} icon="person_add" onClick={onClick} />;
}

/** "Traduzir nota", beside the share button. */
export function TranslateButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  const { t } = useT();
  return <NoteToolButton label={t("translate:button")} icon="translate" onClick={onClick} disabled={disabled} />;
}

/** "Assistente", beside the share button: opens the text tools. */
export function AssistantButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  const { t } = useT();
  return <NoteToolButton label={t("tools:button")} icon="wand_stars" onClick={onClick} disabled={disabled} />;
}

/** "Conferir referências", beside the share button: checks the note's `.cite` calls. */
export function CiteCheckButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  const { t } = useT();
  return <NoteToolButton label={t("citecheck:button")} icon="format_quote" onClick={onClick} disabled={disabled} />;
}

/** "O que o servidor vê", beside the share button: opens the playground. */
export function PlaygroundButton({ onClick }: { onClick: () => void }) {
  const { t } = useT();
  return <NoteToolButton label={t("playground:button")} icon="visibility" onClick={onClick} />;
}

/** "O que o servidor vê" and the share button, each only when its action is
 * given: the end of every note's toolbar. */
export function NoteShareButtons({ onShare, onPlayground }: { onShare?: () => void; onPlayground?: () => void }) {
  return (
    <>
      {onPlayground && <PlaygroundButton onClick={onPlayground} />}
      {onShare && <ShareButton onClick={onShare} />}
    </>
  );
}
