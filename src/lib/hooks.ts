import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "./api";

export interface AsyncState<T> {
  data: T | null;
  error: string | null;
  loading: boolean;
  reload: () => void;
  setData: (d: T) => void;
}

/**
 * Loads data on mount and whenever `load` changes or `reload()` is called. Keeps the previous
 * data while reloading, ignores results from stale requests, and hides an old error while a retry runs.
 */
export function useAsync<T>(load: () => Promise<T>): AsyncState<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const [settled, setSettled] = useState<{ load: () => Promise<T>; tick: number } | null>(null);
  const seq = useRef(0);

  useEffect(() => {
    const id = ++seq.current;
    load()
      .then((d) => {
        if (id !== seq.current) return;
        setData(d);
        setError(null);
      })
      .catch((e) => {
        if (id === seq.current) setError(errorMessage(e));
      })
      .finally(() => {
        if (id === seq.current) setSettled({ load, tick });
      });
  }, [load, tick]);

  const loading = settled?.load !== load || settled.tick !== tick;
  const reload = useCallback(() => setTick((t) => t + 1), []);
  return { data, error: loading ? null : error, loading, reload, setData };
}

export interface Shortcut {
  /** e.g. "mod+b", "mod+k", "mod+,". "mod" is Ctrl on Linux/Windows and Cmd on macOS. */
  combo: string;
  handler: () => void;
}

function matches(e: KeyboardEvent, combo: string): boolean {
  const parts = combo.toLowerCase().split("+");
  const key = parts[parts.length - 1];
  const wantMod = parts.includes("mod");
  const wantShift = parts.includes("shift");
  const mod = e.ctrlKey || e.metaKey;
  return mod === wantMod && e.shiftKey === wantShift && !e.altKey && e.key.toLowerCase() === key;
}

/** Global keyboard shortcuts. Handlers run even when an input has focus, as desktop apps do for Ctrl combos. */
export function useShortcuts(shortcuts: Shortcut[]) {
  const ref = useRef(shortcuts);
  useEffect(() => {
    ref.current = shortcuts;
  });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const hit = ref.current.find((s) => matches(e, s.combo));
      if (hit) {
        e.preventDefault();
        hit.handler();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

/** True while the window is at most `px` wide. */
export function useNarrow(px: number): boolean {
  const query = `(max-width: ${px}px)`;
  const [narrow, setNarrow] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mq = window.matchMedia(query);
    const on = () => setNarrow(mq.matches);
    on();
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, [query]);
  return narrow;
}
