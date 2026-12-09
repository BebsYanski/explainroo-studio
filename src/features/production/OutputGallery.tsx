import { useEffect, useState } from "react";
import { ExternalLink, ImageOff } from "lucide-react";
import { Button, Dialog, ErrorState, Skeleton, useToast } from "../../components/ui";
import { errorMessage, listStageImages, openOutputImage, readOutputImage, type OutputImage } from "../../lib/api";
import { cn } from "../../lib/cn";

function formatBytes(n: number | null): string {
  if (n == null) return "";
  if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** Loads one image through Rust (as a data URL); the webview never reads files itself. */
function useImage(projectId: number, relPath: string, version: string) {
  const [src, setSrc] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    readOutputImage(projectId, relPath)
      .then((url) => alive && setSrc(url))
      .catch((e) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [projectId, relPath, version]);
  return { src, error };
}

function Thumb({ projectId, image, wide, onOpen }: { projectId: number; image: OutputImage; wide: boolean; onOpen: () => void }) {
  const { src, error } = useImage(projectId, image.relPath, String(image.modified));
  return (
    <button
      type="button"
      onClick={onOpen}
      aria-label={`Show ${image.label}`}
      className={cn("group overflow-hidden rounded-md border border-line bg-canvas text-left hover:border-line-strong", wide && "col-span-full")}
    >
      {src ? (
        <img src={src} alt={image.label} className="block w-full object-contain" />
      ) : error ? (
        <div className="flex aspect-video items-center justify-center p-2 text-[11px] text-danger">{error}</div>
      ) : (
        <Skeleton className="aspect-video rounded-none" />
      )}
      <div className="flex items-center justify-between gap-2 border-t border-line px-2 py-1 text-[11px]">
        <span className="truncate font-medium">{image.label}</span>
        <span className="shrink-0 text-subtle">{formatBytes(image.sizeBytes)}</span>
      </div>
    </button>
  );
}

function FullView({ projectId, image, onClose }: { projectId: number; image: OutputImage; onClose: () => void }) {
  const { push } = useToast();
  const { src, error } = useImage(projectId, image.relPath, String(image.modified));
  return (
    <Dialog
      open
      wide
      onClose={onClose}
      title={image.label}
      description={<span className="font-mono text-xs">{image.relPath}</span>}
      footer={
        <>
          <Button icon={<ExternalLink size={14} />} onClick={() => openOutputImage(projectId, image.relPath).catch((e) => push("error", errorMessage(e)))}>
            Open in image viewer
          </Button>
          <Button variant="primary" onClick={onClose}>
            Close
          </Button>
        </>
      }
    >
      {error ? <ErrorState message={error} /> : src ? <img src={src} alt={image.label} className="w-full rounded-md border border-line" /> : <Skeleton className="aspect-video" />}
    </Dialog>
  );
}

/** The contact sheet or the stills of a project, as thumbnails with a full-size view. */
export function OutputGallery({ projectId, stage, refreshKey }: { projectId: number; stage: "sheet" | "still"; refreshKey: string }) {
  const [images, setImages] = useState<OutputImage[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<OutputImage | null>(null);

  useEffect(() => {
    let alive = true;
    listStageImages(projectId, stage)
      .then((list) => alive && setImages(list))
      .catch((e) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [projectId, stage, refreshKey]);

  if (error) return <ErrorState message={error} />;
  if (!images) return <Skeleton className="h-32" />;
  const made = images.filter((i) => i.exists);
  const missing = images.filter((i) => !i.exists);
  return (
    <div className="space-y-2" aria-label={stage === "sheet" ? "Contact sheet image" : "Still images"}>
      {made.length === 0 ? (
        <div className="flex items-center gap-2 text-xs text-muted">
          <ImageOff size={14} aria-hidden /> No {stage === "sheet" ? "contact sheet" : "stills"} yet. Run the stage to make {stage === "sheet" ? "it" : "them"}.
        </div>
      ) : (
        <div className={cn("grid gap-2", stage === "sheet" ? "grid-cols-1" : "grid-cols-2 sm:grid-cols-3")}>
          {made.map((img) => (
            <Thumb key={img.relPath} projectId={projectId} image={img} wide={stage === "sheet"} onOpen={() => setOpen(img)} />
          ))}
        </div>
      )}
      {made.length > 0 && missing.length > 0 && (
        <p className="text-xs text-warning">Not made yet: {missing.map((m) => m.label).join(", ")}</p>
      )}
      {open && <FullView projectId={projectId} image={open} onClose={() => setOpen(null)} />}
    </div>
  );
}
