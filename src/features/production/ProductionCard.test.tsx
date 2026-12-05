import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { ProductionCard } from "./ProductionCard";
import { ToastProvider } from "../../components/ui";
import { emitTauriEvent, invokedCalls, makeRun, mockInvoke } from "../../test/utils";
import type { PreflightReport, StageRow, StagesView } from "../../lib/api";

const stage = (over: Partial<StageRow>): StageRow => ({
  id: "estimate",
  label: "Estimate",
  description: "Estimates the video length.",
  args: [],
  json: true,
  order: 0,
  inBatches: false,
  mayBuySpeech: false,
  needs: ["node"],
  outputs: [],
  verify: "estimate",
  options: [],
  runnable: true,
  latestRun: null,
  ...over,
});

const view = (stages: StageRow[]): StagesView => ({ explainrooVersion: "0.5.0", stages });

const ready = (over: Partial<PreflightReport> = {}): PreflightReport => ({
  stage: "estimate",
  ready: true,
  blockers: [],
  warnings: [],
  confirmations: [],
  cost: { voice: "free", providers: [], maySpend: false, explanation: "The voice is free." },
  command: ["/node", "/e/bin/explainroo.js", "voice", "/v/p", "--estimate", "--json"],
  ...over,
});

function renderCard() {
  return render(
    <ToastProvider>
      <MemoryRouter>
        <ProductionCard projectId={7} />
      </MemoryRouter>
    </ToastProvider>,
  );
}

