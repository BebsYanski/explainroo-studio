import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import { LifecycleBadge, ProductionStatusDot, ProjectFlags, productionLabel } from "./status";
import type { ProductionStatus } from "../../lib/api";

describe("status components", () => {
  it("labels every production status", () => {
    const all: ProductionStatus[] = ["notStarted", "inProgress", "running", "completed", "failed", "cancelled", "reviewRequired"];
    for (const s of all) {
      const { unmount } = render(<ProductionStatusDot status={s} withPrefix />);
      expect(screen.getByText(`Production: ${productionLabel[s]}`)).toBeInTheDocument();
      unmount();
    }
  });

  it("explains that Not started means no Studio runs", () => {
    render(<ProductionStatusDot status="notStarted" />);
    expect(screen.getByTitle(/No production runs recorded by Studio/)).toBeInTheDocument();
  });

  it("lifecycle and flags are badges, shown only when they apply", () => {
    render(
      <>
        <LifecycleBadge archived />
        <ProjectFlags project={{ missing: false, isTemplate: true }} />
      </>,
    );
    expect(screen.getByText("Archived")).toBeInTheDocument();
    expect(screen.getByText("Template")).toBeInTheDocument();
    expect(screen.queryByText("Missing")).not.toBeInTheDocument();
  });
});
