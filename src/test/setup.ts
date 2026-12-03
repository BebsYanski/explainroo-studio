import "@testing-library/jest-dom/vitest";
import { afterEach, vi } from "vitest";
import { cleanup } from "@testing-library/react";

// The Tauri IPC bridge does not exist in jsdom. Tests set behaviour per command with mockInvoke().
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

// Tauri events: an in-memory bus. Tests publish with emitTauriEvent() from test/utils.
vi.mock("@tauri-apps/api/event", () => {
  const handlers = new Map<string, Set<(e: { event: string; payload: unknown }) => void>>();
  return {
    listen: async (event: string, cb: (e: { event: string; payload: unknown }) => void) => {
      if (!handlers.has(event)) handlers.set(event, new Set());
      handlers.get(event)!.add(cb);
      return () => handlers.get(event)?.delete(cb);
    },
    __emit: (event: string, payload: unknown) => handlers.get(event)?.forEach((cb) => cb({ event, payload })),
    __reset: () => handlers.clear(),
  };
});

// jsdom lacks matchMedia, which the theme provider uses.
if (!window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }) as MediaQueryList;
}

afterEach(async () => {
  cleanup();
  const ev = (await import("@tauri-apps/api/event")) as unknown as { __reset: () => void };
  ev.__reset();
  localStorage.clear();
});
