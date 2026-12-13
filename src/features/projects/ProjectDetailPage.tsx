import { useCallback, useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import {
  Archive,
  ArchiveRestore,
  ChevronLeft,
  Code2,
  FileJson,
  FileText,
  Images,
  FolderOpen,
  HardDrive,
  Info,
  Pencil,
  StickyNote,
} from "lucide-react";
import {
  Button,
  Card,
  CardBody,
  CardHeader,
  ErrorState,
  IconButton,
  Input,
  LoadingRegion,
  Skeleton,
  Textarea,
  useToast,
} from "../../components/ui";
import {
  errorMessage,
  getProjectDetail,
  markProjectOpened,
  getEnvironment,
  openProjectFolder,
  openProjectInEditor,
  renameProject,
  setProjectArchived,
  setProjectDescription,
  type PaidVoice,
} from "../../lib/api";
import { useAsync } from "../../lib/hooks";
import { absoluteTime } from "../../lib/format";
import { cn } from "../../lib/cn";
import { LifecycleBadge, NOT_STARTED_HINT, ProductionStatusDot, ProjectFlags } from "./status";
import { DiagnosticsCard } from "../runs/DiagnosticsCard";
import { ProductionCard } from "../production/ProductionCard";

const paidText: Record<PaidVoice, string> = {
  no: "No paid voice found in video.json",
  yes: "Paid voice provider configured",
  unknown: "Could not tell (unrecognised voice settings)",
};

function BackLink() {
  return (
    <Link to="/projects" className="inline-flex items-center gap-1 text-xs text-muted hover:text-fg">
      <ChevronLeft size={14} aria-hidden /> Projects
    </Link>
  );
}

export default function ProjectDetailPage() {
  const { id: idParam } = useParams();
  const id = Number(idParam);
  const { push } = useToast();
  const navigate = useNavigate();
  const load = useCallback(() => getProjectDetail(id), [id]);
  const { data, error, loading, reload, setData } = useAsync(load);
  const [editing, setEditing] = useState(false);
  const [nameDraft, setNameDraft] = useState("");
  const [descDraft, setDescDraft] = useState<string | null>(null);
  const [saving, setSaving] = useState<"name" | "note" | "archive" | null>(null);

  const [hasEditor, setHasEditor] = useState(false);
  useEffect(() => {
    let alive = true;
    getEnvironment(false)
      .then((env) => alive && setHasEditor(env.tools.some((t) => t.id === "vscode" && t.state === "ready")))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  // Opening the page counts as opening the project (for "recently opened"). Failure is harmless.
  useEffect(() => {
    if (Number.isFinite(id)) markProjectOpened(id).catch(() => {});
  }, [id]);

  if (error && !data) {
    return (
      <div className="space-y-4">
        <BackLink />
        <ErrorState title="Could not load this project" message={error} onRetry={reload} />
      </div>
    );
  }
  if (loading && !data) {
    return (
      <div className="space-y-4">
        <BackLink />
        <LoadingRegion label="Loading project">
          <Skeleton className="h-8 w-64" />
          <Skeleton className="mt-2 h-4 w-96" />
          <div className="mt-6 grid gap-4 lg:grid-cols-3">
            <Skeleton className="h-48 rounded-(--radius-card) lg:col-span-2" />
            <Skeleton className="h-48 rounded-(--radius-card)" />
          </div>
        </LoadingRegion>
      </div>
    );
  }
  if (!data) return null;

  const { project, detail } = data;
  const note = descDraft ?? project.description ?? "";
  const noteDirty = note.trim() !== (project.description ?? "");

  const saveName = () => {
    setSaving("name");
    renameProject(id, nameDraft)
      .then((p) => {
        setEditing(false);
        setData({ ...data, project: p });
        push("success", "Display name updated. The folder on disk was not renamed.");
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setSaving(null));
  };

  const toggleArchive = () => {
    setSaving("archive");
    setProjectArchived(id, !project.archived)
      .then((p) => {
        setData({ ...data, project: p });
        push("success", project.archived ? "Project restored." : "Project archived. Nothing was deleted.");
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setSaving(null));
  };

  const saveNote = () => {
    setSaving("note");
    setProjectDescription(id, note)
      .then((p) => {
        setData({ ...data, project: p });
        setDescDraft(null);
        push("success", "Note saved.");
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setSaving(null));
  };

  const openFolder = () => {
    openProjectFolder(id).catch((e) => push("error", errorMessage(e)));
  };

  const unavailable = project.missing || !detail.available;

  return (
    <div>
      <BackLink />
      <header className="mt-2 mb-6 flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          {editing ? (
            <form
              className="flex max-w-xl items-center gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                saveName();
              }}
            >
              <Input
                autoFocus
                value={nameDraft}
                onChange={(e) => setNameDraft(e.target.value)}
                onKeyDown={(e) => e.key === "Escape" && setEditing(false)}
                aria-label="Display name"
                className="text-base"
              />
              <Button type="submit" variant="primary" loading={saving === "name"}>
                Save
              </Button>
              <Button variant="ghost" onClick={() => setEditing(false)}>
                Cancel
              </Button>
            </form>
          ) : (
            <div className="flex items-center gap-1.5">
              <h1 className="truncate text-xl font-semibold tracking-tight">{project.displayName}</h1>
              <IconButton
                size="sm"
                label="Rename display name"
                icon={<Pencil size={14} />}
                onClick={() => {
                  setNameDraft(project.displayName);
                  setEditing(true);
                }}
              />
            </div>
          )}
          <div className="mt-1 font-mono text-xs break-all text-muted">{project.path}</div>
          <div className="mt-2 flex flex-wrap gap-1.5">
            <ProjectFlags project={{ missing: unavailable, isTemplate: project.isTemplate }} />
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button icon={<FileText size={15} />} disabled={!detail.available} onClick={() => navigate(`/projects/${id}/files`)}>
            Files
          </Button>
          <Button icon={<Images size={15} />} disabled={!detail.available} onClick={() => navigate(`/projects/${id}/assets`)}>
            Assets
          </Button>
          <Button icon={<FolderOpen size={15} />} onClick={openFolder} disabled={!detail.available}>
            Open folder
          </Button>
          {hasEditor && (
            <Button
              icon={<Code2 size={15} />}
              disabled={!detail.available}
              onClick={() => openProjectInEditor(id).catch((e) => push("error", errorMessage(e)))}
            >
              Open in VS Code
            </Button>
          )}
          <Button
            icon={project.archived ? <ArchiveRestore size={15} /> : <Archive size={15} />}
            loading={saving === "archive"}
            onClick={toggleArchive}
          >
            {project.archived ? "Restore" : "Archive"}
          </Button>
        </div>
      </header>

      {unavailable && (
        <ErrorState
          className="mb-4"
          title="Project folder unavailable"
          message="The project folder or its video.json cannot be found. It may have been moved, renamed or be on a disconnected drive."
          onRetry={reload}
        />
      )}

      <div className="grid gap-4 lg:grid-cols-3">
        <div className="space-y-4 lg:col-span-2">
          <Card>
            <CardHeader title="Status" icon={<Info size={16} />} description="Lifecycle and production are tracked separately." />
            <dl className="divide-y divide-line text-sm">
              <div className="flex items-center gap-4 px-4 py-3">
                <dt className="w-28 shrink-0 text-muted">Lifecycle</dt>
                <dd className="flex items-center gap-2">
                  <LifecycleBadge archived={project.archived} />
                  <span className="text-xs text-subtle">
                    {project.archived ? "Hidden from active lists. Nothing was deleted." : "Shown in active lists."}
                  </span>
                </dd>
              </div>
              <div className="flex items-start gap-4 px-4 py-3">
                <dt className="w-28 shrink-0 text-muted">Production</dt>
                <dd>
                  <ProductionStatusDot status={project.production} />
                  {project.production === "notStarted" && <p className="mt-1 text-xs text-subtle">{NOT_STARTED_HINT}</p>}
                </dd>
              </div>
            </dl>
          </Card>

          <ProductionCard projectId={project.id} />

          <DiagnosticsCard projectId={project.id} disabled={!detail.available} />

          <Card>
            <CardHeader title="video.json" icon={<FileJson size={16} />} description="Read-only summary" />
            <CardBody>
              {detail.videoError && <p className="text-sm text-danger">{detail.videoError}</p>}
              {!detail.available && <p className="text-sm text-muted">Not available while the folder is missing.</p>}
              {detail.video && (
                <dl className="grid grid-cols-[7rem_1fr] gap-x-4 gap-y-2 text-sm">
                  <Row label="Title" value={detail.video.title} empty="(none)" />
                  <Row label="Size" value={detail.video.size} />
                  <Row label="Language" value={detail.video.language} />
                  <Row label="Voice" value={detail.video.voice} />
                  <Row label="Theme" value={detail.video.theme} mono />
                  <dt className="text-muted">Paid voice</dt>
                  <dd>
                    <span className={cn(detail.video.paidVoice === "yes" && "font-medium text-warning")}>
                      {paidText[detail.video.paidVoice]}
                    </span>
                    <p className="mt-0.5 text-xs text-subtle">
                      A hint only, read from video.json. Studio will confirm cost with a voice estimate before any run.
                    </p>
                  </dd>
                </dl>
              )}
            </CardBody>
          </Card>

          <Card>
            <CardHeader title="On disk" icon={<HardDrive size={16} />} description="Existence checks only; no file contents are read" />
            <ul className="grid gap-x-6 px-4 py-2 text-sm sm:grid-cols-2">
              {detail.files.map((f) => (
                <li key={f.name} className="flex items-center justify-between border-b border-line py-1.5 last:border-0 sm:[&:nth-last-child(2)]:border-0">
                  <span className="font-mono text-xs">
                    {f.name}
                    {f.expected === "folder" ? "/" : ""}
                  </span>
                  <span className={cn("text-xs", f.present ? "text-success" : "text-subtle")}>
                    {f.present ? "present" : "absent"}
                  </span>
                </li>
              ))}
            </ul>
          </Card>
        </div>

        <div className="space-y-4">
          <Card>
            <CardHeader title="Studio note" icon={<StickyNote size={16} />} description="Stored in Studio's database only. Never written to the project." />
            <CardBody className="space-y-2">
              <Textarea
                aria-label="Studio note"
                value={note}
                onChange={(e) => setDescDraft(e.target.value)}
                rows={5}
                placeholder="Ideas, status, reminders…"
              />
              <div className="flex items-center justify-between">
                <span className="text-xs text-subtle">{noteDirty ? "Unsaved changes" : ""}</span>
                <Button size="sm" variant={noteDirty ? "primary" : "secondary"} disabled={!noteDirty} loading={saving === "note"} onClick={saveNote}>
                  Save note
                </Button>
              </div>
            </CardBody>
          </Card>
          <Card>
            <CardHeader title="Registration" icon={<Info size={16} />} />
            <dl className="grid grid-cols-[6.5rem_1fr] gap-x-3 gap-y-2 px-4 py-3 text-sm">
              <dt className="text-muted">Added</dt>
              <dd>{absoluteTime(project.addedAt)}</dd>
              <dt className="text-muted">Folder name</dt>
              <dd className="truncate font-mono text-xs leading-5">{project.path.split(/[\\/]/).pop()}</dd>
            </dl>
          </Card>
        </div>
      </div>
    </div>
  );
}

function Row({ label, value, empty = "(not set)", mono = false }: { label: string; value: string | null; empty?: string; mono?: boolean }) {
  return (
    <>
      <dt className="text-muted">{label}</dt>
      <dd className={cn("break-all", mono && "font-mono text-xs leading-5", !value && "text-subtle")}>{value ?? empty}</dd>
    </>
  );
}

