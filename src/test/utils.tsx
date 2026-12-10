import { invoke } from "@tauri-apps/api/core";
import { act, render } from "@testing-library/react";
import * as tauriEvent from "@tauri-apps/api/event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { vi } from "vitest";
import type { ReactElement } from "react";
import { ThemeProvider } from "../lib/theme";
import { ToastProvider } from "../components/ui";
import type { Project } from "../lib/api";

type Handler = (args: Record<string, unknown> | undefined) => unknown;

/**
 * Routes invoke(cmd, args) to per-command handlers. Unknown commands reject, like a missing Tauri
 * command. Settings and run listings default to empty (used by app-wide components).
 */
export function mockInvoke(handlers: Record<string, Handler>) {
  const all: Record<string, Handler> = {
    get_settings: () => ({}),
    set_setting: () => null,
    get_active_runs: () => [],
    list_runs: () => [],
    list_runner_tasks: () => [],
    get_batch: () => null,
    ...handlers,
  };
  const mock = vi.mocked(invoke);
  mock.mockImplementation(async (cmd: string, args?: unknown) => {
    const h = all[cmd];
    if (!h) throw `unexpected command: ${cmd}`;
    return h(args as Record<string, unknown> | undefined);
  });
  return mock;
}

/** Commands invoked so far, with their arguments. */
export function invokedCalls(cmd: string): unknown[] {
  return vi
    .mocked(invoke)
    .mock.calls.filter(([c]) => c === cmd)
    .map(([, a]) => a);
}

export function renderWithApp(ui: ReactElement, { route = "/", path = "/" } = {}) {
  return render(
    <ThemeProvider>
      <ToastProvider>
        <MemoryRouter initialEntries={[route]}>
          <Routes>
            <Route path={path} element={ui} />
            <Route path="*" element={<div>other page</div>} />
          </Routes>
        </MemoryRouter>
      </ToastProvider>
    </ThemeProvider>,
  );
}

export const makeProject = (over: Partial<Project> = {}): Project => ({
  id: 1,
  path: "/videos/demo",
  displayName: "demo",
  videoTitle: "Demo video",
  description: null,
  archived: false,
  missing: false,
  isTemplate: false,
  addedAt: "2026-11-25 10:00:00",
  lastOpenedAt: null,
  production: "notStarted",
  ...over,
});

/** Publishes a Tauri event to subscribed components (see the bus in setup.ts). */
export function emitTauriEvent(event: string, payload: unknown) {
  act(() => {
    (tauriEvent as unknown as { __emit: (e: string, p: unknown) => void }).__emit(event, payload);
  });
}

export const makeRun = (over: Partial<import("../lib/api").RunRecord> = {}): import("../lib/api").RunRecord => ({
  id: 1,
  projectId: 7,
  mode: "guided",
  stage: "diagnostic:output",
  argv: ["/usr/bin/explainroo-studio", "--studio-selftest", "output"],
  status: "succeeded",
  exitCode: 0,
  startedAt: "2026-12-03 10:00:00",
  finishedAt: "2026-12-03 10:00:03",
  durationMs: 3100,
  logTruncated: false,
  summary: "Finished in 3.1 s (exit code 0).",
  explainrooVersion: null,
  result: null,
  cancelRequested: false,
  ...over,
});
