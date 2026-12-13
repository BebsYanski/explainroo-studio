import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { ExternalLink, FolderOpen, X } from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  Skeleton,
  useToast,
} from "../../components/ui";
import {
  assetDetails,
  assetMediaUrl,
  errorMessage,
  openAsset,
  revealAsset,
  type AssetDetails,
  type RefSite,
} from "../../lib/api";
import { formatBytes, formatClock } from "../../lib/format";
import { detailsKey, KindIcon } from "./AssetTile";
import { cachedLoad } from "./lazy";
import { KIND_LABEL, STATUS_LABEL, STATUS_TONE, type AssetItem } from "./model";

function SiteLink({ projectId, site }: { projectId: number; site: RefSite }) {
  return (
    <Link
      to={`/projects/${projectId}/files?file=${encodeURIComponent(site.file)}`}
      className="font-mono text-accent hover:underline"
    >
      {site.file}:{site.line}
    </Link>
  );
}

function Preview({ projectId, item }: { projectId: number; item: AssetItem }) {
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const previewable =
    item.status !== "missing" &&
    !item.link &&
    (item.kind === "image" || item.kind === "audio" || item.kind === "video");
  useEffect(() => {
    if (!previewable) return;
    let alive = true;
    assetMediaUrl(projectId, item.relPath)
      .then((u) => alive && setUrl(u))
      .catch((e) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [previewable, projectId, item.relPath, item.version]);

  if (!previewable)
    return (
      <div className="flex aspect-video items-center justify-center rounded-md bg-canvas text-subtle">
        <KindIcon kind={item.kind} size={32} />
      </div>
    );
  if (error)
    return (
      <p className="rounded-md bg-danger-soft p-3 text-xs text-danger">
        {error}
      </p>
    );
  if (!url) return <Skeleton className="aspect-video" />;
  // `key` reloads the element when the file changes on disk.
  if (item.kind === "image")
    return (
      <img
        key={item.version}
        src={url}
        alt={`Preview of ${item.name}`}
        className="max-h-80 w-full rounded-md bg-canvas object-contain"
      />
    );
  if (item.kind === "video")
    return (
      <video
        key={item.version}
        src={url}
        controls
        preload="metadata"
        aria-label={`Preview of ${item.name}`}
        className="max-h-80 w-full rounded-md bg-black"
      />
    );
  return (
    <audio
      key={item.version}
      src={url}
      controls
      preload="metadata"
      aria-label={`Preview of ${item.name}`}
      className="w-full"
    />
  );
}

function Row({
  label,
  children,
}: {
  label: string;
  children: React.ReactNode;
}) {
  if (children == null || children === "") return null;
  return (
    <>
      <dt className="text-subtle">{label}</dt>
      <dd className="min-w-0 break-words">{children}</dd>
    </>
  );
}

export function AssetDetailPanel({
  projectId,
  item,
  onClose,
}: {
  projectId: number;
  item: AssetItem;
  onClose: () => void;
}) {
  const { push } = useToast();
  const [details, setDetails] = useState<AssetDetails | null>(null);
  const [loading, setLoading] = useState(false);
  const readable = item.status !== "missing" && !item.link;

  useEffect(() => {
    if (!readable) return;
    let alive = true;
    setLoading(true); // eslint-disable-line react-hooks/set-state-in-effect -- a new file starts loading
    cachedLoad(detailsKey(projectId, item), () =>
      assetDetails(projectId, item.relPath),
    )
      .then((d) => alive && setDetails(d))
      .catch((e) => alive && push("error", errorMessage(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
      setDetails(null);
    };
  }, [readable, projectId, item, push]);

  const act = (fn: (id: number, rel: string) => Promise<void>) => () =>
    fn(projectId, item.relPath).catch((e) => push("error", errorMessage(e)));
  const codecs = [details?.videoCodec, details?.audioCodec]
    .filter(Boolean)
    .join(" + ");

  return (
    <aside
      aria-label="Asset details"
      className="flex w-80 shrink-0 flex-col overflow-y-auto rounded-(--radius-card) border border-line bg-surface"
    >
      <header className="flex items-start gap-2 border-b border-line p-3">
        <div className="min-w-0 flex-1">
          <h2
            className="truncate font-mono text-sm font-medium"
            title={item.relPath}
          >
            {item.name}
          </h2>
          <p className="truncate text-xs text-subtle">{item.folder}</p>
        </div>
        <IconButton
          label="Close details"
          size="sm"
          icon={<X size={14} />}
          onClick={onClose}
        />
      </header>
      <div className="space-y-4 p-3 text-xs">
        <Preview projectId={projectId} item={item} />
        <div className="flex flex-wrap items-center gap-1.5">
          <Badge tone={STATUS_TONE[item.status]}>
            {STATUS_LABEL[item.status]}
          </Badge>
          <Badge>{KIND_LABEL[item.kind]}</Badge>
          {item.link && <Badge tone="info">Link</Badge>}
        </div>

        {item.status === "missing" && (
          <p className="rounded-md border border-danger/30 bg-danger-soft p-2.5">
            Named in{" "}
            {item.sites.map((s, i) => (
              <span key={i}>
                {i > 0 && ", "}
                <SiteLink projectId={projectId} site={s} />
              </span>
            ))}{" "}
            but there is no file at{" "}
            <span className="font-mono">{item.relPath}</span>. Explainroo will
            fail on it. Add the file, or change the reference in Files. Studio
            does not change references itself.
          </p>
        )}
        {item.link && (
          <p className="text-muted">
            This is a symbolic link. Studio does not follow links, so it shows
            no preview and does not open it.
          </p>
        )}

        {readable && (
          <dl className="grid grid-cols-[6rem_1fr] gap-x-2 gap-y-1.5">
            <Row label="Size">{formatBytes(item.size)}</Row>
            {loading && !details ? (
              <>
                <dt className="text-subtle">Details</dt>
                <dd>
                  <Skeleton className="h-3 w-24" />
                </dd>
              </>
            ) : (
              <>
                <Row label="Format">
                  {details?.format ?? item.ext.toUpperCase()}
                </Row>
                <Row label="Dimensions">
                  {details?.width && details.height
                    ? `${details.width} × ${details.height}`
                    : ""}
                </Row>
                <Row label="Duration">
                  {formatClock(details?.durationSeconds)}
                </Row>
                <Row label="Codecs">{codecs}</Row>
              </>
            )}
            <Row label="Modified">
              {item.modifiedMs
                ? new Date(item.modifiedMs).toLocaleString()
                : ""}
            </Row>
            <Row label="Path">
              <span className="font-mono">{item.relPath}</span>
            </Row>
          </dl>
        )}
        {details?.note && <p className="text-muted">{details.note}</p>}

        {item.status === "referenced" && (
          <section>
            <h3 className="mb-1 font-medium">Used in</h3>
            {item.viaFolder && (
              <p className="mb-1 text-muted">
                Through its folder{" "}
                <span className="font-mono">{item.viaFolder}</span>:
              </p>
            )}
            <ul className="space-y-0.5">
              {item.sites.map((s, i) => (
                <li key={i}>
                  <SiteLink projectId={projectId} site={s} />
                </li>
              ))}
            </ul>
          </section>
        )}
        {item.status === "unknown" && (
          <section>
            <h3 className="mb-1 font-medium">Can't tell whether it is used</h3>
            <p className="mb-1 text-muted">
              These paths are built while the video renders, and could name this
              file:
            </p>
            <ul className="space-y-0.5">
              {item.builtBy.map((d, i) => (
                <li key={i}>
                  <SiteLink projectId={projectId} site={d} />{" "}
                  <span className="font-mono text-muted">{d.pattern}</span>
                </li>
              ))}
            </ul>
          </section>
        )}
        {item.status === "none" && (
          <p className="text-muted">
            No reference found: the project's scene and settings files never
            name this file. It may be left over, or used in a way Studio cannot
            see. Studio never deletes it.
          </p>
        )}

        {readable && (
          <div className="flex flex-wrap gap-1.5 border-t border-line pt-3">
            <Button
              size="sm"
              icon={<ExternalLink size={13} />}
              onClick={act(openAsset)}
            >
              Open
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<FolderOpen size={13} />}
              onClick={act(revealAsset)}
            >
              Show in folder
            </Button>
          </div>
        )}
      </div>
    </aside>
  );
}
