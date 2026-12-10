import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { BatchPanel } from "./BatchPanel";
import { ToastProvider } from "../../components/ui";
import { emitTauriEvent, invokedCalls, makeRun, mockInvoke } from "../../test/utils";
import type { BatchPreflight, BatchView, StageRow } from "../../lib/api";

const stage = (id: string, label: string, order: number, over: Partial<StageRow> = {}): StageRow => ({
  id,
  label,
  description: "",
  args: [],
  json: false,
  order,
  inBatches: true,
  mayBuySpeech: false,
  needs: [],
  outputs: [],
  verify: id,
  options: [],
  runnable: true,
  latestRun: null,
  ...over,
});
const stages = [
  stage("estimate", "Estimate", 0, { inBatches: false }),
  stage("voice", "Voice", 1),
  stage("check", "Check", 2),
  stage("render", "Render", 5, { options: [{ id: "draft", flag: "--draft", label: "Draft", confirm: null }] }),
];
const report = (over: Partial<BatchPreflight> = {}): BatchPreflight => ({ ready: true, steps: [], blockers: [], warnings: [], confirmations: [], ...over });
const batch = (over: Partial<BatchView> = {}): BatchView => ({
  id: "b1",
  projectId: 7,
  status: "running",
  reason: null,
  position: 0,
  steps: [
    { stage: "check", options: [], run: null },
    { stage: "render", options: [], run: null },
  ],
  startedAt: "2026-12-10 10:00:00",
  finishedAt: null,
  ...over,
});

function show(onRun = vi.fn()) {
  render(
    <ToastProvider>
      <MemoryRouter>
        <BatchPanel projectId={7} stages={stages} onRun={onRun} />
      </MemoryRouter>
    </ToastProvider>,
  );
  return onRun;
}

describe("BatchPanel", () => {
  it("checks the ticked stages, needs every confirmation, then starts", async () => {
    mockInvoke({
      preflight_batch: () => report({ steps: [{ stage: "voice", options: [] }, { stage: "render", options: ["draft"] }], confirmations: [{ code: "maySpend", message: "May buy speech.", action: null }] }),
      start_batch: () => batch(),
    });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Set up…" }));
    expect(screen.queryByLabelText("Estimate")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Check readiness" })).toBeDisabled();
    await userEvent.click(screen.getByLabelText("Render"));
    await userEvent.click(screen.getByLabelText("Draft"));
    await userEvent.click(screen.getByLabelText("Voice"));
    await userEvent.click(screen.getByRole("button", { name: "Check readiness" }));
    expect(await screen.findByText("Order: Voice → Render")).toBeInTheDocument();
    const start = screen.getByRole("button", { name: "Start automatic run" });
    expect(start).toBeDisabled();
    await userEvent.click(screen.getByLabelText("May buy speech."));
    await userEvent.click(start);
    expect(invokedCalls("start_batch")).toEqual([
      { projectId: 7, steps: [{ stage: "voice", options: [] }, { stage: "render", options: ["draft"] }], confirmed: ["maySpend"] },
    ]);
    expect(await screen.findByRole("button", { name: "Cancel automatic run" })).toBeInTheDocument();
  });

  it("makes a changed selection check again before it can start", async () => {
    mockInvoke({ preflight_batch: () => report({ steps: [{ stage: "voice", options: [] }] }) });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Set up…" }));
    await userEvent.click(screen.getByLabelText("Voice"));
    await userEvent.click(screen.getByRole("button", { name: "Check readiness" }));
    expect(await screen.findByRole("button", { name: "Start automatic run" })).toBeEnabled();
    await userEvent.click(screen.getByLabelText("Check"));
    expect(screen.queryByRole("button", { name: "Start automatic run" })).not.toBeInTheDocument();
  });

  it("cannot start while something blocks", async () => {
    mockInvoke({ preflight_batch: () => report({ ready: false, blockers: [{ code: "x", message: "Paid voices are blocked.", action: "settings" }] }) });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Set up…" }));
    await userEvent.click(screen.getByLabelText("Voice"));
    await userEvent.click(screen.getByRole("button", { name: "Check readiness" }));
    expect(await screen.findByText("Paid voices are blocked.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start automatic run" })).toBeDisabled();
  });

  it("offers continue, re-check and stop only for findings", async () => {
    mockInvoke({ get_batch: () => batch({ status: "paused", reason: "1 error(s) need your review." }), decide_batch: () => null });
    show();
    expect(await screen.findByText("1 error(s) need your review.")).toBeInTheDocument();
    const actions = screen.getByRole("group", { name: "Automatic run actions" });
    expect(within(actions).getByRole("button", { name: "Run Check again" })).toBeInTheDocument();
    expect(within(actions).getByRole("button", { name: "Stop" })).toBeInTheDocument();
    await userEvent.click(within(actions).getByRole("button", { name: "Continue anyway" }));
    expect(invokedCalls("decide_batch")).toEqual([{ batchId: "b1", decision: "continue" }]);
    expect(screen.queryByRole("button", { name: "Set up…" })).not.toBeInTheDocument();
  });

  it("offers only retry or end after a failure", async () => {
    mockInvoke({ get_batch: () => batch({ status: "halted", position: 1 }), decide_batch: () => null });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Retry Render" }));
    expect(invokedCalls("decide_batch")).toEqual([{ batchId: "b1", decision: "retry" }]);
    expect(screen.getByRole("button", { name: "End automatic run" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continue anyway" })).not.toBeInTheDocument();
  });

  it("follows live events of this project and shows the running stage", async () => {
    mockInvoke({});
    const onRun = show();
    await screen.findByRole("button", { name: "Set up…" });
    emitTauriEvent("batch-state", batch({ projectId: 99 }));
    expect(screen.queryByRole("button", { name: "Cancel automatic run" })).not.toBeInTheDocument();
    const steps = batch().steps;
    emitTauriEvent("batch-state", batch({ steps: [{ ...steps[0], run: makeRun({ id: 51, status: "running" }) }, steps[1]] }));
    expect(onRun).toHaveBeenCalledWith(51);
    expect(screen.getByRole("list", { name: "Automatic run steps" })).toHaveTextContent("CheckRunningRenderWaiting");
    emitTauriEvent("batch-state", batch({ status: "completed", finishedAt: "2026-12-10 10:05:00" }));
    expect(screen.getByText("Completed")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Set up…" })).toBeInTheDocument();
  });
});
