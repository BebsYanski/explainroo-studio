import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { AssetListing } from "../../lib/api";
import {
  invokedCalls,
  makeProject,
  mockInvoke,
  renderWithApp,
} from "../../test/utils";
import AssetsPage from "./AssetsPage";
import { clearAssetCacheForTests } from "./lazy";

const listing = (over: Partial<AssetListing> = {}): AssetListing => ({
  hasAssetsDir: true,
  entries: [
    {
      relPath: "assets/logo.png",
      kind: "image",
      ext: "png",
      size: 2048,
      modifiedMs: 1,
      link: false,
      usage: {
        state: "referenced",
        sites: [{ file: "scenes.js", line: 4 }],
        viaFolder: null,
      },
    },
    {
      relPath: "assets/spare.png",
      kind: "image",
      ext: "png",
      size: 1024,
      modifiedMs: 2,
      link: false,
      usage: { state: "noReferenceFound" },
    },
    {
      relPath: "assets/bg/bg-dark.png",
      kind: "image",
      ext: "png",
      size: 1024,
      modifiedMs: 2,
      link: false,
      usage: {
        state: "unknown",
        builtBy: [
          {
            file: "scenes.js",
            line: 5,
            pattern: "assets/bg/bg-….png",
            scope: "assets/bg/",
          },
        ],
      },
    },
    {
      relPath: "assets/tone.wav",
      kind: "audio",
      ext: "wav",
      size: 50000,
      modifiedMs: 3,
      link: false,
      usage: {
        state: "referenced",
        sites: [{ file: "video.json", line: 1 }],
        viaFolder: null,
      },
    },
  ],
  missing: [
    {
      relPath: "assets/clips/gone.mp4",
      kind: "video",
      sites: [{ file: "scenes.js", line: 5 }],
    },
  ],
  sources: ["scenes.js", "video.json"],
  dynamic: [
    {
      file: "scenes.js",
      line: 5,
      pattern: "assets/bg/bg-….png",
      scope: "assets/bg/",
    },
  ],
  truncated: false,
  signature: "sig1",
  ...over,
});

function setup(
  over: Record<
    string,
    (a: Record<string, unknown> | undefined) => unknown
  > = {},
) {
  mockInvoke({
    get_project_detail: () => ({
      project: makeProject({ displayName: "Demo" }),
    }),
    list_project_assets: () => listing(),
    project_assets_signature: () => "sig1",
    asset_thumbnail: (a) =>
      String(a!.relPath).endsWith(".png") ? "data:image/png;base64,AAAA" : null,
    asset_details: (a) => ({
      relPath: a!.relPath,
      size: 2048,
      modifiedMs: 1,
      format: String(a!.relPath).endsWith(".wav")
        ? "WAV / WAVE (Waveform Audio)"
        : "PNG",
      width: String(a!.relPath).endsWith(".wav") ? null : 640,
      height: String(a!.relPath).endsWith(".wav") ? null : 360,
      durationSeconds: String(a!.relPath).endsWith(".wav") ? 12.4 : null,
      videoCodec: null,
      audioCodec: String(a!.relPath).endsWith(".wav") ? "pcm_s16le" : null,
      note: null,
    }),
    asset_media_url: (a) =>
      `http://127.0.0.1:5000/media/${encodeURIComponent(String(a!.relPath))}`,
    open_asset: () => null,
    reveal_asset: () => null,
    ...over,
  });
  renderWithApp(<AssetsPage />, {
    route: "/projects/1/assets",
    path: "/projects/:id/assets",
  });
}

const grid = () => screen.getByRole("list", { name: "Assets" });
const tileNames = () =>
  within(grid())
    .getAllByRole("button")
    .map((b) => b.getAttribute("aria-label")!.split(",")[0]);

