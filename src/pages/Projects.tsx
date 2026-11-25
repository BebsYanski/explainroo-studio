import { useEffect, useState } from "react";
import { FolderPlus } from "lucide-react";
import { addSingleProject, errorMessage, listProjects, type Project } from "../api";
import { useToast } from "../toast";
import ScanPanel, { Badge } from "./ScanPanel";

type Tab = "registered" | "scan";

export default function Projects() {
  const { push } = useToast();
  const [tab, setTab] = useState<Tab>("registered");
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    listProjects()
      .then(setProjects)
      .catch((e) => push("error", errorMessage(e)));
  }, [reloadKey, push]);

  const addOne = () => {
    addSingleProject()
      .then((o) => {
        if (!o) return;
        if (o.status === "rejected") push("error", o.message ?? "Folder rejected.");
        else if (o.status === "alreadyRegistered") push("info", "That project is already registered.");
        else push("success", "Project registered.");
        setReloadKey((k) => k + 1);
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const tabBtn = (t: Tab, label: string) => (
    <button
      onClick={() => setTab(t)}
      className={`border-b-2 px-3 py-1.5 text-sm ${
        tab === t ? "border-sky-500 font-medium" : "border-transparent text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100"
      }`}
    >
      {label}
    </button>
  );

  return (
    <div>
      <h1 className="text-xl font-semibold">Projects</h1>
      <div className="mt-4 flex gap-1 border-b border-zinc-200 dark:border-zinc-800">
        {tabBtn("registered", `Registered${projects ? ` (${projects.length})` : ""}`)}
        {tabBtn("scan", "Scan")}
      </div>

      <div className={tab === "registered" ? "mt-4" : "hidden"}>
        <button
          onClick={addOne}
          className="flex items-center gap-2 rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        >
          <FolderPlus size={16} /> Add one project…
        </button>
        {projects && projects.length === 0 && (
          <p className="mt-4 text-sm text-zinc-500">
            No registered projects yet. Use the Scan tab to find projects, or add one folder directly.
          </p>
        )}
        {projects && projects.length > 0 && (
          <table className="mt-4 w-full text-left text-sm">
            <thead className="text-xs text-zinc-500">
              <tr>
                <th className="py-1">Name</th>
                <th className="py-1">Video title</th>
                <th className="py-1">Flags</th>
              </tr>
            </thead>
            <tbody>
              {projects.map((p) => (
                <tr key={p.id} className="border-t border-zinc-200 align-top dark:border-zinc-800">
                  <td className="py-1.5">
                    <div className="font-medium">{p.displayName}</div>
                    <div className="break-all text-xs text-zinc-500">{p.path}</div>
                  </td>
                  <td className="py-1.5">{p.videoTitle ?? <span className="text-zinc-500">(no title)</span>}</td>
                  <td className="py-1.5 space-x-1">
                    {p.isTemplate && <Badge text="Template" tone="amber" />}
                    {p.archived && <Badge text="Archived" tone="zinc" />}
                    {p.missing && <Badge text="Missing" tone="red" />}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className={tab === "scan" ? "mt-4" : "hidden"}>
        <ScanPanel onChanged={() => setReloadKey((k) => k + 1)} />
      </div>
    </div>
  );
}
