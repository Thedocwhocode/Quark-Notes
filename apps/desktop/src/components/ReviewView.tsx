// The spaced review tab (phase 16, deliverable 4a): the PDF marks the
// person turned into cards come back one at a time, when the FSRS schedule
// says they are due. A card first shows only the file, the page and how the
// passage begins, so the person tries to remember the rest: what fixes a
// memory is the effort of bringing it back, not reading it again. A button
// then shows the passage, a way to open the PDF there, and the four answers
// (again, hard, good, easy), each with the wait it would set. Cards are made in the PDF
// reader's list of marks; the schedule is worked out in Rust from the
// answers kept in the vault, so every device agrees on what is due. Under
// the cards, a panel fits the schedule to the person's own answers
// (deliverable 4b, `ReviewWeightsPanel`).
//
// Analogy: a teacher who hands you back each flash card just before you
// would forget it, and asks how well you still knew it.
import { type CSSProperties, useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Icon, Progress } from "../ui";
import { useT } from "../i18n";
import { ReviewWeightsPanel } from "./ReviewWeightsPanel";
import { errorText } from "../lib/api";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { useSensitiveOpen } from "../lib/sensitive";
import type { ReviewCard, ReviewGrade, ReviewQueue } from "../lib/types";

/** The four answers, from forgot to effortless, with their phrase keys. */
const GRADES: { grade: ReviewGrade; key: string }[] = [
  { grade: 1, key: "again" },
  { grade: 2, key: "hard" },
  { grade: 3, key: "good" },
  { grade: 4, key: "easy" },
];

/** The longest a timer may wait in a browser (about 24.8 days). */
const MAX_TIMER_MS = 2 ** 31 - 1;

/** A wait in days said the way people say it: "in 10 minutes", "in 3
 * days", in the app's language. Exported for the tests. */
export function waitText(days: number, locale: string): string {
  const say = new Intl.RelativeTimeFormat(locale, { numeric: "always", style: "short" });
  const minutes = days * 24 * 60;
  if (minutes < 60) return say.format(Math.max(1, Math.round(minutes)), "minute");
  if (days < 1) return say.format(Math.round(minutes / 60), "hour");
  if (days < 30) return say.format(Math.round(days), "day");
  if (days < 365) return say.format(Math.round(days / 30), "month");
  return say.format(Math.round(days / 365), "year");
}

/** How a passage begins, as the cue to remember the rest: a quarter of it,
 * at most 80 characters, cut between words where it has them. Empty when
 * it is too short for a cue not to give it away. Exported for the tests. */
export function cueOf(text: string): string {
  const chars = Array.from(text.trim().replace(/\s+/g, " "));
  if (chars.length < 16) return "";
  const cut = Math.min(80, Math.floor(chars.length / 4));
  const start = chars.slice(0, cut).join("");
  const whole = chars[cut] === " " ? start.length : start.lastIndexOf(" ");
  const cue = (whole > 0 ? start.slice(0, whole) : start).trimEnd();
  // A lone article ("A…") reminds nobody of anything.
  return cue.length < 4 ? "" : `${cue}…`;
}

/** The review tab. `version` changes when sync brought a change to the
 * account's list (where the cards and answers are kept): the queue is read
 * again. `onOpen` opens the PDF at the card's mark. */
