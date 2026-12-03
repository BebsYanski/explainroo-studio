import { getSettings, setSetting } from "./api";

/**
 * UI preferences. SQLite (through Rust) is the source of truth; localStorage is a synchronous
 * startup cache so the first paint already uses the right theme and sidebar width.
 */
export type PreferenceKey = "theme" | "sidebar_collapsed";

const CACHE_PREFIX = "studio.pref.";

export function readCachedPreference(key: PreferenceKey): string | null {
  try {
    return localStorage.getItem(CACHE_PREFIX + key);
  } catch {
    return null;
  }
}

function cache(key: PreferenceKey, value: string) {
  try {
    localStorage.setItem(CACHE_PREFIX + key, value);
  } catch {
    // storage unavailable: the database still has the value
  }
}

/** Saves to the cache immediately and to the database in the background. */
export function savePreference(key: PreferenceKey, value: string): Promise<void> {
  cache(key, value);
  return setSetting(key, value).catch(() => {
    // Non-critical: the preference applies for this session; the next save retries.
  });
}

/** Reads stored preferences from the database and refreshes the cache. */
export async function loadStoredPreferences(): Promise<Partial<Record<PreferenceKey, string>>> {
  try {
    const all = await getSettings();
    const out: Partial<Record<PreferenceKey, string>> = {};
    for (const key of ["theme", "sidebar_collapsed"] as const) {
      const v = all?.[key];
      if (typeof v === "string") {
        out[key] = v;
        cache(key, v);
      }
    }
    return out;
  } catch {
    return {};
  }
}
