import { describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import DiagnosticsPage, { reportText } from "./DiagnosticsPage";
import { invokedCalls, mockInvoke, renderWithApp } from "../../test/utils";
import type { DoctorReport, EnvironmentReport, ToolStatus } from "../../lib/api";

const tool = (over: Partial<ToolStatus>): ToolStatus => ({
  id: "ffmpeg",
  label: "FFmpeg",
  purpose: "Encodes video and audio",
  required: true,
  state: "ready",
  source: "detected",
  path: "/usr/bin/ffmpeg",
  version: "8.0.1",
  detail: "Detected (on PATH or system).",
  remedy: null,
  candidates: [],
  ...over,
});

function env(over: Partial<EnvironmentReport> = {}): EnvironmentReport {
  return {
    explainroo: {
      path: "/home/u/explainroo",
      state: "found",
      version: "0.5.0",
      detail: null,
      nodeRequirement: ">=20.11",
      testedVersion: "0.5.0",
      versionMatches: true,
      suggestion: null,
      remedy: null,
    },
    tools: [
      tool({
        id: "node",
        label: "Node.js",
        path: "/home/u/.nvm/versions/node/v22.23.3/bin/node",
        version: "22.23.3",
        detail: "Detected (nvm default). Confirm it to use it for runs.",
        candidates: [
          { path: "/home/u/.nvm/versions/node/v22.23.3/bin/node", version: "22.23.3", label: "nvm default", meetsRequirement: true },
          { path: "/home/u/.nvm/versions/node/v25.8.1/bin/node", version: "25.8.1", label: "nvm", meetsRequirement: true },
          { path: "/usr/bin/node", version: "18.0.0", label: "system", meetsRequirement: false },
        ],
      }),
      tool({}),
      tool({ id: "chrome", label: "Chrome / Chromium", state: "missing", source: "notFound", path: null, version: null, detail: "Chrome / Chromium was not found.", remedy: "Install Google Chrome or Chromium." }),
      tool({ id: "vscode", label: "Visual Studio Code", required: false, state: "missing", source: "notFound", path: null, version: null, detail: "Not found.", remedy: "Optional." }),
    ],
    platform: "linux x86_64",
    durationMs: 640,
    readyToRun: false,
    ...over,
  };
}

const route = { route: "/diagnostics", path: "/diagnostics" };

describe("Diagnostics page", () => {
  it("summarises readiness and shows each tool with its state, source and remedy", async () => {
    mockInvoke({ get_environment: () => env() });
    renderWithApp(<DiagnosticsPage />, route);
    expect(await screen.findByText(/1 item\(s\) need attention/)).toBeInTheDocument();
    expect(screen.getByText("Tested version")).toBeInTheDocument();
    const chrome = screen.getByRole("listitem", { name: "Chrome / Chromium" });
    expect(within(chrome).getByLabelText("Missing")).toBeInTheDocument();
    expect(within(chrome).getByText(/Install Google Chrome/)).toBeInTheDocument();
    const vscode = screen.getByRole("listitem", { name: "Visual Studio Code" });
    expect(within(vscode).getByText("Optional", { selector: "span" })).toBeInTheDocument();
    expect(within(vscode).queryByRole("button", { name: "Choose…" })).not.toBeInTheDocument();
  });

  it("confirms a detected tool by storing its detected path", async () => {
    mockInvoke({
      get_environment: () => env(),
      set_tool_path: (args) => {
        const e = env();
        e.tools[1] = tool({ source: "configured", detail: "Chosen in Studio." });
        expect(args).toEqual({ tool: "ffmpeg", path: "/usr/bin/ffmpeg" });
        return e;
      },
    });
    renderWithApp(<DiagnosticsPage />, route);
    const ffmpeg = await screen.findByRole("listitem", { name: "FFmpeg" });
    await userEvent.click(within(ffmpeg).getByRole("button", { name: "Confirm" }));
    expect(await within(screen.getByRole("listitem", { name: "FFmpeg" })).findByText("Chosen in Studio")).toBeInTheDocument();
    expect(within(screen.getByRole("listitem", { name: "FFmpeg" })).getByRole("button", { name: "Use detection" })).toBeInTheDocument();
  });

  it("lists every Node found and lets the user pick a compatible one", async () => {
    mockInvoke({ get_environment: () => env(), set_tool_path: () => env() });
    renderWithApp(<DiagnosticsPage />, route);
    const node = await screen.findByRole("listitem", { name: "Node.js" });
    await userEvent.click(within(node).getByText("3 copies found"));
    expect(within(node).getByText("In use")).toBeInTheDocument();
    const rows = within(node).getAllByRole("listitem");
    expect(within(rows[2]).queryByRole("button", { name: "Use this" })).not.toBeInTheDocument(); // too old
    await userEvent.click(within(rows[1]).getByRole("button", { name: "Use this" }));
    expect(invokedCalls("set_tool_path")).toEqual([{ tool: "node", path: "/home/u/.nvm/versions/node/v25.8.1/bin/node" }]);
  });

  it("offers a detected Explainroo folder and saves a typed one", async () => {
    const notSet = env({
      explainroo: { ...env().explainroo, path: null, state: "notConfigured", version: null, versionMatches: null, suggestion: "/home/u/Projects/explainroo", remedy: "Choose the folder." },
    });
    mockInvoke({ get_environment: () => notSet, set_explainroo_folder: () => env() });
    renderWithApp(<DiagnosticsPage />, route);
    expect(await screen.findByText("Location not set")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Use this folder" }));
    expect(invokedCalls("set_explainroo_folder")).toEqual([{ path: "/home/u/Projects/explainroo" }]);
    expect(await screen.findByText("Tested version")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Explainroo folder path"), "/x/y{Enter}");
    expect(invokedCalls("set_explainroo_folder")).toContainEqual({ path: "/x/y" });
  });

  it("warns about an untested Explainroo version", async () => {
    mockInvoke({ get_environment: () => env({ explainroo: { ...env().explainroo, version: "0.6.0", versionMatches: false } }) });
    renderWithApp(<DiagnosticsPage />, route);
    expect(await screen.findByText("Untested version (tested with 0.5.0)")).toBeInTheDocument();
  });

  it("runs doctor and shows its checks", async () => {
    const report: DoctorReport = {
      ok: true,
      exitCode: 0,
      checks: [
        { name: "node", state: "ready", ok: true, detail: "v22.23.3", info: false },
        { name: "espeak-ng", state: "not needed", ok: true, detail: "only for other languages", info: false },
        { name: "keys file", state: null, ok: true, detail: "/home/u/.config/explainroo/.env", info: true },
      ],
      command: ["/node", "/e/bin/explainroo.js", "doctor", "--json"],
      durationMs: 1800,
      error: null,
    };
    mockInvoke({ get_environment: () => env(), run_explainroo_doctor: () => report });
    renderWithApp(<DiagnosticsPage />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Run doctor" }));
    expect(await screen.findByText("All checks passed")).toBeInTheDocument();
    const checks = screen.getByRole("list", { name: "Doctor checks" });
    expect(within(checks).getByText("not needed")).toBeInTheDocument();
    expect(within(checks).getByText("info")).toBeInTheDocument();
    expect(screen.getByText(/doctor --json$/)).toBeInTheDocument();
  });

  it("disables doctor until Explainroo is found", async () => {
    mockInvoke({ get_environment: () => env({ explainroo: { ...env().explainroo, state: "notConfigured", path: null } }) });
    renderWithApp(<DiagnosticsPage />, route);
    expect(await screen.findByRole("button", { name: "Run doctor" })).toBeDisabled();
  });

  it("shows doctor output it cannot read as an error, never as a pass", async () => {
    mockInvoke({
      get_environment: () => env(),
      run_explainroo_doctor: () => ({ ok: false, exitCode: 1, checks: [], command: ["n"], durationMs: 10, error: "doctor printed no JSON" }),
    });
    renderWithApp(<DiagnosticsPage />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Run doctor" }));
    expect(await screen.findByText("Could not read doctor's answer")).toBeInTheDocument();
    expect(screen.queryByText("All checks passed")).not.toBeInTheDocument();
  });

  it("builds a plain-text report without credentials", () => {
    const text = reportText(env(), null);
    expect(text).toContain("Explainroo: Found 0.5.0 at /home/u/explainroo (tested with 0.5.0)");
    expect(text).toContain("Chrome / Chromium: missing");
    expect(text).toContain("Ready to run stages: no");
  });

  it("adds provider key states from Rust to the report, names only", () => {
    const text = reportText(env(), null, ["Key store: available", "ELEVENLABS_API_KEY: saved 2026-12-15 10:00:00, last check: Ok"]);
    expect(text).toContain("Provider keys:\n  Key store: available\n  ELEVENLABS_API_KEY: saved");
    expect(reportText(env(), null)).not.toContain("Provider keys");
  });

  it("shows an error with retry when detection fails", async () => {
    mockInvoke({
      get_environment: () => {
        throw "environment check failed";
      },
    });
    renderWithApp(<DiagnosticsPage />, route);
    expect(await screen.findByText("environment check failed")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();
  });
});