describe("ProductionCard", () => {
  it("lists stages in order with their cost class and latest run", async () => {
    mockInvoke({
      list_stages: () =>
        view([
          stage({ latestRun: makeRun({ stage: "stage:estimate", summary: "About 3:58 long (an estimate)." }) }),
          stage({ id: "render", label: "Render", order: 5, mayBuySpeech: true, runnable: false }),
        ]),
    });
    renderCard();
    const est = await screen.findByRole("listitem", { name: "Estimate" });
    expect(within(est).getByText("never costs money")).toBeInTheDocument();
    expect(within(est).getByText(/About 3:58 long/)).toBeInTheDocument();
    const render = screen.getByRole("listitem", { name: "Render" });
    expect(within(render).getByText("can make narration")).toBeInTheDocument();
    expect(within(render).getByText("readiness only")).toBeInTheDocument();
    expect(within(render).getByText("Not run from Studio yet.")).toBeInTheDocument();
  });

  it("shows blockers with the action that fixes them and keeps Run disabled", async () => {
    mockInvoke({
      list_stages: () => view([stage({})]),
      preflight_stage: () =>
        ready({
          ready: false,
          blockers: [
            { code: "nodeNotConfirmed", message: "Confirm which Node.js Studio should use.", action: "diagnostics" },
            { code: "versionNotAcknowledged", message: "Explainroo 0.6.0 is installed.", action: "acknowledgeVersion" },
          ],
        }),
      acknowledge_explainroo_version: () => "0.6.0",
    });
    renderCard();
    await userEvent.click(await screen.findByRole("button", { name: "Prepare" }));
    const panel = await screen.findByLabelText("Estimate readiness");
    expect(within(panel).getByText("2 things to fix")).toBeInTheDocument();
    expect(within(panel).getByRole("link", { name: "Open Diagnostics" })).toHaveAttribute("href", "/diagnostics");
    expect(within(panel).getByRole("button", { name: /Run Estimate/ })).toBeDisabled();
    await userEvent.click(within(panel).getByRole("button", { name: "Acknowledge" }));
    expect(invokedCalls("acknowledge_explainroo_version")).toHaveLength(1);
    expect(await screen.findByText("Explainroo 0.6.0 acknowledged.")).toBeInTheDocument();
    expect(invokedCalls("preflight_stage").length).toBeGreaterThan(1);
  });

  it("requires every confirmation to be ticked and sends them with the run", async () => {
    mockInvoke({
      list_stages: () => view([stage({})]),
      preflight_stage: () => ready({ confirmations: [{ code: "maySpend", message: "This can buy speech.", action: null }] }),
      start_stage: () => makeRun({ id: 33, stage: "stage:estimate", status: "running", exitCode: null }),
      get_run_output: () => ({ run: makeRun({ id: 33, stage: "stage:estimate", status: "running" }), lines: [], firstSeq: 0, truncated: false, active: true }),
    });
    renderCard();
    await userEvent.click(await screen.findByRole("button", { name: "Prepare" }));
    const runBtn = await screen.findByRole("button", { name: /Run Estimate/ });
    expect(runBtn).toBeDisabled();
    await userEvent.click(screen.getByLabelText("This can buy speech."));
    expect(runBtn).toBeEnabled();
    await userEvent.click(runBtn);
    expect(invokedCalls("start_stage")).toEqual([{ projectId: 7, stage: "estimate", options: [], confirmed: ["maySpend"] }]);
    expect(await screen.findByRole("region", { name: "Run 33" })).toBeInTheDocument();
  });

  it("explains that non-runnable stages show readiness only, and shows the command", async () => {
    mockInvoke({
      list_stages: () => view([stage({ id: "render", label: "Render", runnable: false, mayBuySpeech: true })]),
      preflight_stage: () => ready({ stage: "render", warnings: [{ code: "narrationMissing", message: "2 scene(s) have no narration yet.", action: null }] }),
    });
    renderCard();
    await userEvent.click(await screen.findByRole("button", { name: "Check readiness" }));
    expect(await screen.findByText(/arrives in a later version/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Run Render/ })).not.toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Warnings" })).toHaveTextContent("2 scene(s) have no narration yet.");
    expect(screen.getByText(/--estimate --json/)).toBeInTheDocument();
  });

  it("refreshes when a stage run of this project finishes", async () => {
    let latest: StageRow["latestRun"] = null;
    mockInvoke({ list_stages: () => view([stage({ latestRun: latest })]) });
    renderCard();
    expect(await screen.findByText("Not run from Studio yet.")).toBeInTheDocument();
    latest = makeRun({ stage: "stage:estimate", summary: "About 1:36 long (an estimate)." });
    emitTauriEvent("run-state", latest);
    expect(await screen.findByText(/About 1:36 long/)).toBeInTheDocument();
  });

  it("offers stage options, re-checks with them, and sends them with the run", async () => {
    const voice = stage({
      id: "voice",
      label: "Voice",
      order: 1,
      mayBuySpeech: true,
      options: [{ id: "force", flag: "--force", label: "Make every scene again", confirm: "Makes every scene again." }],
    });
    mockInvoke({
      list_stages: () => view([voice]),
      preflight_stage: (args) =>
        ready({
          stage: "voice",
          confirmations: (args!.options as string[]).includes("force") ? [{ code: "option", message: "Makes every scene again.", action: null }] : [],
        }),
      start_stage: () => makeRun({ id: 8, stage: "stage:voice", status: "running" }),
      get_run_output: () => ({ run: makeRun({ id: 8, stage: "stage:voice", status: "running" }), lines: [], firstSeq: 0, truncated: false, active: true }),
    });
    renderCard();
    await userEvent.click(await screen.findByRole("button", { name: "Prepare" }));
    await userEvent.click(await screen.findByLabelText(/Make every scene again/));
    const confirm = await screen.findByLabelText("Makes every scene again.");
    expect(screen.getByRole("button", { name: /Run Voice/ })).toBeDisabled();
    await userEvent.click(confirm);
    await userEvent.click(screen.getByRole("button", { name: /Run Voice/ }));
    expect(invokedCalls("start_stage")).toEqual([{ projectId: 7, stage: "voice", options: ["force"], confirmed: ["option"] }]);
  });

  it("shows spend from Explainroo's history, never an estimate", async () => {
    mockInvoke({
      list_stages: () => view([stage({})]),
      get_project_spend: () => ({ usd: 1.5, attempts: 3, unknownPrice: 1, mayHaveCostUsd: 0.2, openJobs: 1, versions: 0 }),
    });
    renderCard();
    const line = await screen.findByLabelText("Recorded spend");
    expect(line).toHaveTextContent("Recorded spend: $1.50 over 3 paid attempts");
    expect(line).toHaveTextContent("1 with unknown price");
    expect(line).toHaveTextContent("1 unfinished paid job");
  });

  it("says plainly when nothing paid was recorded", async () => {
    mockInvoke({
      list_stages: () => view([stage({})]),
      get_project_spend: () => ({ usd: 0, attempts: 0, unknownPrice: 0, mayHaveCostUsd: 0, openJobs: 0, versions: 0 }),
    });
    renderCard();
    expect(await screen.findByText(/No paid speech or images recorded/)).toBeInTheDocument();
  });

  it("opens a past run's console and findings with View run", async () => {
    const past = makeRun({
      id: 21,
      stage: "stage:check",
      status: "findings",
      summary: "1 error(s) and 0 other finding(s) need your review.",
      result: { checks: [], findings: [{ level: "error", scene: "main", t: 0.25, message: "runs off the frame" }], facts: null },
    });
    mockInvoke({
      list_stages: () => view([stage({ id: "check", label: "Check", order: 2, latestRun: past })]),
      get_run_output: () => ({ run: past, lines: [], firstSeq: 0, truncated: false, active: false }),
    });
    renderCard();
    const row = await screen.findByRole("listitem", { name: "Check" });
    expect(within(row).getByText("Review required")).toBeInTheDocument();
    await userEvent.click(within(row).getByRole("button", { name: "View run" }));
    const findings = await screen.findByRole("list", { name: "Findings" });
    expect(findings).toHaveTextContent("main @ 0.25s");
    expect(findings).toHaveTextContent("runs off the frame");
    expect(within(row).queryByRole("button", { name: "View run" })).not.toBeInTheDocument();
  });
});