describe("AssetsPage", () => {
  beforeEach(() => clearAssetCacheForTests());

  it("shows every asset with its state, missing files first, and lazy metadata", async () => {
    setup();
    await screen.findByRole("list", { name: "Assets" });
    expect(tileNames()).toEqual([
      "assets/bg/bg-dark.png",
      "assets/clips/gone.mp4",
      "assets/logo.png",
      "assets/spare.png",
      "assets/tone.wav",
    ]);
    expect(
      screen.getByLabelText("assets/logo.png, Referenced"),
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText("assets/spare.png, No reference found"),
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText("assets/bg/bg-dark.png, Can't tell"),
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText("assets/clips/gone.mp4, Missing"),
    ).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "1 file is named in the project but not found on disk",
    );
    expect(
      screen.getByText(/built while the video renders/),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(
        within(screen.getByLabelText("assets/tone.wav, Referenced")).getByText(
          "0:12",
        ),
      ).toBeInTheDocument(),
    );
    expect(
      within(screen.getByLabelText("assets/logo.png, Referenced")).getByText(
        "640×360",
      ),
    ).toBeInTheDocument();
    // Missing files are never read.
    expect(
      invokedCalls("asset_details").some((a) =>
        (a as { relPath: string }).relPath.includes("gone"),
      ),
    ).toBe(false);
  });

  it("filters by type and status, and shows the missing ones on request", async () => {
    setup();
    await screen.findByRole("list", { name: "Assets" });
    await userEvent.click(screen.getByRole("radio", { name: /Audio 1/ }));
    expect(tileNames()).toEqual(["assets/tone.wav"]);
    await userEvent.click(screen.getByRole("radio", { name: /All 5/ }));
    await userEvent.selectOptions(screen.getByLabelText("Status"), "none");
    expect(tileNames()).toEqual(["assets/spare.png"]);
    await userEvent.click(screen.getByRole("button", { name: "Show missing" }));
    expect(tileNames()).toEqual(["assets/clips/gone.mp4"]);
    await userEvent.type(
      screen.getByLabelText("Search assets"),
      "nothing-like-this",
    );
    expect(screen.getByText("No assets match")).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole("button", { name: "Clear filters" }),
    );
    expect(tileNames()).toHaveLength(5);
  });

  it("opens details with a preview, references and external actions", async () => {
    setup();
    await userEvent.click(
      await screen.findByLabelText("assets/tone.wav, Referenced"),
    );
    const panel = screen.getByRole("complementary", { name: "Asset details" });
    await waitFor(() =>
      expect(
        within(panel).getByText("WAV / WAVE (Waveform Audio)"),
      ).toBeInTheDocument(),
    );
    expect(within(panel).getByText("pcm_s16le")).toBeInTheDocument();
    expect(within(panel).getByLabelText("Preview of tone.wav")).toHaveAttribute(
      "src",
      expect.stringContaining("http://127.0.0.1:5000/media/"),
    );
    expect(
      within(panel).getByRole("link", { name: "video.json:1" }),
    ).toHaveAttribute("href", "/projects/1/files?file=video.json");
    await userEvent.click(within(panel).getByRole("button", { name: "Open" }));
    await userEvent.click(
      within(panel).getByRole("button", { name: "Show in folder" }),
    );
    expect(invokedCalls("open_asset")).toEqual([
      { projectId: 1, relPath: "assets/tone.wav" },
    ]);
    expect(invokedCalls("reveal_asset")).toEqual([
      { projectId: 1, relPath: "assets/tone.wav" },
    ]);
    await userEvent.keyboard("{Escape}");
    expect(
      screen.queryByRole("complementary", { name: "Asset details" }),
    ).not.toBeInTheDocument();
  });

  it("explains missing and unknown states without offering actions on missing files", async () => {
    setup();
    await userEvent.click(
      await screen.findByLabelText("assets/clips/gone.mp4, Missing"),
    );
    let panel = screen.getByRole("complementary", { name: "Asset details" });
    expect(panel).toHaveTextContent(
      "there is no file at assets/clips/gone.mp4",
    );
    expect(
      within(panel).queryByRole("button", { name: "Open" }),
    ).not.toBeInTheDocument();
    expect(invokedCalls("asset_media_url")).toEqual([]);
    await userEvent.click(
      screen.getByLabelText("assets/bg/bg-dark.png, Can't tell"),
    );
    panel = screen.getByRole("complementary", { name: "Asset details" });
    expect(panel).toHaveTextContent("Can't tell whether it is used");
    expect(panel).toHaveTextContent("assets/bg/bg-….png");
  });

  it("reloads when the assets change outside Studio", async () => {
    let sig = "sig1";
    let l = listing();
    setup({
      project_assets_signature: () => sig,
      list_project_assets: () => l,
    });
    await screen.findByRole("list", { name: "Assets" });
    l = listing({
      signature: "sig2",
      entries: [
        ...listing().entries,
        {
          relPath: "assets/new.png",
          kind: "image",
          ext: "png",
          size: 10,
          modifiedMs: 9,
          link: false,
          usage: { state: "noReferenceFound" },
        },
      ],
    });
    sig = "sig2";
    await waitFor(
      () =>
        expect(
          screen.getByLabelText("assets/new.png, No reference found"),
        ).toBeInTheDocument(),
      { timeout: 6000 },
    );
  }, 10000);

  it("explains a project without an assets folder instead of creating one", async () => {
    setup({
      list_project_assets: () =>
        listing({ hasAssetsDir: false, entries: [], missing: [], dynamic: [] }),
    });
    expect(
      await screen.findByText("This project has no assets folder"),
    ).toBeInTheDocument();
    expect(screen.getByText(/does not create it/)).toBeInTheDocument();
  });

  it("renders large libraries in pages", async () => {
    const many = Array.from({ length: 300 }, (_, i) => ({
      relPath: `assets/img-${String(i).padStart(3, "0")}.png`,
      kind: "image" as const,
      ext: "png",
      size: 10,
      modifiedMs: 1,
      link: false,
      usage: { state: "noReferenceFound" as const },
    }));
    setup({
      list_project_assets: () =>
        listing({ entries: many, missing: [], dynamic: [] }),
    });
    await screen.findByRole("list", { name: "Assets" });
    expect(within(grid()).getAllByRole("listitem")).toHaveLength(120);
    expect(screen.getByText("Showing 120 of 300")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(within(grid()).getAllByRole("listitem")).toHaveLength(240);
  }, 20_000); // renders 300 tiles in jsdom: slow when the whole suite runs in parallel
});
