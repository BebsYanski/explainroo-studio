import { useCallback, useEffect, useState } from "react";
import { Download, FolderPlus, Search, Trash2 } from "lucide-react";
import {
  addScanRoot,
  errorMessage,
  importProjects,
  listScanRoots,
  removeScanRoot,
  scanRoots,
  type ScanResult,
  type ScanRoot,
} from "../api";
import { useToast } from "../toast";

const btn =
  "flex items-center gap-2 rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800";

export default function ScanPanel({ onChanged }: { onChanged: () => void }) {
  const { push } = useToast();
  const [roots, setRoots] = useState<ScanRoot[]>([]);
  const [result, setResult] = useState<ScanResult | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);

  const loadRoots = useCallback(() => {
    listScanRoots()
      .then(setRoots)
      .catch((e) => push("error", errorMessage(e)));
  }, [push]);

  useEffect(() => {
    loadRoots();
  }, [loadRoots]);

  const addRoot = () => {
    addScanRoot()
      .then((r) => {
        if (r) {
          push("success", "Scan folder added.");
          loadRoots();
        }
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const removeRoot = (id: number) => {
    removeScanRoot(id)
      .then(() => {
        push("info", "Scan folder removed. Registered projects were kept.");
        loadRoots();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const scan = () => {
    setBusy(true);
    scanRoots()
      .then((r) => {
        setResult(r);
        setSelected(new Set());
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setBusy(false));
  };

  const toggle = (path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  // Bulk selection excludes templates and already registered projects.
  const selectAll = () => {
    if (!result) return;
    setSelected(new Set(result.candidates.filter((c) => !c.registered && !c.isTemplate).map((c) => c.path)));
  };

  const doImport = () => {
    const paths = [...selected];
    if (paths.length === 0) return;
    importProjects(paths)
      .then((outcomes) => {
        const imported = outcomes.filter((o) => o.status === "imported").length;
        const already = outcomes.filter((o) => o.status === "alreadyRegistered").length;
        const rejected = outcomes.filter((o) => o.status === "rejected");
        push(
          rejected.length > 0 ? "error" : "success",
          `Imported ${imported}, already registered ${already}, rejected ${rejected.length}.` +
            (rejected[0]?.message ? ` ${rejected[0].message}` : ""),
        );
        const done = new Set(outcomes.filter((o) => o.status !== "rejected").map((o) => o.path));
        setResult((r) =>
          r ? { ...r, candidates: r.candidates.map((c) => (done.has(c.path) ? { ...c, registered: true } : c)) } : r,
        );
        setSelected(new Set());
        onChanged();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  return (
    <div>
      <h2 className="text-sm font-medium">Scan folders</h2>
      <p className="mt-1 text-xs text-zinc-500">
        Studio looks for folders containing video.json. Scanning only reads; it never changes your files and
        never follows symbolic links. Maximum depth is 8 (the scan folder itself is depth 0).
      </p>
      <ul className="mt-2 space-y-1">
        {roots.length === 0 && <li className="text-sm text-zinc-500">No scan folders yet.</li>}
        {roots.map((r) => (
          <li key={r.id} className="flex items-center gap-2 text-sm">
            <span className="break-all">{r.path}</span>
            <button
              onClick={() => removeRoot(r.id)}
              aria-label={`Remove scan folder ${r.path}`}
              title="Remove scan folder (registered projects are kept)"
              className="text-zinc-500 hover:text-red-600"
            >
              <Trash2 size={14} />
            </button>
          </li>
        ))}
      </ul>
      <div className="mt-3 flex gap-2">
        <button onClick={addRoot} className={btn}>
          <FolderPlus size={16} /> Add scan folder…
        </button>
        <button onClick={scan} disabled={busy || roots.length === 0} className={btn}>
          <Search size={16} /> {busy ? "Scanning…" : "Scan"}
        </button>
      </div>

      {result && (
        <div className="mt-6">
          <h2 className="text-sm font-medium">Scan candidates (not yet registered projects)</h2>
          <p className="mt-1 text-xs text-zinc-500">
            {result.candidates.length} found · {result.summary.dirsVisited} folders visited ·{" "}
            {result.summary.symlinksSkipped} symlinks skipped · {result.summary.depthLimited} folders not entered
            (depth limit)
          </p>
          {result.summary.truncated && (
            <p className="mt-1 text-xs text-red-600 dark:text-red-400">{result.summary.truncated}</p>
          )}
          {result.summary.unreadable.length > 0 && (
            <details className="mt-1 text-xs text-amber-700 dark:text-amber-400">
              <summary>{result.summary.unreadable.length} folders could not be read</summary>
              <ul className="mt-1 space-y-0.5">
                {result.summary.unreadable.map((u) => (
                  <li key={u.path} className="break-all">
                    {u.path}: {u.reason}
                  </li>
                ))}
              </ul>
            </details>
          )}

          <div className="mt-3 flex gap-2">
            <button onClick={selectAll} className={btn}>
              Select all (excludes templates and registered)
            </button>
            <button onClick={() => setSelected(new Set())} className={btn}>
              Clear
            </button>
            <button onClick={doImport} disabled={selected.size === 0} className={btn}>
              <Download size={16} /> Import selected ({selected.size})
            </button>
          </div>

          <table className="mt-3 w-full text-left text-sm">
            <thead className="text-xs text-zinc-500">
              <tr>
                <th className="w-8 py-1"></th>
                <th className="py-1">Folder</th>
                <th className="py-1">Title</th>
                <th className="py-1 pr-6">Depth</th>
                <th className="py-1">Status</th>
              </tr>
            </thead>
            <tbody>
              {result.candidates.map((c) => (
                <tr key={c.path} className="border-t border-zinc-200 align-top dark:border-zinc-800">
                  <td className="py-1.5">
                    <input
                      type="checkbox"
                      checked={selected.has(c.path)}
                      disabled={c.registered}
                      onChange={() => toggle(c.path)}
                      aria-label={`Select ${c.relativePath || c.folderName}`}
                    />
                  </td>
                  <td className="py-1.5">
                    <div className="font-medium">{c.folderName}</div>
                    <div className="break-all text-xs text-zinc-500">{c.relativePath || "(scan folder itself)"}</div>
                  </td>
                  <td className="py-1.5">
                    {c.title ?? <span className="text-zinc-500">(no title)</span>}
                    {c.error && <div className="text-xs text-red-600 dark:text-red-400">{c.error}</div>}
                  </td>
                  <td className="py-1.5 pr-6">{c.depth}</td>
                  <td className="py-1.5 space-x-1">
                    {c.registered && <Badge text="Registered" tone="green" />}
                    {c.isTemplate && <Badge text="Template" tone="amber" />}
                    {!c.registered && !c.isTemplate && <Badge text="Candidate" tone="zinc" />}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

export function Badge({ text, tone }: { text: string; tone: "green" | "amber" | "zinc" | "red" }) {
  const tones = {
    green: "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300",
    amber: "bg-amber-100 text-amber-800 dark:bg-amber-950 dark:text-amber-300",
    zinc: "bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300",
    red: "bg-red-100 text-red-800 dark:bg-red-950 dark:text-red-300",
  };
  return <span className={`rounded px-1.5 py-0.5 text-xs ${tones[tone]}`}>{text}</span>;
}
