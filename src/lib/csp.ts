// Content Security Policy helpers for the webview (policy: src-tauri/tauri.conf.json, rules:
// src-tauri/src/services/csp.rs).

/** The empty `<style>` in index.html. Tauri gives it a fresh nonce on every load and allows that
 * nonce in `style-src`; CodeMirror reuses it for its own style sheet (`EditorView.cspNonce`). */
export const NONCE_CARRIER_ID = "csp-nonce";

/** This load's style nonce, or "" when there is none (tests, dev server without a policy). */
export function styleNonce(doc: Document = document): string {
  const el = doc.getElementById(NONCE_CARRIER_ID);
  return el instanceof HTMLStyleElement ? el.nonce || "" : "";
}

export type CspViolation = { directive: string; blocked: string; sample: string };

/** Where violations are kept for diagnostics and the end-to-end tests (bounded). */
export const VIOLATIONS_KEY = "__STUDIO_CSP_VIOLATIONS__";
const MAX = 50;

/** Records the policy's refusals so a missed exception shows up instead of failing silently. */
export function recordViolations(win: Window = window): CspViolation[] {
  const store = win as unknown as Record<string, CspViolation[] | undefined>;
  const list = (store[VIOLATIONS_KEY] ??= []);
  win.addEventListener("securitypolicyviolation", (e) => {
    const v = { directive: e.effectiveDirective || e.violatedDirective, blocked: e.blockedURI, sample: e.sample };
    console.warn("[csp] refused", v);
    if (list.length < MAX) list.push(v);
  });
  return list;
}
