import { Link } from "react-router-dom";
import { Folder } from "lucide-react";
import type { Project } from "../../lib/api";
import { relativeTime } from "../../lib/format";
import { cn } from "../../lib/cn";
import { LifecycleBadge, ProductionStatusDot, ProjectFlags } from "./status";

/** Grid card. Lifecycle (badge) and production (dot) sit on separate, labelled lines. */
export function ProjectCard({ project }: { project: Project }) {
  return (
    <Link
      to={`/projects/${project.id}`}
      aria-label={project.displayName}
      className={cn(
        "group flex flex-col rounded-(--radius-card) border border-line bg-surface p-4 transition-colors hover:border-line-strong hover:bg-raised",
        project.archived && "opacity-75",
      )}
    >
      <div className="flex items-start gap-3">
        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent">
          <Folder size={17} aria-hidden />
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate font-medium group-hover:text-accent">{project.displayName}</div>
          <div className="truncate text-xs text-muted">{project.videoTitle ?? "No title in video.json"}</div>
        </div>
      </div>
      <div className="mt-4 flex flex-wrap items-center gap-1.5">
        <LifecycleBadge archived={project.archived} />
        <ProjectFlags project={project} />
      </div>
      <div className="mt-3 flex items-center justify-between gap-2 border-t border-line pt-3">
        <ProductionStatusDot status={project.production} withPrefix />
        <span className="text-[11px] text-subtle" title={project.lastOpenedAt ? "Last opened in Studio" : "Registered"}>
          {project.lastOpenedAt ? `Opened ${relativeTime(project.lastOpenedAt)}` : `Added ${relativeTime(project.addedAt)}`}
        </span>
      </div>
    </Link>
  );
}

/** Compact list row, used on the dashboard and in list view. */
export function ProjectRow({ project, meta }: { project: Project; meta?: string }) {
  return (
    <Link
      to={`/projects/${project.id}`}
      className="flex items-center gap-3 px-4 py-2.5 transition-colors hover:bg-hover/60"
    >
      <Folder size={16} className="shrink-0 text-subtle" aria-hidden />
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-medium">{project.displayName}</div>
        <div className="truncate text-xs text-muted">{project.videoTitle ?? "No title in video.json"}</div>
      </div>
      <div className="hidden shrink-0 items-center gap-1.5 sm:flex">
        <ProjectFlags project={project} />
        {project.archived && <LifecycleBadge archived />}
      </div>
      <div className="hidden w-32 shrink-0 md:block">
        <ProductionStatusDot status={project.production} />
      </div>
      {meta && <span className="w-24 shrink-0 text-right text-xs text-subtle">{meta}</span>}
    </Link>
  );
}
