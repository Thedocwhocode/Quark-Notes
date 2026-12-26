// The search bar of the PDF reader: the words, how many times they are in
// the file and on which one the person is, and the ways on, back and out.
import type { KeyboardEvent, Ref } from "react";
import { IconButton, TextField, Tooltip } from "../ui";
import { useT } from "../i18n";
import type { Find } from "./useFind";

/** Longer than any passage worth looking for; what is pasted past it is cut.
 * Not the field's own limit, which would print a counter under it. */
const MAX_QUERY = 200;

/** The bar for `find`. Enter goes to the next match, Shift+Enter to the one
 * before. `ref` is the field. */
export function FindBar({
  find,
  query,
  onQuery,
  onClose,
  ref,
}: {
  find: Find;
  query: string;
  onQuery: (query: string) => void;
  onClose: () => void;
  ref: Ref<HTMLElement>;
}) {
  const { t } = useT();
  const { total, position, searching, noText, unread, step } = find;

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
    e.preventDefault();
    step(e.shiftKey ? -1 : 1);
  };

  const said = () => {
    if (!query.trim()) return "";
    if (total > 0) return searching ? t("pdf:find_so_far", { at: position, total }) : t("pdf:find_count", { at: position, total });
    if (searching) return t("pdf:find_searching");
    return noText ? t("pdf:find_no_text") : t("pdf:find_none");
  };

  return (
    <div className="qn-pdf-findbar" role="search">
      <TextField ref={ref} type="search" label={t("pdf:find")} value={query} onValue={(typed) => onQuery(typed.slice(0, MAX_QUERY))} autoComplete="off" spellCheck={false} onKeyDown={onKeyDown} />
      <Tooltip title={t("pdf:find_previous")}>
        <IconButton icon="keyboard_arrow_up" label={t("pdf:find_previous")} disabled={total === 0} onClick={() => step(-1)} />
      </Tooltip>
      <Tooltip title={t("pdf:find_next")}>
        <IconButton icon="keyboard_arrow_down" label={t("pdf:find_next")} disabled={total === 0} onClick={() => step(1)} />
      </Tooltip>
      <span className="qn-text" role="status" aria-busy={searching}>
        {said()}
        {!searching && unread > 0 && ` ${t("pdf:find_unread", { count: unread })}`}
      </span>
      <span style={{ marginInlineStart: "auto" }}>
        <Tooltip title={t("pdf:find_close")}>
          <IconButton icon="close" label={t("pdf:find_close")} onClick={onClose} />
        </Tooltip>
      </span>
    </div>
  );
}
