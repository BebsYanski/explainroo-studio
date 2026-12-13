import { screen, waitFor, fireEvent, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invokedCalls, makeProject, mockInvoke, renderWithApp } from "../../test/utils";
import FilesPage, { clearDraftsForTests } from "./FilesPage";

// CodeMirror needs layout APIs jsdom lacks; a textarea stands in with the same contract.
vi.mock("./CodeEditor", () => ({
  default: ({ value, onChange, onSave, label }: { value: string; onChange: (t: string) => void; onSave: () => void; label: string }) => (
    <textarea
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.ctrlKey && e.key === "s") onSave();
      }}
    />
  ),
}));

const stamp = (sha256: string, size = 10) => ({ sha256, size, modifiedMs: 1 });
const files = [
  { relPath: "script.md", size: 10, language: "markdown", main: true },
  { relPath: "video.json", size: 2, language: "json", main: true },
];

function setup(over: Record<string, (a: Record<string, unknown> | undefined) => unknown> = {}) {
  const disk: Record<string, { text: string; sha: string }> = {
    "script.md": { text: "# Title\n", sha: "a1" },
    "video.json": { text: "{}", sha: "j1" },
  };
  mockInvoke({
    get_project_detail: () => ({ project: makeProject({ displayName: "Demo" }) }),
    list_project_files: () => files,
    read_project_file: (a) => {
      const d = disk[a!.relPath as string];
      return { relPath: a!.relPath, text: d.text, stamp: stamp(d.sha), language: a!.relPath === "video.json" ? "json" : "markdown" };
    },
    project_file_stamp: (a) => stamp(disk[a!.relPath as string].sha),
    save_project_file: (a) => {
      const d = disk[a!.relPath as string];
      if (a!.expected !== d.sha) return { kind: "conflict", current: stamp(d.sha) };
      d.text = a!.text as string;
      d.sha = d.sha + "+";
      return { kind: "saved", stamp: stamp(d.sha), backupId: 7 };
    },
    list_file_backups: () => [{ id: 7, relPath: "script.md", reason: "save", createdAt: "2026-12-13 10:00:00", size: 8 }],
    restore_file_backup: () => ({ kind: "saved", stamp: stamp("r1"), backupId: 8 }),
    ...over,
  });
  renderWithApp(<FilesPage />, { route: "/projects/1/files", path: "/projects/:id/files" });
  return disk;
}

describe("FilesPage", () => {
  beforeEach(() => clearDraftsForTests());

  it("opens the first main file and saves edits with the loaded stamp", async () => {
    const disk = setup();
    const editor = await screen.findByLabelText("Editing script.md");
    expect(editor).toHaveValue("# Title\n");
    expect(screen.getByText("Saved")).toBeInTheDocument();
    await userEvent.type(editor, "More");
    expect(screen.getByText("Unsaved changes")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^save/i }));
    await waitFor(() => expect(disk["script.md"].text).toBe("# Title\nMore"));
    expect(invokedCalls("save_project_file")[0]).toMatchObject({ projectId: 1, relPath: "script.md", expected: "a1" });
    expect(await screen.findByText(/previous version was backed up/i)).toBeInTheDocument();
    expect(screen.getByText("Saved")).toBeInTheDocument();
  });

  it("shows a conflict instead of saving over an outside change", async () => {
    const disk = setup();
    const editor = await screen.findByLabelText("Editing script.md");
    await userEvent.type(editor, "x");
    disk["script.md"] = { text: "theirs", sha: "b2" };
    await userEvent.click(screen.getByRole("button", { name: /^save/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/changed outside Studio/);
    expect(disk["script.md"].text).toBe("theirs");
    expect(screen.getByRole("button", { name: /^save/i })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: /load their version/i }));
    await userEvent.click(screen.getByRole("button", { name: /discard changes/i }));
    await waitFor(() => expect(screen.getByLabelText("Editing script.md")).toHaveValue("theirs"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("overwrites only after confirmation, against the stamp it showed", async () => {
    const disk = setup();
    const editor = await screen.findByLabelText("Editing script.md");
    await userEvent.type(editor, "x");
    disk["script.md"] = { text: "theirs", sha: "b2" };
    await userEvent.click(screen.getByRole("button", { name: /^save/i }));
    await userEvent.click(await screen.findByRole("button", { name: /overwrite with mine/i }));
    await userEvent.click(screen.getByRole("button", { name: /^overwrite$/i }));
    await waitFor(() => expect(disk["script.md"].text).toBe("# Title\nx"));
    expect(invokedCalls("save_project_file")[1]).toMatchObject({ expected: "b2" });
  });

  it("reloads a clean file that changed outside Studio", async () => {
    // Real timers: the poll runs every 3 s.
    const disk = setup();
    await screen.findByLabelText("Editing script.md");
    disk["script.md"] = { text: "edited in vscode", sha: "c3" };
    await waitFor(() => expect(screen.getByLabelText("Editing script.md")).toHaveValue("edited in vscode"), { timeout: 5000 });
    expect(screen.getByText(/changed outside Studio and was reloaded/)).toBeInTheDocument();
  }, 10000);

  it("asks before switching away from unsaved changes", async () => {
    setup();
    const editor = await screen.findByLabelText("Editing script.md");
    fireEvent.change(editor, { target: { value: "draft" } });
    await userEvent.click(screen.getByRole("button", { name: /video\.json/ }));
    expect(screen.getByText(/discard your unsaved changes/i)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /cancel/i }));
    expect(screen.getByLabelText("Editing script.md")).toHaveValue("draft");
    await userEvent.click(screen.getByRole("button", { name: /video\.json/ }));
    await userEvent.click(screen.getByRole("button", { name: /discard changes/i }));
    expect(await screen.findByLabelText("Editing video.json")).toHaveValue("{}");
  });

  it("lists backups and restores one after confirmation", async () => {
    setup();
    await screen.findByLabelText("Editing script.md");
    await userEvent.click(screen.getByRole("button", { name: /backups/i }));
    expect(await screen.findByText(/before a save/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^restore$/i }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^restore$/i }));
    await waitFor(() => expect(invokedCalls("restore_file_backup")[0]).toMatchObject({ projectId: 1, backupId: 7, expected: "a1" }));
  });

  it("reports a file that cannot be listed", async () => {
    setup({ list_project_files: () => Promise.reject("Project folder is missing") });
    expect(await screen.findByText(/could not list the files/i)).toBeInTheDocument();
  });
});
