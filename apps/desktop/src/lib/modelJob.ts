// What every window that hands a job to the model (a translation, a
// diagram, a summary...) keeps the same way: the tag of the job it has
// running, a stop that reaches that job only, and a job left running when
// the window leaves the screen stopped, since nobody could press "Parar"
// any more. Also the model's own events while a job runs: "carregando"
// and "pronto" say whether the model is being loaded into memory.
import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { isAppMessage } from "../i18n";
import { errorText, type Api } from "./api";
import { canAsk, nextJob } from "./jobs";
import type { AskEvent, AskStatus } from "./types";

/** The bookkeeping of the model jobs one window starts (see [`useModelJob`]). The refs are the same on every render. */
export interface ModelJob {
  /** Whether the window is still on screen. */
  mounted: MutableRefObject<boolean>;
  /** Set by "Parar" ([`ModelJob.stop`]): what comes back after it is dropped, even if it was already on its way. */
  stopped: MutableRefObject<boolean>;
  /** Stops the job running here, and marks it stopped. */
  stop: () => void;
  /** Starts a new job: a fresh tag, not stopped. Returns the tag, to hand to the call. */
  begin: () => number;
  /** Ends the job [`ModelJob.begin`] started. Returns whether the window is still on screen. */
  end: () => boolean;
}

/**
 * Keeps the tag of the model job a window has running, so a stop reaches
 * that one only; a job still running when the window leaves the screen
 * is stopped.
 */
export function useModelJob(api: Api): ModelJob {
  const mounted = useRef(true);
  const busy = useRef(false);
  // The tag of the job running here: a stop reaches that one only.
  const job = useRef(0);
  const stopped = useRef(false);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (busy.current) void api.askCancel(job.current).catch(() => undefined);
    };
  }, [api]);

  return {
    mounted,
    stopped,
    stop: () => {
      stopped.current = true;
      void api.askCancel(job.current).catch(() => undefined);
    },
    begin: () => {
      busy.current = true;
      stopped.current = false;
      job.current = nextJob();
      return job.current;
    },
    end: () => {
      busy.current = false;
      return mounted.current;
    },
  };
}

/** Whether an error is the code Rust sends for a job stopped on purpose: nothing to report. */
export function isCancelled(e: unknown): boolean {
  return isAppMessage(e) && e.code === "question_cancelled";
}

/**
 * Listens to the model's events while `active`: "carregando" and "pronto"
 * set `setLoading`; every other event goes to `other`, if given (the
 * latest one handed in).
 */
export function useAskEvents(
  api: Api,
  active: boolean,
  setLoading: (loading: boolean) => void,
  other?: (e: AskEvent) => void,
): void {
  const rest = useRef(other);
  rest.current = other;
  useEffect(() => {
    if (!active) return;
    let off: (() => void) | undefined;
    let alive = true;
    void api
      .onAsk((e) => {
        if (e.tipo === "carregando") setLoading(true);
        else if (e.tipo === "pronto") setLoading(false);
        else rest.current?.(e);
      })
      .then((f) => {
        if (alive) off = f;
        else f();
      });
    return () => {
      alive = false;
      off?.();
    };
  }, [api, active, setLoading]);
}

/** How [`ModelDialog.run`] treats what comes back. */
interface RunOptions {
  /** Keep what comes back even after "Parar" (the stop mark is not read). */
  keepAfterStop?: boolean;
  /** One more condition, besides the window and its opening, for what comes back to count. */
  still?: () => boolean;
}

/** What [`useModelDialog`] keeps for a window that hands one job at a time to the model. */
export interface ModelDialog {
  /** The model's state, read on each opening. */
  status: AskStatus | null;
  /** No model can answer now (false while the state is not known yet). */
  noModel: boolean;
  /** A job is running. */
  running: boolean;
  /** The model is being loaded into memory for it. */
  loading: boolean;
  /** Sets the loading notice, for an event of the window's own that ends the loading. */
  setLoading: (loading: boolean) => void;
  error: string | null;
  setError: (error: string | null) => void;
  /** Bumped on each opening: what a job started in an older opening brings back is dropped. */
  opening: MutableRefObject<number>;
  /** Whether the window is still on screen. */
  mounted: MutableRefObject<boolean>;
  /** "Parar": stops the job running here; what it brings back after that is dropped. */
  stop: () => void;
  /**
   * Runs one job: `call` gets the job's tag, and `keep` what it brought
   * back, if the window is still on screen in the same opening (and not
   * stopped, and `still` holds). An error is shown the same way, unless
   * the job was stopped on purpose.
   */
  run: <T>(call: (tag: number) => Promise<T>, keep: (out: T) => void, options?: RunOptions) => Promise<void>;
}

/**
 * The state every window that hands one job at a time to the model keeps
 * the same way (see [`ModelDialog`]). On each opening the error and the
 * loading notice are cleared, `opened` runs (the window's own resets),
 * and the model's state is read with `read` (by default, the assistant's
 * status); `read` is handed whether this opening is still the current one.
 * `again` reopens when it changes while open, as a new opening does.
 */
export function useModelDialog(
  api: Api,
  open: boolean,
  {
    opened,
    read,
    other,
    again,
  }: {
    opened?: () => void;
    read?: (alive: () => boolean) => Promise<AskStatus>;
    other?: (e: AskEvent) => void;
    again?: unknown;
  } = {},
): ModelDialog {
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const opening = useRef(0);
  const { mounted, stopped, stop, begin, end } = useModelJob(api);
  const resets = useRef(opened);
  resets.current = opened;
  const reader = useRef(read);
  reader.current = read;

  useEffect(() => {
    if (!open) return;
    opening.current += 1;
    setError(null);
    setLoading(false);
    resets.current?.();
    let alive = true;
    const statusRead = reader.current ? reader.current(() => alive) : api.askStatus();
    statusRead.then(
      (s) => alive && setStatus(s),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, open, again]);

  useAskEvents(api, open, setLoading, other);

  const run = async <T>(
    call: (tag: number) => Promise<T>,
    keep: (out: T) => void,
    { keepAfterStop = false, still }: RunOptions = {},
  ) => {
    const mine = opening.current;
    const current = () => mounted.current && mine === opening.current && (still?.() ?? true);
    const tag = begin();
    setRunning(true);
    setError(null);
    try {
      const out = await call(tag);
      if (!current() || (!keepAfterStop && stopped.current)) return;
      keep(out);
    } catch (e) {
      if (current() && !isCancelled(e)) setError(errorText(e));
    } finally {
      if (end()) {
        setRunning(false);
        setLoading(false);
      }
    }
  };

  return {
    status,
    noModel: !!status && !canAsk(status),
    running,
    loading,
    setLoading,
    error,
    setError,
    opening,
    mounted,
    stop,
    run,
  };
}
