import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ProjectDetailPage from "./ProjectDetail";
import { mockInvoke, renderWithApp } from "../test/utils";
import type { Project, ProjectDetail } from "../api";

function fixture(over: Partial<Project> = {}): ProjectDetail {
  return {
    project: {
      id: 7,
      path: "/videos/rust",
      displayName: "rust-chapter-3",
      videoTitle: "Rust 3",
      description: null,
      archived: false,
      missing: false,
      isTemplate: false,
      addedAt: "",
      ...over,
    },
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
  it("shows the video.json summary and the paid-voice warning", async () => {
    mockInvoke({ get_project_detail: () => fixture() });
    renderWithApp(<ProjectDetailPage />, route);
    expect(await screen.findByRole("heading", { name: "rust-chapter-3" })).toBeInTheDocument();
    expect(screen.getByText("Paid voice provider configured")).toBeInTheDocument();
    expect(screen.getByText("Active")).toBeInTheDocument();
  });

  it("renames the display name only and confirms the folder was untouched", async () => {
    let current = fixture();
    const calls: unknown[] = [];
    mockInvoke({
      get_project_detail: () => current,
      rename_project: (args) => {
        calls.push(args);
        current = fixture({ displayName: args!.name as string });
        return current.project;
      },
    });
    renderWithApp(<ProjectDetailPage />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Rename display name" }));
    const input = screen.getByLabelText("Display name");
    await userEvent.clear(input);
    await userEvent.type(input, "Rust, chapter 3");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(calls).toEqual([{ id: 7, name: "Rust, chapter 3" }]);
    expect(await screen.findByText(/folder on disk was not renamed/)).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Rust, chapter 3" })).toBeInTheDocument();
  });

  it("disables Open folder and explains when the project is missing", async () => {
    const d = fixture({ missing: true });
    d.detail = { ...d.detail, available: false, video: null };
    mockInvoke({ get_project_detail: () => d });
    renderWithApp(<ProjectDetailPage />, route);
    expect(await screen.findByText(/cannot be found/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Open folder/ })).toBeDisabled();
  });
});
