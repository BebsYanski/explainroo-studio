import { describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NewProjectDialog, suggestFolder } from "./NewProjectDialog";
import { invokedCalls, makeProject, mockInvoke, renderWithApp } from "../../test/utils";
import type { CreateCatalog } from "../../lib/api";

const catalog: CreateCatalog = {
  themes: [
    { id: "midnight", label: "midnight", description: "dark developer look" },
    { id: "paper", label: "paper", description: "hand-drawn marker" },
  ],
  sizes: [
    { id: "16:9", label: "16:9 (default)", description: "1920×1080, wide" },
    { id: "shorts", label: "shorts", description: "1080×1920, Shorts" },
  ],
  languages: [
    { id: "en", label: "English", description: "" },
    { id: "es", label: "Spanish", description: "" },
  ],
  voices: [
    { id: "af_heart", description: "American English, female (default)", language: "en", isDefault: true },
    { id: "am_eric", description: "American English, male", language: "en", isDefault: false },
    { id: "ef_dora", description: "Spanish, female (default)", language: "es", isDefault: true },
  ],
};

describe("New project dialog", () => {
  it("suggests safe folder names", () => {
    expect(suggestFolder("How DNS Works: Part 2!")).toBe("how-dns-works-part-2");
    expect(suggestFolder("  Épisode café ")).toBe("episode-cafe");
  });

  it("creates in the remembered location with the chosen settings and opens the project", async () => {
    mockInvoke({
      get_create_catalog: () => catalog,
      get_settings: () => ({ default_project_dir: "/home/u/videos" }),
      list_scan_roots: () => [{ id: 1, path: "/home/u/other", addedAt: "" }],
      create_project: () => makeProject({ id: 42, displayName: "how-dns-works" }),
    });
    renderWithApp(<NewProjectDialog open onClose={() => {}} />, { route: "/projects", path: "/projects" });
    const title = await screen.findByLabelText("Title");
    await waitFor(() => expect(title).toHaveFocus());
    await userEvent.type(title, "How DNS works");
    expect(screen.getByLabelText("Folder name")).toHaveValue("how-dns-works");
    await waitFor(() => expect(screen.getByLabelText("Location")).toHaveValue("/home/u/videos"));
    expect(screen.getByText("Will create /home/u/videos/how-dns-works")).toBeInTheDocument();

    await userEvent.selectOptions(screen.getByLabelText("Language"), "es");
    expect(screen.getByLabelText("Voice (free, Kokoro)")).toHaveValue("ef_dora");
    await userEvent.selectOptions(screen.getByLabelText("Theme"), "midnight");
    await userEvent.selectOptions(screen.getByLabelText("Size"), "shorts");
    await userEvent.click(screen.getByRole("button", { name: "Create project" }));

    expect(invokedCalls("create_project")).toEqual([
      { parent: "/home/u/videos", folder: "how-dns-works", title: "How DNS works", theme: "midnight", size: "shorts", language: "es", voice: "ef_dora" },
    ]);
    expect(await screen.findByText("other page")).toBeInTheDocument(); // navigated to /projects/42
  });

  it("keeps a folder name the user typed and shows Explainroo's refusal", async () => {
    mockInvoke({
      get_create_catalog: () => catalog,
      list_scan_roots: () => [{ id: 1, path: "/v", addedAt: "" }],
      create_project: () => {
        throw "/v/mine already exists. Studio only creates new folders, so nothing is ever overwritten.";
      },
    });
    renderWithApp(<NewProjectDialog open onClose={() => {}} />);
    await userEvent.type(await screen.findByLabelText("Title"), "Something");
    const folder = screen.getByLabelText("Folder name");
    await userEvent.clear(folder);
    await userEvent.type(folder, "mine");
    await userEvent.type(screen.getByLabelText("Title"), " else");
    expect(folder).toHaveValue("mine");
    await userEvent.click(screen.getByRole("button", { name: "Create project" }));
    expect(await screen.findByText(/already exists/)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "New project" })).toBeInTheDocument();
  });

  it("cannot create without a title or location, and adds a chosen location", async () => {
    mockInvoke({ get_create_catalog: () => catalog, list_scan_roots: () => [], pick_location: () => "/picked/here" });
    renderWithApp(<NewProjectDialog open onClose={() => {}} />);
    await userEvent.type(await screen.findByLabelText("Title"), "T");
    expect(screen.getByRole("button", { name: "Create project" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: /Choose/ }));
    await waitFor(() => expect(screen.getByLabelText("Location")).toHaveValue("/picked/here"));
    expect(screen.getByRole("button", { name: "Create project" })).toBeEnabled();
  });

  it("explains when Explainroo is not ready", async () => {
    mockInvoke({
      get_create_catalog: () => {
        throw "Set the Explainroo folder in Diagnostics first.";
      },
      list_scan_roots: () => [],
    });
    renderWithApp(<NewProjectDialog open onClose={() => {}} />);
    expect(await screen.findByText("Set the Explainroo folder in Diagnostics first.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Create project" })).toBeDisabled();
  });
});
