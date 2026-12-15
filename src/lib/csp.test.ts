import { describe, expect, it } from "vitest";
import { NONCE_CARRIER_ID, VIOLATIONS_KEY, recordViolations, styleNonce } from "./csp";

describe("csp helpers", () => {
  it("reads the nonce Tauri put on the carrier style element", () => {
    const doc = document.implementation.createHTMLDocument();
    expect(styleNonce(doc)).toBe("");
    const style = doc.createElement("style");
    style.id = NONCE_CARRIER_ID;
    style.nonce = "1234";
    doc.head.append(style);
    expect(styleNonce(doc)).toBe("1234");
  });

  it("records refusals, bounded", () => {
    const list = recordViolations(window);
    expect((window as unknown as Record<string, unknown>)[VIOLATIONS_KEY]).toBe(list);
    for (let i = 0; i < 60; i++) {
      const e = new Event("securitypolicyviolation") as Event & Record<string, string>;
      Object.assign(e, { effectiveDirective: "img-src", blockedURI: `http://127.0.0.1:1/${i}`, sample: "" });
      window.dispatchEvent(e);
    }
    expect(list).toHaveLength(50);
    expect(list[0]).toEqual({ directive: "img-src", blocked: "http://127.0.0.1:1/0", sample: "" });
  });
});
