// The task list as the Tasks and Today tabs read it (phase 13): read from
// the vault, read again when sync brought changes or the day turned, and
// changed through `run`, which reads again after each change. Shared, so
// both tabs follow the same rules for stale reads and errors.
import { useCallback, useEffect, useRef, useState } from "react";
import { getLocale, useT } from "../i18n";
import { useApi } from "./context";
import { useAlive } from "./alive";
import { errorText } from "./api";
import { todayIso } from "./tasks";
import type { TaskList } from "./types";

/** Today's date, made again just after local midnight, so day labels,
 * groups and trash counts turn over even when nothing else redraws. */
export function useToday(): string {
  const [today, setToday] = useState(() => todayIso());
  useEffect(() => {
    const now = new Date();
    const next = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 0, 0, 1);
    const timer = setTimeout(() => setToday(todayIso()), next.getTime() - now.getTime());
    return () => clearTimeout(timer);
  }, [today]);
  return today;
}

/** What a change hands back: run it, then read the list again. True when it worked. */
export type Run = (change: () => Promise<unknown>) => Promise<boolean>;

/** The list, the last error, and how to change it. `version` changes when
 * sync brought changes from another device. */
export function useTaskList(version: number) {
  const api = useApi();
  const [list, setList] = useState<TaskList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const today = useToday();

  // Each read takes a number, and so does each change: a read that comes
  // back under an older number shows a list from before the change and is
  // dropped (as in the memory panel).
  const reads = useRef(0);
  const alive = useAlive();
  const load = useCallback(
    async (keepError = false) => {
      const read = ++reads.current;
      try {
        const l = await api.tasksList(todayIso());
        if (!alive.current || read !== reads.current) return;
        setList(l);
        if (!keepError) setError(null);
      } catch (e) {
        if (alive.current && read === reads.current) setError(errorText(e));
      }
    },
    [api, alive],
  );
  // Read again when the vault changes and when the day turns (the trash counts days).
  useEffect(() => {
    void load();
  }, [load, version, today]);

  const run: Run = useCallback(
    async (change) => {
      reads.current++;
      try {
        await change();
        if (!alive.current) return false;
        await load();
        return true;
      } catch (e) {
        if (!alive.current) return false;
        setError(errorText(e));
        await load(true);
        return false;
      }
    },
    [alive, load],
  );

  /** Reads the list again, e.g. after a read failed. */
  const reload = useCallback(() => load(), [load]);

  return { list, error, setError, today, run, reload };
}

/** A day as the person reads it: "hoje", "amanhã" or a short date in their language. */
export function useDayLabel() {
  const { t } = useT();
  return useCallback(
    (day: string, today: string) => {
      if (day === today) return t("tasks:today");
      const [y, m, d] = day.split("-").map(Number);
      const date = new Date(y, m - 1, d);
      const tomorrow = new Date(Number(today.slice(0, 4)), Number(today.slice(5, 7)) - 1, Number(today.slice(8, 10)) + 1);
      if (date.getTime() === tomorrow.getTime()) return t("tasks:tomorrow");
      return new Intl.DateTimeFormat(getLocale(), { weekday: "short", day: "numeric", month: "short" }).format(date);
    },
    [t],
  );
}
