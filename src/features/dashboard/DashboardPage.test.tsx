import { describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import DashboardPage from "./DashboardPage";
import { makeProject, mockInvoke, renderWithApp } from "../../test/utils";
import type { Dashboard } from "../../lib/api";

const base = (over: Partial<Dashboard> = {}): Dashboard => ({
  counts: { total: 0, active: 0, archived: 0, missing: 0, templates: 0 },
  recentlyOpened: [],
  recentlyAdded: [],
  scanRootCount: 0,
  explainroo: { path: null, state: "notConfigured", version: null, detail: null, nodeRequirement: null },
  dependencies: [],
  production: { tracked: false, runsRecorded: 0, byStatus: {} },
  ...over,
});

describe("Dashboard", () => {
  it("guides a new user when nothing is registered", async () => {
    mockInvoke({ get_dashboard: () => base() });
    renderWithApp(<DashboardPage />);
    expect(await screen.findByText("No projects registered yet")).toBeInTheDocument();
    expect(screen.getByText("Location not set")).toBeInTheDocument();
    expect(screen.queryByLabelText("Project counts")).not.toBeInTheDocument();
  });

  it("shows exactly the counts the backend reports", async () => {
    mockInvoke({
      get_dashboard: () =>
        base({
          counts: { total: 5, active: 4, archived: 1, missing: 2, templates: 1 },
          recentlyAdded: [makeProject({ id: 1, displayName: "rust-chapter-3" })],
          scanRootCount: 1,
          explainroo: { path: "/x/explainroo", state: "found", version: "0.5.0", detail: null, nodeRequirement: ">=20.11" },
          dependencies: [
            { id: "node", label: "Node.js", state: "ready", required: true },
            { id: "chrome", label: "Chrome / Chromium", state: "missing", required: true },
          ],
        }),
    });
    renderWithApp(<DashboardPage />);
    const counts = await screen.findByLabelText("Project counts");
    const stat = (label: string) => within(counts).getByText(label).closest("div")!.parentElement!;
    expect(stat("Registered projects")).toHaveTextContent("5");
    expect(stat("Registered projects")).toHaveTextContent("including 1 template");
    expect(stat("Active")).toHaveTextContent("4");
    expect(stat("Archived")).toHaveTextContent("1");
    expect(stat("Need attention")).toHaveTextContent("2");
    expect(screen.getByText("Recently added")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /rust-chapter-3/ })).toBeInTheDocument();
    expect(screen.getByText(/version 0.5.0/)).toBeInTheDocument();
    expect(screen.getByText(/1 folder to search/)).toBeInTheDocument();
    const deps = screen.getByRole("list", { name: "Dependencies" });
    expect(deps).toHaveTextContent("Node.js");
    expect(deps).toHaveTextContent("Chrome / Chromium");
    expect(screen.getByRole("link", { name: "Fix in Diagnostics" })).toHaveAttribute("href", "/diagnostics");
  });

  it("never shows production numbers while production is not tracked", async () => {
    mockInvoke({
      get_dashboard: () =>
        base({ counts: { total: 1, active: 1, archived: 0, missing: 0, templates: 0 }, recentlyAdded: [makeProject()] }),
    });
    renderWithApp(<DashboardPage />);
    expect(await screen.findByText(/Not tracked yet/)).toBeInTheDocument();
    expect(screen.queryByText(/Completed productions/i)).not.toBeInTheDocument();
  });

  it("prefers recently opened projects over recently added", async () => {
    mockInvoke({
      get_dashboard: () =>
        base({
          counts: { total: 2, active: 2, archived: 0, missing: 0, templates: 0 },
          recentlyOpened: [makeProject({ id: 2, displayName: "opened-one", lastOpenedAt: "2026-12-01 09:00:00" })],
          recentlyAdded: [makeProject({ id: 3, displayName: "added-one" })],
        }),
    });
    renderWithApp(<DashboardPage />);
    expect(await screen.findByText("Recently opened")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /opened-one/ })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /added-one/ })).not.toBeInTheDocument();
  });

  it("shows an error with retry when the dashboard cannot load", async () => {
    let fail = true;
    mockInvoke({
      get_dashboard: () => {
        if (fail) throw "database is locked";
        return base();
      },
    });
    renderWithApp(<DashboardPage />);
    expect(await screen.findByText("database is locked")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("No projects registered yet")).toBeInTheDocument();
  });

  it("shows production statuses once Studio has recorded stage runs", async () => {
    mockInvoke({
      get_dashboard: () =>
        base({
          counts: { total: 3, active: 3, archived: 0, missing: 0, templates: 0 },
          recentlyAdded: [makeProject()],
          production: { tracked: true, runsRecorded: 4, byStatus: { inProgress: 1, failed: 1, notStarted: 1 } },
        }),
    });
    renderWithApp(<DashboardPage />);
    const list = await screen.findByRole("list", { name: "Production statuses" });
    expect(list).toHaveTextContent("Failed1");
    expect(list).toHaveTextContent("In progress1");
    expect(list).toHaveTextContent("Not started1");
    expect(screen.getByText(/From 4 stage runs in Studio/)).toBeInTheDocument();
  });
});
