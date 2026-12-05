import { useCallback, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import {
  Activity,
  AlertTriangle,
  Archive,
  CheckCircle2,
  CircleDot,
  FilePlus2,
  Clock,
  FolderKanban,
  FolderPlus,
  FolderSearch,
  PackageOpen,
  Settings as SettingsIcon,
  XCircle,
} from "lucide-react";
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  EmptyState,
  ErrorState,
  LoadingRegion,
  PageHeader,
  Skeleton,
  useToast,
} from "../../components/ui";
import {
  addSingleProject,
  errorMessage,
  getDashboard,
  type Dashboard,
  type DependencyBrief,
  type ExplainrooStatus,
  type ProductionStatus,
} from "../../lib/api";
import { useAsync } from "../../lib/hooks";
import { relativeTime } from "../../lib/format";
import { cn } from "../../lib/cn";
import { ProjectRow } from "../projects/ProjectCard";
import { NewProjectDialog } from "../projects/NewProjectDialog";
import { ProductionStatusDot } from "../projects/status";

export default function DashboardPage() {
  const load = useCallback(() => getDashboard(), []);
  const { data, error, loading, reload } = useAsync(load);
  const { push } = useToast();
  const navigate = useNavigate();
  const [creating, setCreating] = useState(false);

  const addProject = () => {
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

  const actions = (
    <>
      <Button icon={<FolderSearch size={15} />} onClick={() => navigate("/projects?tab=scan")}>
        Scan folders
      </Button>
      <Button icon={<FolderPlus size={15} />} onClick={addProject}>
        Add existing…
      </Button>
      <Button variant="primary" icon={<FilePlus2 size={15} />} onClick={() => setCreating(true)}>
        New project
      </Button>
    </>
  );

  return (
    <div>
      <PageHeader title="Dashboard" description="Your registered Explainroo projects at a glance." actions={actions} />
      {error && !data && <ErrorState title="Could not load the dashboard" message={error} onRetry={reload} />}
      {loading && !data && !error && <DashboardSkeleton />}
      <NewProjectDialog open={creating} onClose={() => setCreating(false)} />
      {data && <DashboardBody data={data} onAddProject={addProject} onScan={() => navigate("/projects?tab=scan")} />}
    </div>
  );
}

function DashboardSkeleton() {
  return (
    <LoadingRegion label="Loading dashboard">
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {[0, 1, 2, 3].map((i) => (
          <Skeleton key={i} className="h-[88px] rounded-(--radius-card)" />
        ))}
      </div>
      <div className="mt-4 grid gap-4 lg:grid-cols-3">
        <Skeleton className="h-64 rounded-(--radius-card) lg:col-span-2" />
        <Skeleton className="h-64 rounded-(--radius-card)" />
      </div>
    </LoadingRegion>
  );
}

function DashboardBody({
  data,
  onAddProject,
  onScan,
}: {
  data: Dashboard;
  onAddProject: () => void;
  onScan: () => void;
}) {
  const { counts } = data;
  if (counts.total === 0) {
    return (
      <div className="grid items-start gap-4 lg:grid-cols-3">
        <Card className="lg:col-span-2">
          <EmptyState
            icon={<PackageOpen size={20} />}
            title="No projects registered yet"
            description="Studio works with your existing Explainroo project folders where they are. Nothing is copied, moved or changed."
            actions={
              <>
                <Button icon={<FolderSearch size={15} />} onClick={onScan}>
                  Scan a folder for projects
                </Button>
                <Button variant="primary" icon={<FolderPlus size={15} />} onClick={onAddProject}>
                  Add one project
                </Button>
              </>
            }
          />
        </Card>
        <div className="space-y-4">
          <ExplainrooCard status={data.explainroo} dependencies={data.dependencies} />
          <ProductionCard production={data.production} />
        </div>
      </div>
    );
  }

  const recent = data.recentlyOpened.length > 0 ? data.recentlyOpened : data.recentlyAdded;
  const recentTitle = data.recentlyOpened.length > 0 ? "Recently opened" : "Recently added";

  return (
    <>
      <section aria-label="Project counts" className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat
          label="Registered projects"
          value={counts.total}
          icon={<FolderKanban size={16} />}
          hint={counts.templates > 0 ? `including ${counts.templates} template${counts.templates === 1 ? "" : "s"}` : "no templates"}
        />
        <Stat label="Active" value={counts.active} icon={<CircleDot size={16} />} hint="lifecycle" tone="success" />
        <Stat label="Archived" value={counts.archived} icon={<Archive size={16} />} hint="lifecycle, nothing deleted" />
        <Stat
          label="Need attention"
          value={counts.missing}
          icon={<AlertTriangle size={16} />}
          hint={counts.missing > 0 ? "folder or video.json missing" : "all folders found"}
          tone={counts.missing > 0 ? "danger" : undefined}
        />
      </section>

      <div className="mt-4 grid items-start gap-4 lg:grid-cols-3">
        <Card className="lg:col-span-2">
          <CardHeader
            title={recentTitle}
            icon={<Clock size={16} />}
            description={
              data.recentlyOpened.length > 0 ? "Projects you opened in Studio" : "Open a project to see it here"
            }
            actions={
              <Link to="/projects" className="text-xs text-muted hover:text-fg">
                View all
              </Link>
            }
          />
          {recent.length === 0 ? (
            <EmptyState
              title="All projects are archived"
              description="Restore a project from the Projects page to see it here."
            />
          ) : (
            <div className="divide-y divide-line">
              {recent.map((p) => (
                <ProjectRow
                  key={p.id}
                  project={p}
                  meta={
                    data.recentlyOpened.length > 0 ? relativeTime(p.lastOpenedAt) : relativeTime(p.addedAt)
                  }
                />
              ))}
            </div>
          )}
        </Card>
        <div className="space-y-4">
          <ProductionCard production={data.production} />
          <ExplainrooCard status={data.explainroo} dependencies={data.dependencies} />
          <Card>
            <CardBody className="flex items-center justify-between gap-3 py-3">
              <div>
                <div className="text-sm font-medium">Scan folders</div>
                <div className="text-xs text-muted">
                  {data.scanRootCount === 0
                    ? "None yet"
                    : `${data.scanRootCount} folder${data.scanRootCount === 1 ? "" : "s"} to search for projects`}
                </div>
              </div>
              <Button size="sm" onClick={onScan}>
                Manage
              </Button>
            </CardBody>
          </Card>
        </div>
      </div>
    </>
  );
}

function Stat({
  label,
  value,
  icon,
  hint,
  tone,
}: {
  label: string;
  value: number;
  icon: React.ReactNode;
  hint: string;
  tone?: "success" | "danger";
}) {
  return (
    <Card className="p-4">
      <div className="flex items-center justify-between text-muted">
        <span className="text-xs font-medium">{label}</span>
        <span className={cn(tone === "success" && "text-success", tone === "danger" && "text-danger")} aria-hidden>
          {icon}
        </span>
      </div>
      <div className={cn("mt-2 text-2xl font-semibold tabular-nums", tone === "danger" && "text-danger")}>{value}</div>
      <div className="mt-0.5 truncate text-[11px] text-subtle">{hint}</div>
    </Card>
  );
}

function ProductionCard({ production }: { production: Dashboard["production"] }) {
  const order: ProductionStatus[] = ["running", "reviewRequired", "failed", "cancelled", "inProgress", "completed", "notStarted"];
  const rows = order.filter((s) => (production.byStatus[s] ?? 0) > 0);
  return (
    <Card>
      <CardHeader title="Production" icon={<Activity size={16} />} description="Active projects by production status" />
      <CardBody className="text-sm">
        {!production.tracked ? (
          <>
            <p className="text-muted">Not tracked yet. Studio has recorded no production runs, so it shows no production statistics.</p>
            <p className="mt-2 text-xs text-subtle">
              Run a stage from a project page to start tracking. Renders you make in a terminal will be counted once Studio reads Explainroo's history.
            </p>
          </>
        ) : (
          <>
            <ul className="space-y-1.5" aria-label="Production statuses">
              {rows.map((s) => (
                <li key={s} className="flex items-center justify-between">
                  <ProductionStatusDot status={s} />
                  <span className="tabular-nums">{production.byStatus[s]}</span>
                </li>
              ))}
            </ul>
            <p className="mt-2 text-xs text-subtle">
              From {production.runsRecorded} stage run{production.runsRecorded === 1 ? "" : "s"} in Studio. Terminal runs are not counted yet.
            </p>
          </>
        )}
      </CardBody>
    </Card>
  );
}

const explainrooText: Record<ExplainrooStatus["state"], string> = {
  notConfigured: "Location not set",
  folderMissing: "Folder not found",
  notExplainroo: "Not an Explainroo folder",
  found: "Found",
};

function ExplainrooCard({ status, dependencies }: { status: ExplainrooStatus; dependencies: DependencyBrief[] }) {
  const ok = status.state === "found";
  return (
    <Card>
      <CardHeader
        title="Explainroo"
        icon={ok ? <CheckCircle2 size={16} className="text-success" /> : <XCircle size={16} className="text-warning" />}
        description="The production engine Studio works with"
        actions={
          <Link to="/diagnostics" aria-label="Diagnostics" className="text-muted hover:text-fg">
            <SettingsIcon size={15} />
          </Link>
        }
      />
      <CardBody className="space-y-1 text-sm">
        <div className={cn("font-medium", ok ? "text-success" : "text-warning")}>
          {explainrooText[status.state]}
          {ok && status.version && <span className="ml-1.5 font-normal text-muted">version {status.version}</span>}
        </div>
        {status.path && <div className="font-mono text-xs break-all text-muted">{status.path}</div>}
        {status.detail && <div className="text-xs text-subtle">{status.detail}</div>}
        {dependencies.length > 0 && (
          <ul className="flex flex-wrap gap-1.5 pt-2" aria-label="Dependencies">
            {dependencies.map((d) => (
              <li key={d.id}>
                <Badge
                  tone={d.state === "ready" ? "success" : d.required ? (d.state === "warning" ? "warning" : "danger") : "neutral"}
                  title={d.state === "ready" ? "Ready" : d.required ? "Needs attention" : "Optional, not found"}
                >
                  {d.label}
                </Badge>
              </li>
            ))}
          </ul>
        )}
        {(!ok || dependencies.some((d) => d.required && d.state !== "ready")) && (
          <Link to="/diagnostics" className="inline-block pt-1 text-xs text-accent hover:underline">
            Fix in Diagnostics
          </Link>
        )}
      </CardBody>
    </Card>
  );
}
