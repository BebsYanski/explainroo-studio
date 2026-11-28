import { useCallback, useEffect, useState } from "react";
import { Link, useParams } from "react-router-dom";
import { Archive, ArchiveRestore, ArrowLeft, FolderOpen, Pencil } from "lucide-react";
import {
  errorMessage,
  getProjectDetail,
  openProjectFolder,
  renameProject,
  setProjectArchived,
  setProjectDescription,
  type PaidVoice,
  type ProjectDetail,
} from "../api";
import { useToast } from "../toast";
import { Badge } from "./ScanPanel";

const btn =
  "flex items-center gap-2 rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800";

const paidText: Record<PaidVoice, string> = {
  no: "No paid voice found in video.json",
  yes: "Paid voice provider configured",
  unknown: "Could not tell (unrecognised voice settings)",
};

export default function ProjectDetailPage() {
  const { id: idParam } = useParams();
  const id = Number(idParam);
  const { push } = useToast();
  const [data, setData] = useState<ProjectDetail | null>(null);
  const [editing, setEditing] = useState(false);
  const [nameDraft, setNameDraft] = useState("");
  const [descDraft, setDescDraft] = useState("");

  const load = useCallback(() => {
    getProjectDetail(id)
      .then((d) => {
        setData(d);
        setDescDraft(d.project.description ?? "");
      })
      .catch((e) => push("error", errorMessage(e)));
  }, [id, push]);

  useEffect(() => {
    load();
  }, [load]);

  if (!data) {
    return (
      <div>
        <Link to="/" className="flex items-center gap-1 text-sm text-zinc-500 hover:underline">
          <ArrowLeft size={14} /> Projects
        </Link>
        <p className="mt-4 text-sm text-zinc-500">Loading…</p>
      </div>
    );
  }

  const { project, detail } = data;

  const saveName = () => {
    renameProject(id, nameDraft)
      .then(() => {
        setEditing(false);
        push("success", "Display name updated. The folder on disk was not renamed.");
        load();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const toggleArchive = () => {
    setProjectArchived(id, !project.archived)
      .then(() => {
        push("success", project.archived ? "Project restored." : "Project archived. Nothing was deleted.");
        load();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const saveNote = () => {
    setProjectDescription(id, descDraft)
      .then(() => {
        push("success", "Note saved.");
        load();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const openFolder = () => {
    openProjectFolder(id).catch((e) => push("error", errorMessage(e)));
  };

  return (
    <div className="max-w-3xl">
      <Link to="/" className="flex items-center gap-1 text-sm text-zinc-500 hover:underline">
        <ArrowLeft size={14} /> Projects
      </Link>

      <div className="mt-3 flex items-center gap-3">
        {editing ? (
          <>
            <input
              value={nameDraft}
              onChange={(e) => setNameDraft(e.target.value)}
              className="flex-1 rounded-md border border-zinc-300 bg-transparent px-3 py-1.5 text-lg dark:border-zinc-700"
              aria-label="Display name"
            />
            <button onClick={saveName} className={btn}>
              Save
            </button>
            <button onClick={() => setEditing(false)} className={btn}>
              Cancel
            </button>
          </>
        ) : (
          <>
            <h1 className="text-xl font-semibold">{project.displayName}</h1>
            <button
              onClick={() => {
                setNameDraft(project.displayName);
                setEditing(true);
              }}
              aria-label="Rename display name"
              title="Rename (display name only)"
              className="text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100"
            >
              <Pencil size={16} />
            </button>
          </>
        )}
      </div>
      <div className="mt-1 break-all text-xs text-zinc-500">{project.path}</div>

      <div className="mt-3 space-x-1">
        <Badge text={project.archived ? "Archived" : "Active"} tone={project.archived ? "zinc" : "green"} />
        {project.isTemplate && <Badge text="Template" tone="amber" />}
        {(project.missing || !detail.available) && <Badge text="Missing" tone="red" />}
      </div>

      <div className="mt-4 flex gap-2">
        <button onClick={openFolder} disabled={!detail.available} className={btn}>
          <FolderOpen size={16} /> Open folder
        </button>
        <button onClick={toggleArchive} className={btn}>
          {project.archived ? <ArchiveRestore size={16} /> : <Archive size={16} />}
          {project.archived ? "Restore" : "Archive"}
        </button>
      </div>

      <h2 className="mt-6 text-sm font-medium">Production status</h2>
      <p className="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
        Not started. Studio has not recorded any runs for this project yet.
      </p>

      <h2 className="mt-6 text-sm font-medium">video.json (read-only summary)</h2>
      {detail.videoError && <p className="mt-1 text-sm text-red-600 dark:text-red-400">{detail.videoError}</p>}
      {!detail.available && (
        <p className="mt-1 text-sm text-red-600 dark:text-red-400">
          The project folder or its video.json cannot be found.
        </p>
      )}
      {detail.video && (
        <dl className="mt-1 grid grid-cols-[8rem_1fr] gap-y-1 text-sm">
          <dt className="text-zinc-500">Title</dt>
          <dd>{detail.video.title ?? "(none)"}</dd>
          <dt className="text-zinc-500">Size</dt>
          <dd>{detail.video.size ?? "(not set)"}</dd>
          <dt className="text-zinc-500">Language</dt>
          <dd>{detail.video.language ?? "(not set)"}</dd>
          <dt className="text-zinc-500">Voice</dt>
          <dd>{detail.video.voice ?? "(not set)"}</dd>
          <dt className="text-zinc-500">Theme</dt>
          <dd className="break-all">{detail.video.theme ?? "(not set)"}</dd>
          <dt className="text-zinc-500">Paid voice</dt>
          <dd>
            {paidText[detail.video.paidVoice]}
            <div className="text-xs text-zinc-500">
              A hint only, read from video.json. Studio will confirm cost with a voice estimate before any run.
            </div>
          </dd>
        </dl>
      )}

      <h2 className="mt-6 text-sm font-medium">On disk (existence only)</h2>
      <ul className="mt-1 grid grid-cols-2 gap-x-6 text-sm">
        {detail.files.map((f) => (
          <li key={f.name} className="flex justify-between border-b border-zinc-200 py-1 dark:border-zinc-800">
            <span>
              {f.name}
              {f.expected === "folder" ? "/" : ""}
            </span>
            <span className={f.present ? "text-emerald-600 dark:text-emerald-400" : "text-zinc-500"}>
              {f.present ? "present" : "absent"}
            </span>
          </li>
        ))}
      </ul>

      <h2 className="mt-6 text-sm font-medium">Studio note</h2>
      <p className="mt-1 text-xs text-zinc-500">Stored in Studio's database only. Never written to the project.</p>
      <textarea
        value={descDraft}
        onChange={(e) => setDescDraft(e.target.value)}
        rows={4}
        className="mt-2 w-full rounded-md border border-zinc-300 bg-transparent px-3 py-2 text-sm dark:border-zinc-700"
      />
      <div className="mt-2">
        <button onClick={saveNote} className={btn}>
          Save note
        </button>
      </div>
    </div>
  );
}
