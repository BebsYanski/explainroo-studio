import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import AppShell from "./AppShell";
import { ThemeProvider } from "../../lib/theme";
import { ToastProvider } from "../ui";
import { emitTauriEvent, invokedCalls, makeRun, mockInvoke } from "../../test/utils";

function renderShell(route = "/") {
  return render(
    <ThemeProvider>
      <ToastProvider>
        <MemoryRouter initialEntries={[route]}>
          <Routes>
            <Route element={<AppShell />}>
              <Route index element={<div>dashboard page</div>} />
              <Route path="projects" element={<div>projects page</div>} />
              <Route path="settings" element={<div>settings page</div>} />
            </Route>
          </Routes>
        </MemoryRouter>
      </ToastProvider>
    </ThemeProvider>,
  );
}

describe("App shell", () => {
  it("navigates with the sidebar and marks the current page", async () => {
    mockInvoke({});
    renderShell();
    expect(screen.getByText("dashboard page")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("link", { name: "Projects" }));
    expect(screen.getByText("projects page")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Projects" })).toHaveAttribute("aria-current", "page");
  });

  it("collapses the sidebar, keeps labels accessible, and saves the choice", async () => {
    mockInvoke({});
    renderShell();
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(nav).toHaveAttribute("data-collapsed", "false");
    await userEvent.click(screen.getByRole("button", { name: "Collapse sidebar" }));
    expect(nav).toHaveAttribute("data-collapsed", "true");
    expect(screen.getByRole("link", { name: "Dashboard" })).toBeInTheDocument();
    expect(invokedCalls("set_setting")).toContainEqual({ key: "sidebar_collapsed", value: "true" });
    expect(localStorage.getItem("studio.pref.sidebar_collapsed")).toBe("true");
  });

  it("restores the saved sidebar state from the database", async () => {
    mockInvoke({ get_settings: () => ({ sidebar_collapsed: "true" }) });
    renderShell();
    await waitFor(() =>
      expect(screen.getByRole("navigation", { name: "Main" })).toHaveAttribute("data-collapsed", "true"),
    );
  });

  it("supports Ctrl+B and Ctrl+, shortcuts", async () => {
    mockInvoke({});
    renderShell();
    await userEvent.keyboard("{Control>}b{/Control}");
    expect(screen.getByRole("navigation", { name: "Main" })).toHaveAttribute("data-collapsed", "true");
    await userEvent.keyboard("{Control>},{/Control}");
    expect(screen.getByText("settings page")).toBeInTheDocument();
  });

  it("shows an indicator while a run is active anywhere", async () => {
    let active = [makeRun({ id: 4, projectId: 9, status: "running" })];
    mockInvoke({ get_active_runs: () => active });
    renderShell();
    const indicator = await screen.findByRole("link", { name: "1 run active" });
    expect(indicator).toHaveAttribute("href", "/projects/9");
    active = [];
    emitTauriEvent("run-state", makeRun({ id: 4, projectId: 9, status: "succeeded" }));
    await waitFor(() => expect(screen.queryByRole("link", { name: "1 run active" })).not.toBeInTheDocument());
  });
});
