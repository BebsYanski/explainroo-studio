import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ScanPanel from "./ScanPanel";
import { invokedCalls, mockInvoke, renderWithApp } from "../../test/utils";
import type { Candidate, ScanResult } from "../../lib/api";

const cand = (over: Partial<Candidate>): Candidate => ({
  path: "/v/a",
  rootPath: "/v",
  relativePath: "a",
  depth: 1,
  folderName: "a",
  title: null,
  isTemplate: false,
  error: null,
  registered: false,
  ...over,
});

const result: ScanResult = {
  candidates: [
    cand({ path: "/v/new1", relativePath: "new1", folderName: "new1" }),
    cand({ path: "/v/new2", relativePath: "new2", folderName: "new2", error: "video.json is not valid JSON" }),
    cand({ path: "/v/_template", relativePath: "_template", folderName: "_template", isTemplate: true }),
    cand({ path: "/v/old", relativePath: "old", folderName: "old", registered: true }),
  ],
  summary: { rootsScanned: 1, dirsVisited: 9, symlinksSkipped: 0, depthLimited: 0, unreadable: [], truncated: null },
};

describe("ScanPanel", () => {
  it("disables scanning until a scan folder exists", async () => {
    mockInvoke({ list_scan_roots: () => [] });
    renderWithApp(<ScanPanel onChanged={() => {}} />);
    expect(await screen.findByText("No scan folders yet.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Scan$/ })).toBeDisabled();
  });

  it("select all skips templates and registered projects, then imports only the selection", async () => {
    const onChanged = vi.fn();
    mockInvoke({
      list_scan_roots: () => [{ id: 1, path: "/v", addedAt: "" }],
      scan_roots: () => result,
      import_projects: (args) =>
        (args!.paths as string[]).map((path) => ({ path, status: "imported", message: null })),
    });
    renderWithApp(<ScanPanel onChanged={onChanged} />);
    await screen.findByText("/v");
    await userEvent.click(screen.getByRole("button", { name: /^Scan$/ }));
    expect(await screen.findByText("video.json is not valid JSON")).toBeInTheDocument();
    expect(screen.getByLabelText("Select old")).toBeDisabled();

    await userEvent.click(screen.getByRole("button", { name: /Select all/ }));
    expect(screen.getByLabelText("Select new1")).toBeChecked();
    expect(screen.getByLabelText("Select new2")).toBeChecked();
    expect(screen.getByLabelText("Select _template")).not.toBeChecked();

    await userEvent.click(screen.getByRole("button", { name: /Import selected \(2\)/ }));
    expect(invokedCalls("import_projects")).toEqual([{ paths: ["/v/new1", "/v/new2"] }]);
    expect(await screen.findByText(/Imported 2, already registered 0, rejected 0/)).toBeInTheDocument();
    expect(onChanged).toHaveBeenCalled();
    expect(screen.getByLabelText("Select new1")).toBeDisabled();
  });

  it("asks before removing a scan folder and keeps it when cancelled", async () => {
    mockInvoke({ list_scan_roots: () => [{ id: 4, path: "/v", addedAt: "" }], remove_scan_root: () => true });
    renderWithApp(<ScanPanel onChanged={() => {}} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remove scan folder /v" }));
    const dialog = screen.getByRole("dialog", { name: "Remove scan folder?" });
    expect(dialog).toHaveTextContent("Registered projects stay registered");
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(invokedCalls("remove_scan_root")).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Remove scan folder /v" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove scan folder" }));
    expect(invokedCalls("remove_scan_root")).toEqual([{ id: 4 }]);
  });
});
