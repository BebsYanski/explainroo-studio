import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router-dom";
import { ChevronLeft, FileCode2, FileJson, FileText, History, RotateCcw, Save, Undo2 } from "lucide-react";
import { Badge, Button, ConfirmDialog, ErrorState, Skeleton, useToast } from "../../components/ui";
import {
  errorMessage,
  getActiveRuns,
  getProjectDetail,
  listFileBackups,
  listProjectFiles,
  projectFileStamp,
  readProjectFile,
  restoreFileBackup,
  saveProjectFile,
  type BackupEntry,
  type FileContent,
  type FileEntry,
  type FileStamp,
} from "../../lib/api";
import { absoluteTime } from "../../lib/format";
import { cn } from "../../lib/cn";

const CodeEditor = lazy(() => import("./CodeEditor"));
const POLL_MS = 3000;

/** Unsaved edits survive switching files or pages within a session (keyed by project and path). */
const drafts = new Map<string, { base: string; text: string }>();
export const clearDraftsForTests = () => drafts.clear();

function icon(lang: string) {
  if (lang === "json") return <FileJson size={14} aria-hidden />;
  if (lang === "javascript") return <FileCode2 size={14} aria-hidden />;
  return <FileText size={14} aria-hidden />;
}

type Pending = { kind: "switch"; to: string } | { kind: "overwrite" } | { kind: "reload" } | { kind: "restore"; backup: BackupEntry };

