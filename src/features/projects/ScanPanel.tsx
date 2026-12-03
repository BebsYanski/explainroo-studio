import { useCallback, useEffect, useState } from "react";
import { Download, FolderPlus, FolderSearch, Search, Trash2 } from "lucide-react";
import { Badge, Button, Card, CardBody, CardHeader, ConfirmDialog, EmptyState, IconButton, useToast } from "../../components/ui";
import {
  addScanRoot,
  errorMessage,
  importProjects,
  listScanRoots,
  removeScanRoot,
  scanRoots,
  type ScanResult,
  type ScanRoot,
} from "../../lib/api";

export default function ScanPanel({ onChanged }: { onChanged: () => void }) {
  const { push } = useToast();
  const [roots, setRoots] = useState<ScanRoot[]>([]);
  const [result, setResult] = useState<ScanResult | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [importing, setImporting] = useState(false);
  const [toRemove, setToRemove] = useState<ScanRoot | null>(null);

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

  const confirmRemove = () => {
    if (!toRemove) return;
    removeScanRoot(toRemove.id)
      .then(() => {
        push("info", "Scan folder removed. Registered projects were kept.");
        loadRoots();
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setToRemove(null));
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
    setImporting(true);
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
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setImporting(false));
  };

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader
          title="Scan folders"
          icon={<FolderSearch size={16} />}
          description="Studio looks for folders containing video.json. Scanning only reads: it never changes files and never follows symbolic links. Maximum depth 8."
          actions={
            <>
              <Button size="sm" icon={<FolderPlus size={14} />} onClick={addRoot}>
                Add scan folder…
              </Button>
              <Button size="sm" variant="primary" icon={<Search size={14} />} loading={busy} disabled={roots.length === 0} onClick={scan}>
                {busy ? "Scanning…" : "Scan"}
              </Button>
            </>
          }
        />
        {roots.length === 0 ? (
          <CardBody>
            <p className="text-sm text-muted">No scan folders yet.</p>
          </CardBody>
        ) : (
          <ul className="divide-y divide-line">
            {roots.map((r) => (
              <li key={r.id} className="flex items-center gap-2 px-4 py-2">
                <span className="flex-1 font-mono text-xs break-all">{r.path}</span>
                <IconButton
                  size="sm"
                  label={`Remove scan folder ${r.path}`}
                  icon={<Trash2 size={14} />}
                  onClick={() => setToRemove(r)}
                  className="hover:text-danger"
                />
              </li>
            ))}
          </ul>
        )}
      </Card>

      {result && (
        <Card>
          <CardHeader
            title="Scan candidates (not yet registered projects)"
            description={`${result.candidates.length} found · ${result.summary.dirsVisited} folders visited · ${result.summary.symlinksSkipped} symlinks skipped · ${result.summary.depthLimited} folders not entered (depth limit)`}
            actions={
              <>
                <Button size="sm" onClick={selectAll}>
                  Select all (excludes templates and registered)
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setSelected(new Set())}>
                  Clear
                </Button>
                <Button size="sm" variant="primary" icon={<Download size={14} />} loading={importing} disabled={selected.size === 0} onClick={doImport}>
                  Import selected ({selected.size})
                </Button>
              </>
            }
          />
          {result.summary.truncated && <p className="px-4 pt-3 text-xs text-danger">{result.summary.truncated}</p>}
          {result.summary.unreadable.length > 0 && (
            <details className="px-4 pt-3 text-xs text-warning">
              <summary className="cursor-pointer">{result.summary.unreadable.length} folders could not be read</summary>
              <ul className="mt-1 space-y-0.5">
                {result.summary.unreadable.map((u) => (
                  <li key={u.path} className="break-all">
                    {u.path}: {u.reason}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {result.candidates.length === 0 ? (
            <EmptyState title="No projects found" description="No folder with a video.json was found in the scan folders." />
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm">
                <thead className="text-xs text-muted">
                  <tr className="border-b border-line">
                    <th className="w-10 px-4 py-2"><span className="sr-only">Select</span></th>
                    <th className="py-2 pr-4 font-medium">Folder</th>
                    <th className="py-2 pr-4 font-medium">Title</th>
                    <th className="py-2 pr-4 font-medium">Depth</th>
                    <th className="py-2 pr-4 font-medium">Status</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-line">
                  {result.candidates.map((c) => (
                    <tr key={c.path} className="align-top hover:bg-hover/40">
                      <td className="px-4 py-2">
                        <input
                          type="checkbox"
                          className="accent-(--c-accent)"
                          checked={selected.has(c.path)}
                          disabled={c.registered}
                          onChange={() => toggle(c.path)}
                          aria-label={`Select ${c.relativePath || c.folderName}`}
                        />
                      </td>
                      <td className="py-2 pr-4">
                        <div className="font-medium">{c.folderName}</div>
                        <div className="font-mono text-[11px] break-all text-muted">{c.relativePath || "(scan folder itself)"}</div>
                      </td>
                      <td className="py-2 pr-4">
                        {c.title ?? <span className="text-subtle">(no title)</span>}
                        {c.error && <div className="text-xs text-danger">{c.error}</div>}
                      </td>
                      <td className="py-2 pr-4 tabular-nums">{c.depth}</td>
                      <td className="space-x-1 py-2 pr-4">
                        {c.registered && <Badge tone="success">Registered</Badge>}
                        {c.isTemplate && <Badge tone="warning">Template</Badge>}
                        {!c.registered && !c.isTemplate && <Badge>Candidate</Badge>}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </Card>
      )}

      <ConfirmDialog
        open={toRemove !== null}
        title="Remove scan folder?"
        description={
          <>
            Studio will stop scanning <span className="font-mono break-all">{toRemove?.path}</span>. Registered projects
            stay registered and nothing on disk changes.
          </>
        }
        confirmLabel="Remove scan folder"
        onConfirm={confirmRemove}
        onCancel={() => setToRemove(null)}
      />
    </div>
  );
}
