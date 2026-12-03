import { invoke } from "@tauri-apps/api/core";
import { render } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { vi } from "vitest";
import type { ReactElement } from "react";
import { ThemeProvider } from "../lib/theme";
import { ToastProvider } from "../components/ui";
import type { Project } from "../lib/api";

type Handler = (args: Record<string, unknown> | undefined) => unknown;

/**
 * Routes invoke(cmd, args) to per-command handlers. Unknown commands reject, like a missing Tauri
 * command. `get_settings` and `set_setting` default to an empty store (used by preferences).
 */
export function mockInvoke(handlers: Record<string, Handler>) {
  const all: Record<string, Handler> = { get_settings: () => ({}), set_setting: () => null, ...handlers };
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
