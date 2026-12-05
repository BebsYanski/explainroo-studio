import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { FilePlus2, FolderPlus, FolderSearch, LayoutGrid, List, PackageOpen, Search, SearchX } from "lucide-react";
import {
  Button,
  Card,
  EmptyState,
  ErrorState,
  Input,
  Kbd,
  LoadingRegion,
  PageHeader,
  Segmented,
  Skeleton,
  Tabs,
  modKey,
  useToast,
} from "../../components/ui";
import { FOCUS_SEARCH_EVENT } from "../../components/layout/AppShell";
import { addSingleProject, errorMessage, listProjects, type Project } from "../../lib/api";
import { useAsync } from "../../lib/hooks";
import { relativeTime } from "../../lib/format";
import { ProjectCard, ProjectRow } from "./ProjectCard";
import ScanPanel from "./ScanPanel";
import { NewProjectDialog } from "./NewProjectDialog";

type Tab = "registered" | "scan";
type Filter = "active" | "archived" | "all";
type View = "grid" | "list";

function matches(p: Project, q: string): boolean {
  if (!q) return true;
  const needle = q.toLowerCase();
  return [p.displayName, p.videoTitle ?? "", p.path].some((s) => s.toLowerCase().includes(needle));
}

export default function ProjectsPage() {
  const { push } = useToast();
  const [params, setParams] = useSearchParams();
  const tab: Tab = params.get("tab") === "scan" ? "scan" : "registered";
  const setTab = (t: Tab) => setParams(t === "scan" ? { tab: "scan" } : {}, { replace: true });

  const load = useCallback(() => listProjects(), []);
  const { data: projects, error, loading, reload } = useAsync(load);
  const [filter, setFilter] = useState<Filter>("active");
  const [view, setView] = useState<View>("grid");
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const [creating, setCreating] = useState(false);

  useEffect(() => {
    const focus = () => {
      setParams({}, { replace: true });
      window.setTimeout(() => searchRef.current?.focus(), 0);
    };
    window.addEventListener(FOCUS_SEARCH_EVENT, focus);
    return () => window.removeEventListener(FOCUS_SEARCH_EVENT, focus);
  }, [setParams]);

  const counts = useMemo(() => {
    const all = projects ?? [];
    return { active: all.filter((p) => !p.archived).length, archived: all.filter((p) => p.archived).length, all: all.length };
  }, [projects]);

  const visible = useMemo(
    () =>
      (projects ?? []).filter(
        (p) => (filter === "all" || (filter === "archived") === p.archived) && matches(p, query.trim()),
      ),
    [projects, filter, query],
  );

  const addOne = () => {
    addSingleProject()
      .then((o) => {
        if (!o) return;
        if (o.status === "rejected") push("error", o.message ?? "That folder is not an Explainroo project.");
        else if (o.status === "alreadyRegistered") push("info", "That project is already registered.");
        else push("success", "Project registered. Nothing in the folder was changed.");
        reload();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  return (
    <div>
      <PageHeader
        title="Projects"
        description="Explainroo projects registered in Studio. Folders stay where they are."
        actions={
          <>
            <Button icon={<FolderPlus size={15} />} onClick={addOne}>
              Add existing…
            </Button>
            <Button variant="primary" icon={<FilePlus2 size={15} />} onClick={() => setCreating(true)}>
              New project
            </Button>
          </>
        }
      />
      <Tabs
        idPrefix="projects"
        label="Project views"
        value={tab}
        onChange={setTab}
        items={[
          { id: "registered", label: `Registered${projects ? ` (${counts.all})` : ""}` },
          { id: "scan", label: "Scan folders" },
        ]}
      />

      <div role="tabpanel" id="projects-panel-registered" aria-labelledby="projects-tab-registered" hidden={tab !== "registered"} className="mt-4">
        {error && !projects && <ErrorState title="Could not load projects" message={error} onRetry={reload} />}
        {loading && !projects && !error && (
          <LoadingRegion label="Loading projects">
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
              {[0, 1, 2].map((i) => (
                <Skeleton key={i} className="h-40 rounded-(--radius-card)" />
              ))}
            </div>
          </LoadingRegion>
        )}
        {projects && projects.length === 0 && (
          <Card>
            <EmptyState
              icon={<PackageOpen size={20} />}
              title="No projects to show"
              description="Scan a folder to find Explainroo projects, or add one project folder directly. Nothing is copied or moved."
              actions={
                <>
                  <Button icon={<FolderSearch size={15} />} onClick={() => setTab("scan")}>
                    Scan folders
                  </Button>
                  <Button variant="primary" icon={<FolderPlus size={15} />} onClick={addOne}>
                    Add one project
                  </Button>
                </>
              }
            />
          </Card>
        )}
        {projects && projects.length > 0 && (
          <>
            <div className="mb-4 flex flex-wrap items-center gap-2">
              <Input
                ref={searchRef}
                type="search"
                aria-label="Search projects"
                placeholder="Search name, title or path"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                leading={<Search size={14} />}
                className="w-full sm:w-72"
              />
              <span className="hidden text-xs text-subtle md:inline">
                <Kbd>{modKey}+K</Kbd>
              </span>
              <div className="ml-auto flex items-center gap-2">
                <Segmented
                  label="Lifecycle filter"
                  value={filter}
                  onChange={setFilter}
                  options={[
                    { id: "active", label: `Active ${counts.active}` },
                    { id: "archived", label: `Archived ${counts.archived}` },
                    { id: "all", label: `All ${counts.all}` },
                  ]}
                />
                <Segmented
                  label="Layout"
                  value={view}
                  onChange={setView}
                  options={[
                    { id: "grid", label: <LayoutGrid size={13} aria-label="Grid" />, title: "Grid" },
                    { id: "list", label: <List size={13} aria-label="List" />, title: "List" },
                  ]}
                />
              </div>
            </div>
            {visible.length === 0 ? (
              <Card>
                <EmptyState
                  icon={<SearchX size={20} />}
                  title="No projects match"
                  description={
                    query ? `Nothing matches “${query}” in this view.` : `No ${filter === "archived" ? "archived" : "active"} projects.`
                  }
                  actions={
                    <Button
                      onClick={() => {
                        setQuery("");
                        setFilter("all");
                      }}
                    >
                      Show all projects
                    </Button>
                  }
                />
              </Card>
            ) : view === "grid" ? (
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
                {visible.map((p) => (
                  <ProjectCard key={p.id} project={p} />
                ))}
              </div>
            ) : (
              <Card className="divide-y divide-line overflow-hidden">
                {visible.map((p) => (
                  <ProjectRow key={p.id} project={p} meta={relativeTime(p.lastOpenedAt ?? p.addedAt)} />
                ))}
              </Card>
            )}
          </>
        )}
      </div>

      <NewProjectDialog open={creating} onClose={() => setCreating(false)} />

      <div role="tabpanel" id="projects-panel-scan" aria-labelledby="projects-tab-scan" hidden={tab !== "scan"} className="mt-4">
        <ScanPanel onChanged={reload} />
      </div>
    </div>
  );
}
