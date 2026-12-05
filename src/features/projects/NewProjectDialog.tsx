import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { FolderOpen, FolderPlus } from "lucide-react";
import { Button, Dialog, ErrorState, Field, Input, Select, Skeleton, useToast } from "../../components/ui";
import {
  createProject,
  errorMessage,
  getCreateCatalog,
  getSettings,
  listScanRoots,
  pickLocation,
  type CreateCatalog,
} from "../../lib/api";

/** Folder name suggested from the title: lowercase words joined by dashes, safe characters only. */
export function suggestFolder(title: string): string {
  return title
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 80);
}

function joinPath(parent: string, folder: string): string {
  if (!parent) return folder;
  const sep = parent.includes("\\") && !parent.includes("/") ? "\\" : "/";
  return parent.replace(/[\\/]+$/, "") + sep + folder;
}

/**
 * Creates a project with `explainroo init` in a new folder and registers it. The choices come
 * from the installed Explainroo; Studio refuses existing folders, so nothing is overwritten.
 */
export function NewProjectDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { push } = useToast();
  const navigate = useNavigate();
  const [catalog, setCatalog] = useState<CreateCatalog | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [locations, setLocations] = useState<string[]>([]);
  const [parent, setParent] = useState("");
  const [title, setTitle] = useState("");
  const [folder, setFolder] = useState("");
  const [folderEdited, setFolderEdited] = useState(false);
  const [language, setLanguage] = useState("en");
  const [voice, setVoice] = useState("");
  const [theme, setTheme] = useState("paper");
  const [size, setSize] = useState("16:9");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    getCreateCatalog()
      .then((c) => {
        if (!alive) return;
        setCatalog(c);
        setLoadError(null);
        if (!c.themes.some((t) => t.id === "paper") && c.themes[0]) setTheme(c.themes[0].id);
      })
      .catch((e) => alive && setLoadError(errorMessage(e)));
    Promise.all([getSettings().catch(() => ({}) as Record<string, string>), listScanRoots().catch(() => [])]).then(([s, roots]) => {
      if (!alive) return;
      const list = [s["default_project_dir"], ...roots.map((r) => r.path)].filter((x): x is string => !!x);
      const unique = [...new Set(list)];
      setLocations(unique);
      setParent((p) => p || unique[0] || "");
    });
    return () => {
      alive = false;
    };
  }, [open]);

  const voices = useMemo(() => catalog?.voices.filter((v) => v.language === language) ?? [], [catalog, language]);
  // Keep the voice valid for the language: the language's default unless the user picked one of its voices.
  const chosenVoice = voices.some((v) => v.id === voice) ? voice : (voices.find((v) => v.isDefault) ?? voices[0])?.id ?? "";
  const folderName = folderEdited ? folder : suggestFolder(title);

  const choose = () => {
    pickLocation()
      .then((p) => {
        if (!p) return;
        setLocations((l) => (l.includes(p) ? l : [p, ...l]));
        setParent(p);
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const submit = () => {
    setBusy(true);
    setError(null);
    createProject({ parent, folder: folderName, title, theme, size, language, voice: chosenVoice })
      .then((p) => {
        push("success", `Created ${p.displayName}. Write the narration in script.md next.`);
        onClose();
        navigate(`/projects/${p.id}`);
      })
      .catch((e) => setError(errorMessage(e)))
      .finally(() => setBusy(false));
  };

  const ready = !!catalog && !!parent && !!folderName && title.trim().length > 0 && !!chosenVoice;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      wide
      title="New project"
      description="Explainroo creates the project files in a new folder. Studio never uses an existing folder, so nothing is overwritten."
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" icon={<FolderPlus size={15} />} loading={busy} disabled={!ready} onClick={submit}>
            Create project
          </Button>
        </>
      }
    >
      {loadError && <ErrorState title="Explainroo is not ready" message={loadError} />}
      {!catalog && !loadError && <Skeleton className="h-64" />}
      {catalog && (
        <form
          className="space-y-3"
          onSubmit={(e) => {
            e.preventDefault();
            if (ready && !busy) submit();
          }}
        >
          <Field label="Title" htmlFor="np-title">
            {/* The form appears after the catalog loads, so the dialog's initial focus misses it. */}
            <Input id="np-title" autoFocus value={title} onChange={(e) => setTitle(e.target.value)} placeholder="How DNS works" maxLength={200} />
          </Field>
          <Field label="Location" htmlFor="np-parent" hint={locations.length === 0 ? "Choose where the new folder goes." : undefined}>
            <div className="flex gap-2">
              <Select id="np-parent" value={parent} onChange={(e) => setParent(e.target.value)} className="min-w-0 flex-1 font-mono text-xs">
                {locations.length === 0 && <option value="">No folder chosen</option>}
                {locations.map((l) => (
                  <option key={l} value={l}>
                    {l}
                  </option>
                ))}
              </Select>
              <Button icon={<FolderOpen size={14} />} onClick={choose}>
                Choose…
              </Button>
            </div>
          </Field>
          <Field
            label="Folder name"
            htmlFor="np-folder"
            hint={parent && folderName ? <span className="font-mono break-all">Will create {joinPath(parent, folderName)}</span> : "Suggested from the title."}
          >
            <Input
              id="np-folder"
              value={folderName}
              onChange={(e) => {
                setFolderEdited(true);
                setFolder(e.target.value);
              }}
              className="font-mono text-xs"
              spellCheck={false}
            />
          </Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Language" htmlFor="np-language">
              <Select id="np-language" value={language} onChange={(e) => setLanguage(e.target.value)}>
                {catalog.languages.map((l) => (
                  <option key={l.id} value={l.id}>
                    {l.label}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="Voice (free, Kokoro)" htmlFor="np-voice">
              <Select id="np-voice" value={chosenVoice} onChange={(e) => setVoice(e.target.value)}>
                {voices.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.id} · {v.description}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="Theme" htmlFor="np-theme" hint={catalog.themes.find((t) => t.id === theme)?.description}>
              <Select id="np-theme" value={theme} onChange={(e) => setTheme(e.target.value)}>
                {catalog.themes.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.label}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="Size" htmlFor="np-size" hint={catalog.sizes.find((s) => s.id === size)?.description}>
              <Select id="np-size" value={size} onChange={(e) => setSize(e.target.value)}>
                {catalog.sizes.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.label}
                  </option>
                ))}
              </Select>
            </Field>
          </div>
          {error && <ErrorState title="The project was not created" message={error} />}
          <button type="submit" hidden aria-hidden tabIndex={-1} />
        </form>
      )}
    </Dialog>
  );
}
