import { describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ProjectsPage from "./ProjectsPage";
import { makeProject as project, mockInvoke, renderWithApp } from "../../test/utils";

const route = { route: "/projects", path: "/projects" };

describe("Projects page", () => {
  it("shows a helpful empty state when nothing is registered", async () => {
    mockInvoke({ list_projects: () => [], list_scan_roots: () => [] });
    renderWithApp(<ProjectsPage />, route);
    expect(await screen.findByText("No projects to show")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /Add one project/ }).length).toBeGreaterThan(0);
  });

  it("shows loading skeletons before data arrives", async () => {
    mockInvoke({ list_projects: () => new Promise(() => {}), list_scan_roots: () => [] });
    renderWithApp(<ProjectsPage />, route);
    expect(screen.getByText("Loading projects").closest('[role="status"]')).toHaveAttribute("aria-busy", "true");
  });

  it("lists active projects, separates lifecycle from production, and filters archived", async () => {
    mockInvoke({
      list_projects: () => [
        project({ id: 1, displayName: "alpha" }),
        project({ id: 2, displayName: "beta", archived: true }),
        project({ id: 3, displayName: "gamma", missing: true, videoTitle: null }),
      ],
      list_scan_roots: () => [],
    });
    renderWithApp(<ProjectsPage />, route);
    const alpha = await screen.findByRole("link", { name: "alpha" });
    expect(within(alpha).getByText("Active")).toBeInTheDocument();
    expect(within(alpha).getByText("Production: Not started")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "beta" })).not.toBeInTheDocument();
    const gamma = screen.getByRole("link", { name: "gamma" });
    expect(within(gamma).getByText("Missing")).toBeInTheDocument();
    expect(within(gamma).getByText("No title in video.json")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "Archived 1" }));
    expect(screen.getByRole("link", { name: "beta" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "alpha" })).not.toBeInTheDocument();
  });

  it("searches by name, title and path and offers a way back", async () => {
    mockInvoke({
      list_projects: () => [
        project({ id: 1, displayName: "rust-chapter-3", videoTitle: "Ownership" }),
        project({ id: 2, displayName: "ocpp", path: "/videos/energy/ocpp" }),
      ],
      list_scan_roots: () => [],
    });
    renderWithApp(<ProjectsPage />, route);
    const search = await screen.findByRole("searchbox", { name: "Search projects" });
    await userEvent.type(search, "energy");
    expect(screen.getByRole("link", { name: "ocpp" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "rust-chapter-3" })).not.toBeInTheDocument();
    await userEvent.clear(search);
    await userEvent.type(search, "nothing-like-this");
    expect(screen.getByText("No projects match")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show all projects" }));
    expect(screen.getAllByRole("link")).toHaveLength(2);
  });

  it("reports a backend error with a retry that recovers", async () => {
    let fail = true;
    mockInvoke({
      list_projects: () => {
        if (fail) throw "database error: disk I/O error";
        return [project({ displayName: "back" })];
      },
      list_scan_roots: () => [],
    });
    renderWithApp(<ProjectsPage />, route);
    expect(await screen.findByText("database error: disk I/O error")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("link", { name: "back" })).toBeInTheDocument();
  });

  it("tells the user when a picked folder is not a project", async () => {
    mockInvoke({
      list_projects: () => [],
      list_scan_roots: () => [],
      add_single_project: () => ({ path: "/tmp/x", status: "rejected", message: "no video.json in this folder" }),
    });
    renderWithApp(<ProjectsPage />, route);
    await screen.findByText("No projects to show");
    await userEvent.click(screen.getByRole("button", { name: "Add existing…" }));
    expect(await screen.findByText("no video.json in this folder")).toBeInTheDocument();
  });

  it("opens the scan tab from the URL", async () => {
    mockInvoke({ list_projects: () => [], list_scan_roots: () => [] });
    renderWithApp(<ProjectsPage />, { route: "/projects?tab=scan", path: "/projects" });
    expect(await screen.findByRole("tab", { name: "Scan folders" })).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByText("No scan folders yet.")).toBeInTheDocument();
  });
});
