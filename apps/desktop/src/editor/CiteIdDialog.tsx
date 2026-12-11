import { useState } from "react";
import { Alert, Button, Dialog, Progress } from "../ui";
import { useT } from "../i18n";
import { errorText, type Api } from "../lib/api";
import type { CitedReference } from "../lib/types";
import { ID_SERVICE_NAME, citeText, forgetCiteToken, replaceCiteToken, type CiteAsk } from "./citeById";
import type { EditorView } from "@codemirror/view";

export interface CiteIdDialogProps {
  /** The lookup waiting on the person's yes, or null when none is. */
  ask: CiteAsk | null;
  api: Pick<Api, "referenceCiteId">;
  getView: () => EditorView | null;
  onClose: () => void;
  /**
   * What happened, said in a notice (cited, or made and cited), with the
   * reference itself: `cited.added` says a new reference note was made.
   */
  onCited: (message: string, cited: CitedReference) => void;
}

/**
 * Asks, every time, before an identifier typed as `@doi:` or `@pmid:` is
 * sent to a service. It names the identifier and the service and says what
 * leaves the computer; nothing is sent until the person says yes. On yes
 * the reference is made (or found, when it appeared meanwhile) and the
 * typed token becomes `.cite {key}`, when it is still where it was. A
 * failure stays in the dialog, for another try or "Agora não".
 */
export function CiteIdDialog({ ask, api, getView, onClose, onCited }: CiteIdDialogProps) {
  const { t } = useT();
  const [busy, setBusy] = useState(false);
  // A failure belongs to the lookup it came from: another one starts clean.
  const [failure, setFailure] = useState<{ ask: CiteAsk; text: string } | null>(null);
  const failed = failure && failure.ask === ask ? failure.text : null;
  const service = ask ? ID_SERVICE_NAME[ask.service] : "";
  const label = ask ? `${ask.kind.toUpperCase()} ${ask.id}` : "";

  const close = () => {
    const view = getView();
    if (view) forgetCiteToken(view);
    onClose();
  };

  const say = (cited: CitedReference, placed: boolean) => {
    if (!placed) return t("editor:cite_moved", { key: cited.key, cite: citeText(cited.key) });
    return cited.added ? t("editor:cite_added", { key: cited.key }) : t("editor:cite_done", { key: cited.key });
  };

  const send = async () => {
    if (!ask || busy) return;
    setBusy(true);
    setFailure(null);
    try {
      const cited = await api.referenceCiteId(ask.kind, ask.id, ask.service);
      const view = getView();
      const placed = !!view && replaceCiteToken(view, ask.token, cited.key);
      onCited(say(cited, placed), cited);
      onClose();
    } catch (e) {
      setFailure({ ask, text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={!!ask}
      onClose={busy ? undefined : close}
      size="xs"
      title={t("editor:cite_ask_title")}
      actions={
        <>
          <Button onClick={close} disabled={busy}>
            {t("editor:cite_ask_no")}
          </Button>
          <Button variant="filled" onClick={() => void send()} disabled={busy}>
            {t("editor:cite_ask_yes", { service })}
          </Button>
        </>
      }
    >
      <p className="qn-text" style={{ margin: 0, overflowWrap: "anywhere" }}>
        {t("editor:cite_ask", { id: label, service })}
      </p>
      {busy && <Progress aria-label={t("editor:cite_busy", { service })} />}
      {failed && <Alert severity="error">{failed}</Alert>}
    </Dialog>
  );
}
