// The notice an export shows when it left sensitive articles or references
// out (phase 20, deliverable 8b2b). A file or a copy leaves the vault for
// good, so what comes from a sensitive note goes in only when the person
// says so, here, after seeing what was left out: like a sealed envelope
// kept out of the parcel until you hand it over yourself.
import { useEffect, useRef, useState } from "react";
import { Alert, Button } from "../ui";
import { useT } from "../i18n";
import { useSensitiveOpen, useSensitiveUnlock } from "../lib/sensitive";
import { SensitiveLock } from "./SensitiveLock";

export interface GuardedLeftOutProps {
  /** What was left out, in words ("2 referências de notas sensíveis ficaram de fora."). */
  text: string;
  /** Exports again with what was left out, once the person said yes. */
  onInclude: () => void;
  /** An export runs: the button waits. */
  busy?: boolean;
}

/** Says what an export left out and offers to put it in. With the drawer
 * closed, the vault password is asked first, in place; the export runs
 * once the drawer is open. */
export function GuardedLeftOut({ text, onInclude, busy }: GuardedLeftOutProps) {
  const { t } = useT();
  const open = useSensitiveOpen();
  const unlock = useSensitiveUnlock();
  // The password box, shown when "include" is pressed with the drawer closed.
  const [asking, setAsking] = useState(false);
  // Gone (another export, another format, the dialog closed) or replaced by
  // a notice for another export: a password typed meanwhile exports nothing.
  const asked = useRef(0);
  useEffect(() => {
    asked.current++;
    setAsking(false);
    return () => {
      // oxlint-disable-next-line react-hooks/exhaustive-deps -- a counter of asks: bumping it on cleanup is what voids the pending include
      asked.current++;
    };
  }, [text]);

  return (
    <>
      <Alert severity="info">
        {text}{" "}
        {/* Closed with no way to ask for the password here: no button that does nothing. */}
        {(open || unlock) && (
          <Button
            variant="text"
            disabled={busy}
            onClick={() => {
              if (open) onInclude();
              else setAsking(true);
            }}
          >
            {t("sensitive:include")}
          </Button>
        )}
      </Alert>
      {asking && !open && unlock && (
        <SensitiveLock
          title={t("sensitive:include_title")}
          intro={t("sensitive:include_intro")}
          unlock={async (password) => {
            const mine = asked.current;
            await unlock(password);
            if (mine !== asked.current) return;
            setAsking(false);
            onInclude();
          }}
        />
      )}
    </>
  );
}
