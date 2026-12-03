import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { loadStoredPreferences, readCachedPreference, savePreference } from "./preferences";

export type Theme = "dark" | "light" | "system";
export const DEFAULT_THEME: Theme = "dark";

function parse(v: string | null | undefined): Theme | null {
  return v === "dark" || v === "light" || v === "system" ? v : null;
}

function apply(theme: Theme) {
  const dark =
    theme === "dark" || (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.classList.toggle("dark", dark);
}

interface ThemeContextValue {
  theme: Theme;
  setTheme: (t: Theme) => void;
}
const ThemeContext = createContext<ThemeContextValue | null>(null);

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, setThemeState] = useState<Theme>(() => parse(readCachedPreference("theme")) ?? DEFAULT_THEME);

  // The database wins over the cache (e.g. after the cache was cleared).
  useEffect(() => {
    let alive = true;
    loadStoredPreferences().then((p) => {
      const stored = parse(p.theme);
      if (alive && stored) setThemeState(stored);
    });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    apply(theme);
    if (theme !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => apply("system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [theme]);

  const setTheme = (t: Theme) => {
    setThemeState(t);
    void savePreference("theme", t);
  };

  return <ThemeContext.Provider value={{ theme, setTheme }}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeContextValue {
  const ctx = useContext(ThemeContext);
  if (!ctx) throw new Error("useTheme must be used inside ThemeProvider");
  return ctx;
}
