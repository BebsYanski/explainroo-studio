import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useParams } from "react-router-dom";
import {
  AlertTriangle,
  ChevronLeft,
  FolderX,
  Info,
  RefreshCw,
  Search,
  ShieldCheck,
} from "lucide-react";
import {
  Button,
  EmptyState,
  ErrorState,
  Input,
  Segmented,
  Select,
  Skeleton,
} from "../../components/ui";
import {
  errorMessage,
  getProjectDetail,
  listProjectAssets,
  projectAssetsSignature,
  type AssetListing,
} from "../../lib/api";
import { formatBytes } from "../../lib/format";
import { AssetDetailPanel } from "./AssetDetailPanel";
import { AssetTile } from "./AssetTile";
import { useNearViewport } from "./lazy";
import {
  applyView,
  countBy,
  foldersOf,
  KIND_LABEL,
  STATUS_LABEL,
  toItems,
  type KindFilter,
  type SortKey,
  type StatusFilter,
  type View,
} from "./model";

const POLL_MS = 4000;
const PAGE = 120;

/** Loads the next page of tiles when the end of the grid comes into view. */
function MoreSentinel({ onVisible }: { onVisible: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const near = useNearViewport(ref);
  useEffect(() => {
    if (near && typeof IntersectionObserver !== "undefined") onVisible();
  }, [near, onVisible]);
  return <div ref={ref} aria-hidden className="h-px" />;
}

export default function AssetsPage() {
  const id = Number(useParams().id);
  const [name, setName] = useState("");
  const [listing, setListing] = useState<AssetListing | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>({
    kind: "all",
    status: "all",
    folder: "",
    query: "",
    sort: "name",
  });
  const [selected, setSelected] = useState<string | null>(null);
  const [shown, setShown] = useState(PAGE);
  const [refreshing, setRefreshing] = useState(false);
  const signature = useRef<string | null>(null);

  const load = useCallback(() => {
    setRefreshing(true);
    return listProjectAssets(id)
      .then((l) => {
        signature.current = l.signature;
        setListing(l);
        setError(null);
      })
      .catch((e) => setError(errorMessage(e)))
      .finally(() => setRefreshing(false));
  }, [id]);

  useEffect(() => {
    getProjectDetail(id)
      .then((d) => setName(d.project.displayName))
      .catch(() => {});
    listProjectAssets(id)
      .then((l) => {
        signature.current = l.signature;
        setListing(l);
      })
      .catch((e) => setError(errorMessage(e)));
  }, [id]);

  // Notice files added, changed or removed outside Studio (and edits to scenes.js / video.json).
  useEffect(() => {
    const timer = window.setInterval(() => {
      if (document.hidden || signature.current == null) return;
      projectAssetsSignature(id)
        .then((s) => {
          if (s !== signature.current) load();
        })
        .catch(() => {});
    }, POLL_MS);
    return () => window.clearInterval(timer);
  }, [id, load]);

  const items = useMemo(() => (listing ? toItems(listing) : []), [listing]);
  const visible = useMemo(() => applyView(items, view), [items, view]);
  const folders = useMemo(() => foldersOf(items), [items]);
  const kinds = useMemo(() => countBy(items, (i) => i.kind), [items]);
  const statuses = useMemo(() => countBy(items, (i) => i.status), [items]);
  const totalBytes = useMemo(
    () => items.reduce((n, i) => n + (i.size ?? 0), 0),
    [items],
  );
  const current = items.find((i) => i.relPath === selected) ?? null;
  const set = (patch: Partial<View>) => {
    setView((v) => ({ ...v, ...patch }));
    setShown(PAGE);
  };
  const more = useCallback(() => setShown((n) => n + PAGE), []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && selected) setSelected(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selected]);

  const kindOptions = (
    ["all", "image", "video", "audio", "font", "other"] as KindFilter[]
  )
    .filter((k) => k === "all" || (kinds[k] ?? 0) > 0)
    .map((k) => ({
      id: k,
      label: `${k === "all" ? "All" : KIND_LABEL[k]} ${kinds[k] ?? 0}`,
    }));

  return (
    <div className="flex h-[calc(100vh-3rem)] min-h-[480px] flex-col">
      <Link
        to={`/projects/${id}`}
        className="inline-flex items-center gap-1 text-xs text-muted hover:text-fg"
      >
        <ChevronLeft size={14} aria-hidden /> {name || "Project"}
      </Link>
      <div className="mt-1 mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
        <h1 className="text-xl font-semibold tracking-tight">Assets</h1>
        {listing?.hasAssetsDir && (
          <span className="text-xs text-muted" aria-label="Asset summary">
            {listing.entries.length} files · {formatBytes(totalBytes) || "0 KB"}
            {listing.missing.length > 0 &&
              ` · ${listing.missing.length} missing`}
          </span>
        )}
        <span
          className="inline-flex items-center gap-1 text-[11px] text-subtle"
          title="Studio never changes, renames, moves or deletes assets."
        >
          <ShieldCheck size={12} aria-hidden /> Read-only
        </span>
        <Button
          size="sm"
          variant="ghost"
          className="ml-auto"
          icon={<RefreshCw size={13} />}
          loading={refreshing}
          onClick={() => void load()}
        >
          Refresh
        </Button>
      </div>

      {error && (
        <ErrorState
          title="Could not read the assets"
          message={error}
          onRetry={() => void load()}
        />
      )}
      {!listing && !error && <Skeleton className="h-64" />}

      {listing && !listing.hasAssetsDir && (
        <EmptyState
          icon={<FolderX size={20} />}
          title="This project has no assets folder"
          description="Explainroo looks for images, clips, music and fonts in an assets/ folder inside the project. Studio does not create it for you."
        />
      )}

      {listing && (listing.hasAssetsDir || listing.missing.length > 0) && (
        <>
          {listing.missing.length > 0 && (
            <div
              role="alert"
              className="mb-2 flex items-center gap-2 rounded-md border border-danger/30 bg-danger-soft px-3 py-2 text-xs"
            >
              <AlertTriangle
                size={14}
                className="shrink-0 text-danger"
                aria-hidden
              />
              <span className="flex-1">
                {listing.missing.length === 1
                  ? "1 file is"
                  : `${listing.missing.length} files are`}{" "}
                named in the project but not found on disk.
              </span>
              <Button
                size="sm"
                onClick={() =>
                  set({ status: "missing", kind: "all", folder: "", query: "" })
                }
              >
                Show missing
              </Button>
            </div>
          )}
          {listing.dynamic.length > 0 && (
            <p className="mb-2 flex items-start gap-2 rounded-md border border-line bg-surface px-3 py-2 text-xs text-muted">
              <Info size={14} className="mt-px shrink-0" aria-hidden />
              <span>
                Some asset paths are built while the video renders (for example{" "}
                <span className="font-mono">{listing.dynamic[0].pattern}</span>{" "}
                in {listing.dynamic[0].file}). Files they could name are marked
                "Can't tell" rather than unused.
              </span>
            </p>
          )}
          {listing.truncated && (
            <p className="mb-2 text-xs text-warning">
              This folder has more files than Studio lists at once; only the
              first 5000 are shown.
            </p>
          )}

          <div
            className="mb-3 flex flex-wrap items-center gap-2"
            role="toolbar"
            aria-label="Filter and sort assets"
          >
            <Segmented
              label="Type"
              options={kindOptions}
              value={view.kind}
              onChange={(k) => set({ kind: k })}
            />
            <div className="w-48">
              <Select
                aria-label="Status"
                value={view.status}
                onChange={(e) =>
                  set({ status: e.target.value as StatusFilter })
                }
              >
                <option value="all">Any status ({statuses.all})</option>
                {(["referenced", "none", "unknown", "missing"] as const).map(
                  (s) => (
                    <option key={s} value={s}>
                      {STATUS_LABEL[s]} ({statuses[s] ?? 0})
                    </option>
                  ),
                )}
              </Select>
            </div>
            {folders.length > 1 && (
              <div className="w-48">
                <Select
                  aria-label="Folder"
                  value={view.folder}
                  onChange={(e) => set({ folder: e.target.value })}
                >
                  <option value="">All folders</option>
                  {folders.map((f) => (
                    <option key={f} value={f}>
                      {f}
                    </option>
                  ))}
                </Select>
              </div>
            )}
            <div className="w-52">
              <Select
                aria-label="Sort by"
                value={view.sort}
                onChange={(e) => set({ sort: e.target.value as SortKey })}
              >
                <option value="name">Name</option>
                <option value="size">Size (largest first)</option>
                <option value="modified">Modified (newest first)</option>
                <option value="kind">Type</option>
                <option value="status">Status (problems first)</option>
              </Select>
            </div>
            <div className="relative ml-auto w-48">
              <Search
                size={13}
                className="pointer-events-none absolute top-1/2 left-2 -translate-y-1/2 text-subtle"
                aria-hidden
              />
              <Input
                aria-label="Search assets"
                placeholder="Search"
                value={view.query}
                onChange={(e) => set({ query: e.target.value })}
                className="pl-7"
              />
            </div>
          </div>

          <div className="flex min-h-0 flex-1 gap-3">
            <div className="min-w-0 flex-1 overflow-y-auto pr-1">
              {items.length === 0 ? (
                <EmptyState
                  title="The assets folder is empty"
                  description="Images, clips, music and fonts you put in assets/ appear here."
                />
              ) : visible.length === 0 ? (
                <EmptyState
                  title="No assets match"
                  actions={
                    <Button
                      size="sm"
                      onClick={() =>
                        set({
                          kind: "all",
                          status: "all",
                          folder: "",
                          query: "",
                        })
                      }
                    >
                      Clear filters
                    </Button>
                  }
                />
              ) : (
                <>
                  <ul
                    aria-label="Assets"
                    className="grid grid-cols-[repeat(auto-fill,minmax(10.5rem,1fr))] gap-2.5"
                  >
                    {visible.slice(0, shown).map((it) => (
                      <li key={it.relPath}>
                        <AssetTile
                          projectId={id}
                          item={it}
                          selected={it.relPath === selected}
                          onSelect={setSelected}
                        />
                      </li>
                    ))}
                  </ul>
                  {visible.length > shown && (
                    <div className="flex items-center justify-center gap-2 py-4 text-xs text-muted">
                      <MoreSentinel onVisible={more} />
                      Showing {shown} of {visible.length}
                      <Button size="sm" variant="ghost" onClick={more}>
                        Show more
                      </Button>
                    </div>
                  )}
                </>
              )}
            </div>
            {current && (
              <AssetDetailPanel
                key={current.relPath}
                projectId={id}
                item={current}
                onClose={() => setSelected(null)}
              />
            )}
          </div>
        </>
      )}
    </div>
  );
}
