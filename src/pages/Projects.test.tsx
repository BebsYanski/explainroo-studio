import { describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import Projects from "./Projects";
import { mockInvoke, renderWithApp } from "../test/utils";
import type { Project } from "../api";

const project = (over: Partial<Project>): Project => ({
  id: 1,
  path: "/videos/demo",
  displayName: "demo",
  videoTitle: "Demo video",
  description: null,
  archived: false,
  missing: false,
  isTemplate: false,
  addedAt: "2026-11-25 10:00:00",
  ...over,
});

describe("Projects page", () => {
  it("shows a helpful empty state when nothing is registered", async () => {
    mockInvoke({ list_projects: () => [], list_scan_roots: () => [] });
    renderWithApp(<Projects />);
    expect(await screen.findByText(/No projects to show/)).toBeInTheDocument();
  });

  it("lists active projects and hides archived ones until asked", async () => {
    mockInvoke({
      list_projects: () => [
        project({ id: 1, displayName: "alpha" }),
        project({ id: 2, displayName: "beta", archived: true }),
        project({ id: 3, displayName: "gamma", missing: true, videoTitle: null }),
      ],
      list_scan_roots: () => [],
    });
    renderWithApp(<Projects />);
    expect(await screen.findByRole("link", { name: "alpha" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "beta" })).not.toBeInTheDocument();
    const gammaRow = screen.getByRole("link", { name: "gamma" }).closest("tr")!;
    expect(within(gammaRow).getByText("Missing")).toBeInTheDocument();
    expect(within(gammaRow).getByText("(no title)")).toBeInTheDocument();

    await userEvent.click(screen.getByLabelText(/Show archived \(1\)/));
    expect(screen.getByRole("link", { name: "beta" })).toBeInTheDocument();
  });

  it("reports a backend error as a toast instead of failing silently", async () => {
    mockInvoke({
      list_projects: () => {
        throw "database error: disk I/O error";
      },
      list_scan_roots: () => [],
    });
    renderWithApp(<Projects />);
    expect(await screen.findByText("database error: disk I/O error")).toBeInTheDocument();
  });

  it("tells the user when a picked folder is not a project", async () => {
    mockInvoke({
      list_projects: () => [],
      list_scan_roots: () => [],
      add_single_project: () => ({ path: "/tmp/x", status: "rejected", message: "no video.json in this folder" }),
    });
    renderWithApp(<Projects />);
    await userEvent.click(await screen.findByRole("button", { name: /Add one project/ }));
    expect(await screen.findByText("no video.json in this folder")).toBeInTheDocument();
  });
});
