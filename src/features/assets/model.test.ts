import { describe, expect, it } from "vitest";
import type { AssetListing } from "../../lib/api";
import { applyView, countBy, foldersOf, toItems, type View } from "./model";

const listing: AssetListing = {
  hasAssetsDir: true,
  entries: [
    { relPath: "assets/logo.png", kind: "image", ext: "png", size: 300, modifiedMs: 3, link: false, usage: { state: "referenced", sites: [{ file: "scenes.js", line: 4 }], viaFolder: null } },
    { relPath: "assets/brand/big.png", kind: "image", ext: "png", size: 9000, modifiedMs: 1, link: false, usage: { state: "noReferenceFound" } },
    { relPath: "assets/brand/deep/x.mp4", kind: "video", ext: "mp4", size: 5000, modifiedMs: 9, link: false, usage: { state: "unknown", builtBy: [{ file: "scenes.js", line: 7, pattern: "assets/brand/…", scope: "assets/brand/" }] } },
    { relPath: "assets/tone.wav", kind: "audio", ext: "wav", size: 100, modifiedMs: 5, link: true, usage: { state: "noReferenceFound" } },
  ],
  missing: [{ relPath: "assets/clips/gone.mp4", kind: "video", sites: [{ file: "scenes.js", line: 5 }] }],
  sources: ["scenes.js", "video.json"],
  dynamic: [],
  truncated: false,
  signature: "s",
};
const base: View = { kind: "all", status: "all", folder: "", query: "", sort: "name" };
const names = (v: Partial<View>) => applyView(toItems(listing), { ...base, ...v }).map((i) => i.relPath);

describe("asset model", () => {
  it("maps usage to the four states and keeps missing files apart from present ones", () => {
    const items = toItems(listing);
    expect(countBy(items, (i) => i.status)).toEqual({ all: 5, referenced: 1, none: 2, unknown: 1, missing: 1 });
    const link = items.find((i) => i.relPath === "assets/tone.wav")!;
    expect(link.size).toBeNull();
    const missing = items.find((i) => i.status === "missing")!;
    expect([missing.size, missing.ext, missing.folder]).toEqual([null, "mp4", "assets/clips"]);
  });

  it("filters by type, status, folder (with subfolders) and search", () => {
    expect(names({ kind: "video" })).toEqual(["assets/brand/deep/x.mp4", "assets/clips/gone.mp4"]);
    expect(names({ status: "none" })).toEqual(["assets/brand/big.png", "assets/tone.wav"]);
    expect(names({ folder: "assets/brand" })).toEqual(["assets/brand/big.png", "assets/brand/deep/x.mp4"]);
    expect(names({ query: "LOGO" })).toEqual(["assets/logo.png"]);
  });

  it("sorts by size and date with missing files last, and problems first by status", () => {
    expect(names({ sort: "size" })).toEqual(["assets/brand/big.png", "assets/brand/deep/x.mp4", "assets/logo.png", "assets/clips/gone.mp4", "assets/tone.wav"]);
    expect(names({ sort: "modified" })[0]).toBe("assets/brand/deep/x.mp4");
    expect(names({ sort: "status" })).toEqual(["assets/clips/gone.mp4", "assets/brand/big.png", "assets/tone.wav", "assets/brand/deep/x.mp4", "assets/logo.png"]);
  });

  it("lists folders with their parents", () => {
    expect(foldersOf(toItems(listing))).toEqual(["assets/brand", "assets/brand/deep", "assets/clips"]);
  });
});