export function ReviewView({ version, onOpen }: { version: number; onOpen: (card: ReviewCard) => void }) {
  const { t, locale, fmt } = useT();
  const api = useApi();
  const [queue, setQueue] = useState<ReviewQueue | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Whether a read of the queue is on its way (the loading sign shows only
  // then; a failed first read offers to try again instead).
  const [pending, setPending] = useState(false);
  // Whether the last read of the queue failed: "Try again" stays on screen
  // until a read works, even when the warning is closed or an older queue
  // is still shown (a timed read that failed).
  const [failed, setFailed] = useState(false);
  // Numbers each read and each answer: only the newest one's queue is shown,
  // so a read that started before an answer cannot bring back the card just
  // answered when it arrives after it.
  const latest = useRef(0);
  // Cleared when the tab closes, so a late answer sets nothing.
  const mounted = useAlive();

  /** Reads the queue again; a newer read or answer makes this one moot
   * (it then leaves `pending` to that newer request). */
  const load = useCallback(() => {
    const mine = ++latest.current;
    setPending(true);
    api.reviewQueue().then(
      (q) => {
        if (!mounted.current || mine !== latest.current) return;
        setQueue(q);
        setError(null);
        setFailed(false);
        setPending(false);
      },
      (e: unknown) => {
        if (!mounted.current || mine !== latest.current) return;
        setError(errorText(e));
        setFailed(true);
        setPending(false);
      },
    );
  }, [api, mounted]);

  // The drawer of sensitive notes closing takes away the cards of guarded
  // notes read while it was open: the queue on screen goes at once, and the
  // new read (which drops any read on its way) brings the rest back.
  // Opening it reads the queue again with those cards in.
  const sensitiveOpen = useSensitiveOpen();
  const shownOpen = useRef(sensitiveOpen);
  useEffect(() => {
    if (shownOpen.current && !sensitiveOpen) setQueue(null);
    shownOpen.current = sensitiveOpen;
    load();
  }, [load, version, sensitiveOpen]);

  // When nothing is due, the queue is read again as the next card falls due,
  // so a card answered "again" comes back without leaving the tab.
  useEffect(() => {
    if (!queue || queue.due.length > 0 || queue.next === null) return;
    const wait = Math.min(Math.max(queue.next - Date.now(), 0) + 500, MAX_TIMER_MS);
    const timer = setTimeout(load, wait);
    return () => clearTimeout(timer);
  }, [queue, load]);

  // The card whose passage the person asked to see (its id). Kept over a
  // read of the queue, and forgotten once its answer is kept, so a card
  // that comes back is asked again.
  const [seen, setSeen] = useState<string | null>(null);
  const card = queue?.due[0];
  const open = card !== undefined && seen === card.id;
  // The button just used leaves the screen when a card is shown or
  // answered: the focus goes on to what took its place, or the keyboard
  // and a screen reader would start over from the top of the window.
  const section = useRef<HTMLElement>(null);
  const follow = useRef(false);
  useEffect(() => {
    // While the queue is read again there is no card: the focus waits for it.
    if (!follow.current || !queue) return;
    follow.current = false;
    // The person may have gone somewhere else meanwhile: they stay there.
    const at = document.activeElement;
    if (at && at !== document.body && !section.current?.contains(at)) return;
    section.current?.querySelector<HTMLElement>("[data-next]")?.focus();
  }, [open, card, queue]);

  /** Sends the answer to the card on screen; the vault gives back the queue
   * that follows. One answer at a time, so a double click is one answer.
   * When the answer was kept but the queue could not be read, the card
   * leaves the screen and the queue is read again: showing it would invite
   * a second answer. */
  async function answer(card: ReviewCard, grade: ReviewGrade) {
    const mine = ++latest.current;
    setBusy(true);
    setError(null);
    try {
      const next = await api.reviewAnswer(card.id, grade);
      if (!mounted.current) return;
      setSeen(null);
      follow.current = true;
      if (next === null) {
        setQueue(null);
        load();
      } else if (mine === latest.current) {
        // A fresh queue: it stands for the read it overtook, if any.
        setQueue(next);
        setFailed(false);
      } else {
        // A read started while the answer was on its way (the drawer of
        // sensitive notes closing, a sync) may have read the queue before
        // the answer was kept, and shows the card just answered. The
        // answer's own queue is older than that read (it may hold cards of
        // guarded notes the drawer has since closed on), so the queue is
        // read again now that the answer is kept.
        load();
      }
    } catch (e) {
      if (mounted.current) setError(errorText(e));
    } finally {
      if (mounted.current) {
        setBusy(false);
        // A read this answer overtook drops its result without clearing
        // `pending`, so the newest request clears it (a `null` answer has
        // started a newer read, which clears it itself).
        if (mine === latest.current) setPending(false);
      }
    }
  }

  return (
    <div className="qn-page qn-page-column" style={{ height: "100%", overflow: "auto", "--qn-column": "728px" } as CSSProperties}>
      <h2 className="qn-page-title">{t("review:title")}</h2>
      {error && (
        <Alert severity="error" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      {failed && !pending && (
        <Button variant="tonal" onClick={load} style={{ alignSelf: "flex-start" }}>
          {t("review:retry")}
        </Button>
      )}
      {!queue ? (
        pending && <Progress kind="circular" size={32} aria-label={t("review:loading")} />
      ) : queue.cards === 0 ? (
        <p className="qn-text qn-muted">{t("review:empty")}</p>
      ) : !card ? (
        <p className="qn-text qn-muted" role="status">
          {queue.next === null
            ? t("review:done")
            : t("review:done_next", { when: fmt.date(queue.next, { dateStyle: "medium", timeStyle: "short" }) })}
        </p>
      ) : (
        <section ref={section} aria-label={t("review:card_label")} style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <span className="qn-caption qn-muted" role="status">
            {t("review:left", { count: queue.due_count })}
          </span>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <Icon name="picture_as_pdf" />
            <span className="qn-text">{t("review:source", { file: card.file, page: card.page })}</span>
            {open && (
              <Button variant="text" icon="picture_as_pdf" onClick={() => onOpen(card)}>
                {t("review:open")}
              </Button>
            )}
          </div>
          {!open ? (
            <>
              <p className="qn-text" style={{ margin: 0 }}>
                {t("review:recall")}
              </p>
              {cueOf(card.text) && <p className="qn-text qn-muted" style={{ margin: 0 }}>{t("review:cue", { cue: cueOf(card.text) })}</p>}
              <Button
                variant="filled"
                icon="visibility"
                data-next
                onClick={() => {
                  setSeen(card.id);
                  follow.current = true;
                }}
                style={{ alignSelf: "flex-start" }}
              >
                {t("review:show")}
              </Button>
            </>
          ) : (
            <>
              <blockquote
                className="qn-text"
                tabIndex={-1}
                data-next
                style={{ margin: 0, padding: "12px 16px", borderLeft: "4px solid var(--md-sys-color-primary)", background: "var(--md-sys-color-surface-container)", borderRadius: 8, whiteSpace: "pre-wrap" }}
              >
                {card.text}
              </blockquote>
              <p className="qn-caption qn-muted" style={{ margin: 0 }}>
                {t("review:ask")}
              </p>
              <div role="group" aria-label={t("review:answers")} style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                {GRADES.map(({ grade, key }) => {
                  const wait = card.waits[grade - 1];
                  const label = t(`review:${key}`);
                  return (
                    <Button
                      key={grade}
                      variant={grade === 3 ? "filled" : "tonal"}
                      disabled={busy}
                      onClick={() => void answer(card, grade)}
                      aria-label={wait === undefined ? label : t("review:answer_label", { answer: label, wait: waitText(wait, locale) })}
                    >
                      {wait === undefined ? label : `${label} · ${waitText(wait, locale)}`}
                    </Button>
                  );
                })}
              </div>
            </>
          )}
        </section>
      )}
      {queue && <ReviewWeightsPanel stamp={queue} cards={queue.cards} onChanged={load} />}
    </div>
  );
}
