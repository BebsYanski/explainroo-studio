import { useEffect, useState } from "react";
import { ExternalLink, Film } from "lucide-react";
import { Badge, Button, ErrorState, Segmented, Skeleton, useToast } from "../../components/ui";
import { errorMessage, openVideo, videoPreview, type RunRecord, type VideoPreview } from "../../lib/api";
import { formatDuration } from "../../lib/format";
import { RunStatusDot } from "../runs/labels";

function formatBytes(n: number): string {
  return n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/**
 * The rendered video: embedded player (served by Studio's loopback media server, because WebKitGTK
 * cannot play from app schemes), metadata from ffprobe, the latest Verify result, and opening it
 * externally.
 */
export function VideoPanel({ projectId, latestVerify, refreshKey }: { projectId: number; latestVerify: RunRecord | null; refreshKey: string }) {
  const { push } = useToast();
  const [draft, setDraft] = useState(false);
  const [preview, setPreview] = useState<VideoPreview | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [playError, setPlayError] = useState(false);

  useEffect(() => {
    let alive = true;
    videoPreview(projectId, draft)
      .then((p) => {
        if (!alive) return;
        setPreview(p);
        setError(null);
        setPlayError(false);
      })
      .catch((e) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [projectId, draft, refreshKey]);

  const m = preview?.media;
  return (
    <div className="space-y-3" aria-label="Rendered video">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Segmented<"final" | "draft">
          label="Which video"
          value={draft ? "draft" : "final"}
          onChange={(v) => setDraft(v === "draft")}
          options={[
            { id: "final", label: "Final" },
            { id: "draft", label: "Draft" },
          ]}
        />
        {preview && (
          <Button size="sm" icon={<ExternalLink size={13} />} onClick={() => openVideo(projectId, draft).catch((e) => push("error", errorMessage(e)))}>
            Open in video player
          </Button>
        )}
      </div>
      {error && <ErrorState message={error} />}
      {preview === undefined && !error && <Skeleton className="aspect-video" />}
      {preview === null && (
        <div className="flex items-center gap-2 text-xs text-muted">
          <Film size={14} aria-hidden /> No {draft ? "draft (out/draft.mp4)" : "video (out/video.mp4)"} yet. Run Render{draft ? " with Draft" : ""} to make it.
        </div>
      )}
      {preview && (
        <>
          {playError ? (
            <ErrorState
              title="This system cannot play the video inside Studio"
              message="Use Open in video player instead. The file itself is fine; the built-in player could not decode it on this system."
            />
          ) : (
            <video
              key={preview.path}
              controls
              preload="metadata"
              src={preview.url}
              onError={() => setPlayError(true)}
              className="w-full rounded-md border border-line bg-black"
              aria-label={`Video ${preview.relPath}`}
            />
          )}
          <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-xs sm:grid-cols-4">
            <div>
              <dt className="text-subtle">Duration</dt>
              <dd>{m ? formatDuration(m.durationSeconds * 1000) : "unknown"}</dd>
            </div>
            <div>
              <dt className="text-subtle">Resolution</dt>
              <dd>{m?.width && m.height ? `${m.width}×${m.height}` : "unknown"}</dd>
            </div>
            <div>
              <dt className="text-subtle">Codecs</dt>
              <dd>{m ? [m.videoCodec, m.audioCodec].filter(Boolean).join(" + ") || "unknown" : "unknown"}</dd>
            </div>
            <div>
              <dt className="text-subtle">Size</dt>
              <dd>{formatBytes(preview.sizeBytes)}</dd>
            </div>
          </dl>
          {preview.mediaError && <p className="text-xs text-warning">Could not read the video's details: {preview.mediaError}</p>}
          <p className="font-mono text-[11px] break-all text-subtle">{preview.path}</p>
          {!draft && (
            <div className="flex flex-wrap items-center gap-2 text-xs">
              <span className="text-subtle">Verify:</span>
              {latestVerify ? (
                <>
                  <RunStatusDot run={latestVerify} />
                  <span className="text-muted">{latestVerify.summary}</span>
                </>
              ) : (
                <Badge>not verified from Studio yet</Badge>
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}