export default function FilesPage() {
  const id = Number(useParams().id);
  const [params] = useSearchParams();
  const wanted = params.get("file");
  const { push } = useToast();
  const [name, setName] = useState("");
  const [files, setFiles] = useState<FileEntry[] | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [current, setCurrent] = useState<string | null>(null);
  const [file, setFile] = useState<FileContent | null>(null);
  const [text, setText] = useState("");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [conflict, setConflict] = useState<FileStamp | null>(null);
  const [saving, setSaving] = useState(false);
  const [pending, setPending] = useState<Pending | null>(null);
  const [showBackups, setShowBackups] = useState(false);
  const [backups, setBackups] = useState<BackupEntry[] | null>(null);
  const [runActive, setRunActive] = useState(false);
  const dirty = file != null && text !== file.text;
  const key = (rel: string) => `${id}:${rel}`;

  useEffect(() => {
    getProjectDetail(id)
      .then((d) => setName(d.project.displayName))
      .catch(() => {});
    listProjectFiles(id)
      .then((f) => {
        setFiles(f);
        setCurrent((c) => c ?? f.find((x) => x.relPath === wanted)?.relPath ?? f[0]?.relPath ?? null);
      })
      .catch((e) => setListError(errorMessage(e)));
    getActiveRuns()
      .then((r) => setRunActive(r.some((x) => x.projectId === id)))
      .catch(() => {});
    // `wanted` (?file=) only picks the first file shown; it does not reload the list.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  const load = useCallback(
    (rel: string, notice?: string) => {
      readProjectFile(id, rel)
        .then((f) => {
          setLoadError(null);
          setConflict(null);
          setFile(f);
          const d = drafts.get(key(rel));
          if (d && d.base === f.stamp.sha256 && d.text !== f.text) {
            setText(d.text);
            push("info", "Your unsaved changes to this file were kept.");
          } else {
            drafts.delete(key(rel));
            setText(f.text);
          }
          if (notice) push("info", notice);
        })
        .catch((e) => setLoadError(errorMessage(e)));
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [id, push],
  );

  useEffect(() => {
    if (current) load(current);
  }, [current, load]);

  // Remember edits so a page change does not lose them.
  useEffect(() => {
    if (!file) return;
    if (dirty) drafts.set(key(file.relPath), { base: file.stamp.sha256, text });
    else drafts.delete(key(file.relPath));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [text, file]);

  // Notice changes made outside Studio (VS Code, Explainroo, git).
  useEffect(() => {
    if (!file) return;
    const timer = window.setInterval(() => {
      projectFileStamp(id, file.relPath)
        .then((s) => {
          if (s.sha256 === file.stamp.sha256) return;
          if (dirty) setConflict(s);
          else load(file.relPath, `${file.relPath} changed outside Studio and was reloaded.`);
        })
        .catch(() => {});
    }, POLL_MS);
    return () => window.clearInterval(timer);
  }, [id, file, dirty, load]);

  const save = (expected?: string) => {
    if (!file || saving) return;
    setSaving(true);
    saveProjectFile(id, file.relPath, text, expected ?? file.stamp.sha256)
      .then((out) => {
        if (out.kind === "conflict") {
          setConflict(out.current);
          return;
        }
        setFile({ ...file, text, stamp: out.stamp });
        setConflict(null);
        drafts.delete(key(file.relPath));
        push("success", out.backupId ? `Saved ${file.relPath}. The previous version was backed up.` : `${file.relPath} had no changes.`);
        if (showBackups) listFileBackups(id, file.relPath).then(setBackups).catch(() => {});
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setSaving(false));
  };

  const open = (rel: string) => {
    if (rel === current) return;
    if (dirty) setPending({ kind: "switch", to: rel });
    else switchTo(rel);
  };
  const switchTo = (rel: string) => {
    setShowBackups(false);
    setBackups(null);
    setCurrent(rel);
  };

  const toggleBackups = () => {
    if (!file) return;
    const next = !showBackups;
    setShowBackups(next);
    if (next) listFileBackups(id, file.relPath).then(setBackups).catch((e) => push("error", errorMessage(e)));
  };

  const confirmPending = () => {
    const p = pending;
    setPending(null);
    if (!p || !file) return;
    if (p.kind === "switch") {
      drafts.delete(key(file.relPath));
      switchTo(p.to);
    } else if (p.kind === "reload") {
      drafts.delete(key(file.relPath));
      load(file.relPath);
    } else if (p.kind === "overwrite" && conflict) {
      save(conflict.sha256);
    } else if (p.kind === "restore") {
      restoreFileBackup(id, p.backup.id, file.stamp.sha256)
        .then((out) => {
          if (out.kind === "conflict") return setConflict(out.current);
          drafts.delete(key(file.relPath));
          load(file.relPath, "Backup restored. The version it replaced was backed up too.");
          listFileBackups(id, file.relPath).then(setBackups).catch(() => {});
        })
        .catch((e) => push("error", errorMessage(e)));
    }
  };

  return (
    <div className="flex h-[calc(100vh-3rem)] min-h-[480px] flex-col">
      <Link to={`/projects/${id}`} className="inline-flex items-center gap-1 text-xs text-muted hover:text-fg">
        <ChevronLeft size={14} aria-hidden /> {name || "Project"}
      </Link>
      <h1 className="mt-1 mb-3 text-xl font-semibold tracking-tight">Files</h1>
      {runActive && (
        <p className="mb-2 rounded-md border border-warning/30 bg-warning-soft px-3 py-1.5 text-xs" role="status">
          A run is active for this project. Explainroo may already have read these files; saved changes apply to the next run.
        </p>
      )}
      {listError && <ErrorState title="Could not list the files" message={listError} />}
      <div className="flex min-h-0 flex-1 gap-3">
        <nav aria-label="Project files" className="w-56 shrink-0 overflow-y-auto rounded-(--radius-card) border border-line bg-surface p-1.5">
          {!files && !listError && <Skeleton className="h-40" />}
          {files?.length === 0 && <p className="p-2 text-xs text-muted">No editable text files.</p>}
          {files?.map((f) => (
            <button
              key={f.relPath}
              type="button"
              onClick={() => open(f.relPath)}
              aria-current={f.relPath === current ? "true" : undefined}
              className={cn(
                "flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs hover:bg-hover",
                f.relPath === current && "bg-hover font-medium",
                f.main && "text-fg",
                !f.main && "text-muted",
              )}
            >
              {icon(f.language)}
              <span className="truncate font-mono">{f.relPath}</span>
              {f.relPath === current && dirty && <span className="ml-auto h-1.5 w-1.5 shrink-0 rounded-full bg-accent" aria-label="unsaved changes" />}
            </button>
          ))}
        </nav>
        <section className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-(--radius-card) border border-line bg-surface" aria-label="Editor">
          {loadError && <ErrorState className="m-3" title="Could not open the file" message={loadError} />}
          {file && (
            <>
              <header className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
                <span className="font-mono text-sm">{file.relPath}</span>
                {dirty ? <Badge tone="accent">Unsaved changes</Badge> : <Badge>Saved</Badge>}
                <span className="text-[11px] text-subtle">{file.language}</span>
                <div className="ml-auto flex gap-1.5">
                  <Button size="sm" variant="ghost" icon={<History size={13} />} aria-expanded={showBackups} onClick={toggleBackups}>
                    Backups
                  </Button>
                  <Button size="sm" variant="ghost" icon={<Undo2 size={13} />} disabled={!dirty} onClick={() => setPending({ kind: "reload" })}>
                    Discard
                  </Button>
                  <Button size="sm" variant="primary" icon={<Save size={13} />} disabled={!dirty || conflict != null} loading={saving} onClick={() => save()} title="Save (Ctrl+S)">
                    Save
                  </Button>
                </div>
              </header>
              {conflict && (
                <div role="alert" className="flex flex-wrap items-center gap-2 border-b border-danger/30 bg-danger-soft px-3 py-2 text-xs">
                  <span className="flex-1">
                    <strong>{file.relPath} changed outside Studio</strong> since you opened it (now {conflict.size} bytes). Saving would replace those changes, so Studio did not save.
                  </span>
                  <Button size="sm" onClick={() => setPending({ kind: "reload" })}>
                    Load their version
                  </Button>
                  <Button size="sm" variant="danger" onClick={() => setPending({ kind: "overwrite" })}>
                    Overwrite with mine…
                  </Button>
                </div>
              )}
              {showBackups && (
                <div className="max-h-48 overflow-y-auto border-b border-line px-3 py-2" aria-label="Backups">
                  {!backups && <Skeleton className="h-10" />}
                  {backups?.length === 0 && <p className="text-xs text-muted">No backups yet. Studio makes one before every save.</p>}
                  <ul className="space-y-1">
                    {backups?.map((b) => (
                      <li key={b.id} className="flex items-center gap-2 text-xs">
                        <span className="tabular-nums">{absoluteTime(b.createdAt)}</span>
                        <span className="text-subtle">before {b.reason === "restore" ? "a restore" : "a save"}</span>
                        {b.size != null && <span className="text-subtle">{b.size} bytes</span>}
                        <Button size="sm" variant="ghost" className="ml-auto" icon={<RotateCcw size={12} />} onClick={() => setPending({ kind: "restore", backup: b })}>
                          Restore
                        </Button>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
              <div className="min-h-0 flex-1">
                <Suspense fallback={<Skeleton className="m-3 h-64" />}>
                  <CodeEditor key={file.relPath} value={text} language={file.language} label={`Editing ${file.relPath}`} onChange={setText} onSave={() => dirty && !conflict && save()} />
                </Suspense>
              </div>
            </>
          )}
        </section>
      </div>
      <ConfirmDialog
        open={pending != null}
        title={
          pending?.kind === "overwrite"
            ? "Overwrite the outside changes?"
            : pending?.kind === "restore"
              ? "Restore this backup?"
              : "Discard your unsaved changes?"
        }
        description={
          pending?.kind === "overwrite"
            ? "The version changed outside Studio is backed up first, then replaced by yours."
            : pending?.kind === "restore"
              ? "The current file is backed up first, then replaced by the backup."
              : "Your edits to this file are lost. The file on disk stays as it is."
        }
        confirmLabel={pending?.kind === "overwrite" ? "Overwrite" : pending?.kind === "restore" ? "Restore" : "Discard changes"}
        danger={pending?.kind !== "restore"}
        onConfirm={confirmPending}
        onCancel={() => setPending(null)}
      />
    </div>
  );
}
