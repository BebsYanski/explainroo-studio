import "@testing-library/jest-dom/vitest";
import { afterEach, vi } from "vitest";
import { cleanup } from "@testing-library/react";

// The Tauri IPC bridge does not exist in jsdom. Tests set behaviour per command with mockInvoke().
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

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

afterEach(() => {
  cleanup();
  localStorage.clear();
});
