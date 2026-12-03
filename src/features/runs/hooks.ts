import { useCallback, useEffect, useRef, useState } from "react";
import {
  errorMessage,
  getActiveRuns,
  getRunOutput,
  listRuns,
  onRunOutput,
  onRunState,
  type OutputLine,
  type RunRecord,
} from "../../lib/api";

/** Most lines kept in the view; the full output stays in the log file. */
export const MAX_VIEW_LINES = 5000;

function appendLines(current: OutputLine[], incoming: OutputLine[]): OutputLine[] {
  const last = current.length ? current[current.length - 1].seq : -1;
  const fresh = incoming.filter((l) => l.seq > last);
  if (fresh.length === 0) return current;
  const next = current.concat(fresh);
  return next.length > MAX_VIEW_LINES ? next.slice(next.length - MAX_VIEW_LINES) : next;
}

export interface RunView {
  run: RunRecord | null;
  lines: OutputLine[];
  /** Some earlier lines are not shown (log size limit or view limit). */
  truncated: boolean;
  error: string | null;
}

/**
 * Live output of one run. Subscribes to events first, then loads the snapshot, and merges both by
 * sequence number, so no line is lost or duplicated even if output arrives during loading.
 */
export function useRunOutput(runId: number | null): RunView {
  const [view, setView] = useState<RunView>({ run: null, lines: [], truncated: false, error: null });
  const early = useRef<OutputLine[]>([]);
  const loaded = useRef(false);

  useEffect(() => {
    if (runId == null) return;
    early.current = [];
    loaded.current = false;
    let alive = true;
    const offOut = onRunOutput((e) => {
      if (e.runId !== runId) return;
      if (!loaded.current) {
        early.current.push(...e.lines);
        return;
      }
      setView((v) => {
        const lines = appendLines(v.lines, e.lines);
        const dropped = (lines[0]?.seq ?? 0) > (v.lines[0]?.seq ?? 0);
        return { ...v, lines, truncated: v.truncated || dropped };
      });
    });
    const offState = onRunState((r) => {
      if (r.id === runId) setView((v) => ({ ...v, run: r }));
    });
    getRunOutput(runId)
      .then((o) => {
        if (!alive) return;
        loaded.current = true;
        const lines = appendLines(o.lines, early.current);
        early.current = [];
        setView({ run: o.run, lines, truncated: o.truncated, error: null });
      })
      .catch((e) => {
        if (alive) setView((v) => ({ ...v, error: errorMessage(e) }));
      });
    return () => {
      alive = false;
      offOut();
      offState();
    };
  }, [runId]);

  return runId == null ? { run: null, lines: [], truncated: false, error: null } : view;
}

/** Recent runs of a project, refreshed whenever one of its runs changes state. */
export function useProjectRuns(projectId: number, limit = 10) {
  const [runs, setRuns] = useState<RunRecord[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(() => {
    listRuns(projectId, limit)
      .then((r) => {
        setRuns(r);
        setError(null);
      })
      .catch((e) => setError(errorMessage(e)));
  }, [projectId, limit]);

  useEffect(() => {
    reload();
    return onRunState((r) => {
      if (r.projectId === projectId) reload();
    });
  }, [projectId, reload]);

  return { runs, error, reload };
}

/** Runs active anywhere in Studio (for the sidebar indicator). */
export function useActiveRuns(): RunRecord[] {
  const [runs, setRuns] = useState<RunRecord[]>([]);
  useEffect(() => {
    let alive = true;
    const refresh = () =>
      getActiveRuns()
        .then((r) => alive && setRuns(Array.isArray(r) ? r : []))
        .catch(() => {});
    refresh();
    const off = onRunState(refresh);
    return () => {
      alive = false;
      off();
    };
  }, []);
  return runs;
}

/** Re-renders every second while `active`, for elapsed-time displays. */
export function useTicker(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [active]);
  return now;
}
