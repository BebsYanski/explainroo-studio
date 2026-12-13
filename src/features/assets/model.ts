import type { AssetKind, AssetListing, DynamicRef, RefSite } from "../../lib/api";

/** What Studio can establish about an asset (see ARCHITECTURE, D.2 addendum). */
export type AssetStatus = "referenced" | "unknown" | "none" | "missing";

export interface AssetItem {
  relPath: string;
  name: string;
  /** Folder inside the project, e.g. "assets/brand". */
  folder: string;
  kind: AssetKind;
  ext: string;
  /** Null for missing files. */
  size: number | null;
  modifiedMs: number | null;
  link: boolean;
  status: AssetStatus;
  sites: RefSite[];
  viaFolder: string | null;
  builtBy: DynamicRef[];
  /** Changes when the file changes, so cached thumbnails and details are not reused. */
  version: string;
}

export const STATUS_LABEL: Record<AssetStatus, string> = {
  referenced: "Referenced",
  unknown: "Can't tell",
  none: "No reference found",
  missing: "Missing",
};

export const STATUS_TONE = {
  referenced: "success",
  unknown: "neutral",
  none: "warning",
  missing: "danger",
} as const;

export const KIND_LABEL: Record<AssetKind, string> = {
  image: "Image",
  audio: "Audio",
  video: "Video",
  font: "Font",
  other: "Other",
};

const split = (rel: string) => {
  const i = rel.lastIndexOf("/");
  return { folder: i < 0 ? "" : rel.slice(0, i), name: rel.slice(i + 1) };
};

export function toItems(listing: AssetListing): AssetItem[] {
  const present: AssetItem[] = listing.entries.map((e) => {
    const u = e.usage;
    return {
      ...split(e.relPath),
      relPath: e.relPath,
      kind: e.kind,
      ext: e.ext,
      size: e.link ? null : e.size,
      modifiedMs: e.modifiedMs || null,
      link: e.link,
      status: u.state === "referenced" ? "referenced" : u.state === "unknown" ? "unknown" : "none",
      sites: u.state === "referenced" ? u.sites : [],
      viaFolder: u.state === "referenced" ? u.viaFolder : null,
      builtBy: u.state === "unknown" ? u.builtBy : [],
      version: `${e.size}:${e.modifiedMs}`,
    };
  });
  const missing: AssetItem[] = listing.missing.map((m) => ({
    ...split(m.relPath),
    relPath: m.relPath,
    kind: m.kind,
    ext: m.relPath.includes(".") ? m.relPath.slice(m.relPath.lastIndexOf(".") + 1).toLowerCase() : "",
    size: null,
    modifiedMs: null,
    link: false,
    status: "missing",
    sites: m.sites,
    viaFolder: null,
    builtBy: [],
    version: "missing",
  }));
  return [...missing, ...present];
}

/** Every folder that holds an item, parents included, sorted. */
export function foldersOf(items: AssetItem[]): string[] {
  const set = new Set<string>();
  for (const it of items) {
    const parts = it.folder.split("/");
    for (let i = 2; i <= parts.length; i++) set.add(parts.slice(0, i).join("/"));
  }
  return [...set].sort((a, b) => a.localeCompare(b));
}

export type SortKey = "name" | "size" | "modified" | "kind" | "status";
export type KindFilter = AssetKind | "all";
export type StatusFilter = AssetStatus | "all";

export interface View {
  kind: KindFilter;
  status: StatusFilter;
  folder: string;
  query: string;
  sort: SortKey;
}

const STATUS_ORDER: AssetStatus[] = ["missing", "none", "unknown", "referenced"];
const KIND_ORDER: AssetKind[] = ["image", "video", "audio", "font", "other"];

export function applyView(items: AssetItem[], v: View): AssetItem[] {
  const q = v.query.trim().toLowerCase();
  const byName = (a: AssetItem, b: AssetItem) => a.relPath.localeCompare(b.relPath);
  const cmp: Record<SortKey, (a: AssetItem, b: AssetItem) => number> = {
    name: byName,
    // Largest and newest first; missing files (no size or date) last.
    size: (a, b) => (b.size ?? -1) - (a.size ?? -1) || byName(a, b),
    modified: (a, b) => (b.modifiedMs ?? -1) - (a.modifiedMs ?? -1) || byName(a, b),
    kind: (a, b) => KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind) || byName(a, b),
    status: (a, b) => STATUS_ORDER.indexOf(a.status) - STATUS_ORDER.indexOf(b.status) || byName(a, b),
  };
  return items
    .filter(
      (it) =>
        (v.kind === "all" || it.kind === v.kind) &&
        (v.status === "all" || it.status === v.status) &&
        (!v.folder || it.folder === v.folder || it.folder.startsWith(v.folder + "/")) &&
        (!q || it.relPath.toLowerCase().includes(q)),
    )
    .sort(cmp[v.sort]);
}

export function countBy<K extends string>(items: AssetItem[], key: (i: AssetItem) => K): Record<K | "all", number> {
  const out = { all: items.length } as Record<K | "all", number>;
  for (const it of items) out[key(it)] = (out[key(it)] ?? 0) + 1;
  return out;
}
