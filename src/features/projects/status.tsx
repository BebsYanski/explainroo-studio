import { Archive, CircleDot, FileQuestion, LayoutTemplate } from "lucide-react";
import { Badge, StatusDot, type Tone } from "../../components/ui";
import type { ProductionStatus, Project } from "../../lib/api";

/*
 * Two separate dimensions (ARCHITECTURE section 5, owner decision Q1):
 *  - Lifecycle (active / archived): a pill badge with an icon.
 *  - Production (not started ... completed): a coloured dot with a label.
 * They never share a visual style, so one is never read as the other.
 */

export function LifecycleBadge({ archived }: { archived: boolean }) {
  return archived ? (
    <Badge tone="neutral" icon={<Archive size={11} aria-hidden />} title="Lifecycle: archived (hidden from active lists; nothing deleted)">
      Archived
    </Badge>
  ) : (
    <Badge tone="success" icon={<CircleDot size={11} aria-hidden />} title="Lifecycle: active">
      Active
    </Badge>
  );
}

export const productionLabel: Record<ProductionStatus, string> = {
  notStarted: "Not started",
  inProgress: "In progress",
  running: "Running",
  completed: "Completed",
  failed: "Failed",
  cancelled: "Cancelled",
  reviewRequired: "Review required",
};

const productionTone: Record<ProductionStatus, Tone> = {
  notStarted: "neutral",
  inProgress: "info",
  running: "accent",
  completed: "success",
  failed: "danger",
  cancelled: "warning",
  reviewRequired: "warning",
};

export const NOT_STARTED_HINT =
  "No production runs recorded by Studio. Explainroo commands run from a terminal are not tracked yet.";

export function ProductionStatusDot({ status, withPrefix = false }: { status: ProductionStatus; withPrefix?: boolean }) {
  const label = productionLabel[status];
  return (
    <StatusDot
      tone={productionTone[status]}
      pulse={status === "running"}
      label={withPrefix ? `Production: ${label}` : label}
      title={status === "notStarted" ? NOT_STARTED_HINT : `Production: ${label}`}
    />
  );
}

/** File-system and kind flags: not statuses, shown only when they apply. */
export function ProjectFlags({ project }: { project: Pick<Project, "missing" | "isTemplate"> }) {
  return (
    <>
      {project.missing && (
        <Badge tone="danger" icon={<FileQuestion size={11} aria-hidden />} title="The folder or its video.json cannot be found">
          Missing
        </Badge>
      )}
      {project.isTemplate && (
        <Badge tone="warning" icon={<LayoutTemplate size={11} aria-hidden />} title="A folder named _template is in its path">
          Template
        </Badge>
      )}
    </>
  );
}
