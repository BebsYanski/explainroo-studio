import { invoke } from "@tauri-apps/api/core";
import { render } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { vi } from "vitest";
import type { ReactElement } from "react";
import { ThemeProvider } from "../theme";
import { ToastProvider } from "../toast";

type Handler = (args: Record<string, unknown> | undefined) => unknown;

/** Routes invoke(cmd, args) to per-command handlers. Unknown commands reject, like a missing Tauri command. */
export function mockInvoke(handlers: Record<string, Handler>) {
  const mock = vi.mocked(invoke);
  mock.mockImplementation(async (cmd: string, args?: unknown) => {
    const h = handlers[cmd];
    if (!h) throw `unexpected command: ${cmd}`;
    return h(args as Record<string, unknown> | undefined);
  });
  return mock;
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
