import { describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ProjectDetailPage from "./ProjectDetailPage";
import { invokedCalls, makeProject, mockInvoke, renderWithApp } from "../../test/utils";
import type { Project, ProjectDetail } from "../../lib/api";

function fixture(over: Partial<Project> = {}): ProjectDetail {
  return {
    project: makeProject({ id: 7, path: "/videos/rust", displayName: "rust-chapter-3", videoTitle: "Rust 3", ...over }),
    detail: {
      available: true,
      files: [
        { name: "video.json", expected: "file", present: true },
        { name: "out", expected: "folder", present: false },
      ],
      video: { title: "Rust 3", size: "1080p", language: "en", voice: "elevenlabs (provider)", theme: null, paidVoice: "yes" },
      videoError: null,
    },
  };
}

const route = { route: "/projects/7", path: "/projects/:id" };

describe("Project detail", () => {
  it("records the visit and shows lifecycle and production as separate rows", async () => {
    mockInvoke({ get_project_detail: () => fixture(), mark_project_opened: () => null });
    renderWithApp(<ProjectDetailPage />, route);
    expect(await screen.findByRole("heading", { name: "rust-chapter-3" })).toBeInTheDocument();
    expect(invokedCalls("mark_project_opened")).toEqual([{ id: 7 }]);
    const lifecycle = screen.getByText("Lifecycle").closest("div")!;
    const production = screen.getByText("Production").closest("div")!;
    expect(within(lifecycle).getByText("Active")).toBeInTheDocument();
    expect(within(production).getByText("Not started")).toBeInTheDocument();
    expect(within(production).getByText(/not tracked yet/)).toBeInTheDocument();
    expect(screen.getByText("Paid voice provider configured")).toBeInTheDocument();
  });

  it("renames the display name only and confirms the folder was untouched", async () => {
    mockInvoke({
      get_project_detail: () => fixture(),
      mark_project_opened: () => null,
      rename_project: (args) => fixture({ displayName: args!.name as string }).project,
    });
    renderWithApp(<ProjectDetailPage />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Rename display name" }));
    const input = screen.getByLabelText("Display name");
    await userEvent.clear(input);
    await userEvent.type(input, "Rust, chapter 3{Enter}");
    expect(invokedCalls("rename_project")).toEqual([{ id: 7, name: "Rust, chapter 3" }]);
    expect(await screen.findByText(/folder on disk was not renamed/)).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Rust, chapter 3" })).toBeInTheDocument();
  });

  it("archives without touching production status", async () => {
    mockInvoke({
      get_project_detail: () => fixture(),
      mark_project_opened: () => null,
      set_project_archived: (args) => fixture({ archived: args!.archived as boolean }).project,
    });
    renderWithApp(<ProjectDetailPage />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    expect(await screen.findByText("Project archived. Nothing was deleted.")).toBeInTheDocument();
    const lifecycle = screen.getByText("Lifecycle").closest("div")!;
    expect(within(lifecycle).getByText("Archived")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Restore" })).toBeInTheDocument();
    expect(within(screen.getByText("Production").closest("div")!).getByText("Not started")).toBeInTheDocument();
  });

  it("enables Save note only for real changes", async () => {
    mockInvoke({
      get_project_detail: () => fixture({ description: "keep" }),
      mark_project_opened: () => null,
      set_project_description: (args) => fixture({ description: args!.text as string }).project,
    });
    renderWithApp(<ProjectDetailPage />, route);
    const save = await screen.findByRole("button", { name: "Save note" });
    expect(save).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Studio note"), " more");
    expect(save).toBeEnabled();
    await userEvent.click(save);
    expect(invokedCalls("set_project_description")).toEqual([{ id: 7, text: "keep more" }]);
  });

  it("disables Open folder and explains when the project is missing", async () => {
    const d = fixture({ missing: true });
    d.detail = { ...d.detail, available: false, video: null };
    mockInvoke({ get_project_detail: () => d, mark_project_opened: () => null });
    renderWithApp(<ProjectDetailPage />, route);
    expect(await screen.findByText("Project folder unavailable")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Open folder/ })).toBeDisabled();
  });

  it("shows an error state for an unknown project", async () => {
    mockInvoke({
      get_project_detail: () => {
        throw "project not found";
      },
      mark_project_opened: () => {
        throw "project not found";
      },
    });
    renderWithApp(<ProjectDetailPage />, route);
    expect(await screen.findByText("Could not load this project")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Projects/ })).toBeInTheDocument();
  });

  it("offers Open in VS Code only when VS Code was found, and opens the project by id", async () => {
    mockInvoke({
      get_project_detail: () => fixture(),
      mark_project_opened: () => null,
      get_environment: () => ({ tools: [{ id: "vscode", state: "ready" }] }),
      open_project_in_editor: () => null,
    });
    renderWithApp(<ProjectDetailPage />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Open in VS Code" }));
    expect(invokedCalls("open_project_in_editor")).toEqual([{ id: 7 }]);
  });

  it("hides Open in VS Code when it is not installed", async () => {
    mockInvoke({
      get_project_detail: () => fixture(),
      mark_project_opened: () => null,
      get_environment: () => ({ tools: [{ id: "vscode", state: "missing" }] }),
    });
    renderWithApp(<ProjectDetailPage />, route);
    await screen.findByRole("heading", { name: "rust-chapter-3" });
    expect(screen.queryByRole("button", { name: "Open in VS Code" })).not.toBeInTheDocument();
  });
});
