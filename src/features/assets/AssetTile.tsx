import { memo, useEffect, useRef, useState } from "react";
import {
  FileQuestion,
  Film,
  Image as ImageIcon,
  Link2,
  Music,
  Type,
} from "lucide-react";
import { Badge } from "../../components/ui";
import {
  assetDetails,
  assetThumbnail,
  type AssetDetails,
  type AssetKind,
} from "../../lib/api";
import { cn } from "../../lib/cn";
import { formatBytes, formatClock } from "../../lib/format";
import { cachedLoad, useNearViewport } from "./lazy";
import { STATUS_LABEL, STATUS_TONE, type AssetItem } from "./model";

export function KindIcon({
  kind,
  size = 22,
}: {
  kind: AssetKind;
  size?: number;
}) {
  const Icon =
    kind === "image"
      ? ImageIcon
      : kind === "video"
        ? Film
        : kind === "audio"
          ? Music
          : kind === "font"
            ? Type
            : FileQuestion;
  return <Icon size={size} aria-hidden />;
}

export const thumbKey = (projectId: number, it: AssetItem) =>
  `${projectId}|${it.relPath}|${it.version}|thumb`;
export const detailsKey = (projectId: number, it: AssetItem) =>
  `${projectId}|${it.relPath}|${it.version}|details`;

/** Short facts for a tile: "1920×1080", "0:12". */
export function shortFacts(d: AssetDetails | null): string {
  if (!d) return "";
  const parts = [];
  if (d.width && d.height) parts.push(`${d.width}×${d.height}`);
  if (d.durationSeconds != null) parts.push(formatClock(d.durationSeconds));
  return parts.join(" · ");
}

export const AssetTile = memo(function AssetTile({
  projectId,
  item,
  selected,
  onSelect,
}: {
  projectId: number;
  item: AssetItem;
  selected: boolean;
  onSelect: (relPath: string) => void;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const near = useNearViewport(ref);
  const [thumb, setThumb] = useState<string | null>(null);
  const [details, setDetails] = useState<AssetDetails | null>(null);
  const readable = item.status !== "missing" && !item.link;

  useEffect(() => {
    if (!near || !readable) return;
    let alive = true;
    if (item.kind === "image" || item.kind === "video") {
      cachedLoad(thumbKey(projectId, item), () =>
        assetThumbnail(projectId, item.relPath),
      )
        .then((t) => alive && setThumb(t))
        .catch(() => {});
    }
    if (item.kind !== "font" && item.kind !== "other") {
      cachedLoad(detailsKey(projectId, item), () =>
        assetDetails(projectId, item.relPath),
      )
        .then((d) => alive && setDetails(d))
        .catch(() => {});
    }
    return () => {
      alive = false;
    };
  }, [near, readable, projectId, item]);

  const facts = shortFacts(details);
  return (
    <button
      ref={ref}
      type="button"
      onClick={() => onSelect(item.relPath)}
      aria-pressed={selected}
      aria-label={`${item.relPath}, ${STATUS_LABEL[item.status]}`}
      className={cn(
        "group flex w-full flex-col overflow-hidden rounded-(--radius-card) border bg-surface text-left transition-colors hover:border-line-strong focus-visible:outline-2 focus-visible:outline-focus",
        selected ? "border-accent ring-1 ring-accent" : "border-line",
        item.status === "missing" && "border-dashed border-danger/50",
      )}
    >
      <div className="relative flex aspect-video w-full items-center justify-center bg-canvas text-subtle">
        {thumb ? (
          <img
            src={thumb}
            alt=""
            className="max-h-full max-w-full object-contain"
            draggable={false}
          />
        ) : (
          <KindIcon kind={item.kind} />
        )}
        {item.link && (
          <span
            className="absolute top-1.5 left-1.5 rounded bg-raised/90 p-1"
            title="Symbolic link (not followed)"
          >
            <Link2 size={12} aria-hidden />
          </span>
        )}
        {facts && (
          <span className="absolute right-1.5 bottom-1.5 rounded bg-canvas/85 px-1.5 py-0.5 text-[10px] tabular-nums text-fg">
            {facts}
          </span>
        )}
      </div>
      <div className="flex min-w-0 flex-col gap-1 p-2">
        <span className="truncate font-mono text-xs" title={item.relPath}>
          {item.name}
        </span>
        <span className="flex items-center gap-1.5">
          <Badge tone={STATUS_TONE[item.status]}>
            {STATUS_LABEL[item.status]}
          </Badge>
          <span className="ml-auto truncate text-[11px] text-subtle">
            {item.ext.toUpperCase()}
            {item.size != null && ` · ${formatBytes(item.size)}`}
          </span>
        </span>
      </div>
    </button>
  );
});
