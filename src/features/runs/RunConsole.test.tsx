import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { RunConsole, lineClass } from "./RunConsole";
import { ToastProvider } from "../../components/ui";
import { emitTauriEvent, invokedCalls, makeRun, mockInvoke } from "../../test/utils";
import type { OutputLine } from "../../lib/api";

const line = (seq: number, text: string, stream: OutputLine["stream"] = "stdout"): OutputLine => ({ seq, stream, text });

function renderConsole(runId = 5) {
  return render(
    <ToastProvider>
      <RunConsole runId={runId} />
    </ToastProvider>,
  );
}

describe("RunConsole", () => {
  it("shows the snapshot, then appends live lines without duplicates", async () => {
    const running = makeRun({ id: 5, status: "running", exitCode: null, finishedAt: null, durationMs: null, summary: null });
    mockInvoke({
      get_run_output: () => ({ run: running, lines: [line(0, "$ cmd", "studio"), line(1, "tick 1")], firstSeq: 0, truncated: false, active: true }),
    });
    renderConsole();
    const log = await screen.findByRole("log", { name: "Run output" });
    await within(log).findByText("tick 1");
    emitTauriEvent("run-output", { runId: 5, lines: [line(1, "tick 1"), line(2, "tick 2"), line(3, "warn", "stderr")] });
    emitTauriEvent("run-output", { runId: 99, lines: [line(4, "other run")] });
    expect(within(log).getAllByText("tick 1")).toHaveLength(1);
    expect(within(log).getByText("tick 2")).toBeInTheDocument();
    expect(within(log).getByText("warn")).toHaveAttribute("data-stream", "stderr");
    expect(within(log).queryByText("other run")).not.toBeInTheDocument();
    expect(screen.getByText("Running")).toBeInTheDocument();
  });

  it("keeps lines that arrive while the snapshot is loading", async () => {
    let resolve!: (v: unknown) => void;
    const running = makeRun({ id: 5, status: "running", exitCode: null });
    mockInvoke({ get_run_output: () => new Promise((r) => (resolve = r)) });
    renderConsole();
    await waitFor(() => expect(invokedCalls("get_run_output")).toHaveLength(1));
    emitTauriEvent("run-output", { runId: 5, lines: [line(2, "early 2"), line(3, "early 3")] });
    resolve({ run: running, lines: [line(0, "a"), line(1, "b"), line(2, "early 2")], firstSeq: 0, truncated: false, active: true });
    const log = await screen.findByRole("log");
    await within(log).findByText("early 3");
    expect(within(log).getAllByText("early 2")).toHaveLength(1);
  });

  it("cancels on request and reflects the final state from events", async () => {
    const running = makeRun({ id: 5, stage: "diagnostic:long", status: "running", exitCode: null, summary: null });
    mockInvoke({
      get_run_output: () => ({ run: running, lines: [], firstSeq: 0, truncated: false, active: true }),
      cancel_run: () => ({ ...running, cancelRequested: true }),
    });
    renderConsole();
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(invokedCalls("cancel_run")).toEqual([{ runId: 5 }]);
    expect(screen.getByRole("button", { name: /Cancelling/ })).toBeDisabled();

    emitTauriEvent("run-state", { ...running, status: "cancelled", exitCode: null, summary: "Cancelled after 4.0 s (stopped by signal 2)." });
    expect(await screen.findByText("Cancelled")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Cancel/ })).not.toBeInTheDocument();
    expect(screen.getByText(/Cancelled after 4.0 s/)).toBeInTheDocument();
  });

  it("shows exit code, duration and summary for a finished run, and a truncation note", async () => {
    mockInvoke({
      get_run_output: () => ({
        run: makeRun({ id: 5, stage: "diagnostic:fail", status: "failed", exitCode: 3, durationMs: 412, summary: "Failed after 0.4 s (exit code 3)." }),
        lines: [line(10, "error: simulated failure", "stderr")],
        firstSeq: 10,
        truncated: true,
        active: false,
      }),
    });
    renderConsole();
    expect(await screen.findByText("Failing task")).toBeInTheDocument();
    expect(screen.getByText("Failed")).toBeInTheDocument();
    expect(screen.getByText("exit code 3")).toBeInTheDocument();
    expect(screen.getByText("412 ms")).toBeInTheDocument();
    expect(screen.getByText(/earlier output is not shown/)).toBeInTheDocument();
  });

  it("reports a run that cannot be loaded", async () => {
    mockInvoke({
      get_run_output: () => {
        throw "run not found";
      },
    });
    renderConsole();
    expect(await screen.findByText("run not found")).toBeInTheDocument();
  });

  it("saves a finished run's log and shows its verification", async () => {
    const userEvent = (await import("@testing-library/user-event")).default;
    mockInvoke({
      get_run_output: () => ({
        run: makeRun({
          id: 5,
          stage: "stage:estimate",
          result: { checks: [{ name: "estimate", passed: true, detail: "284.5 s" }], findings: [], facts: null },
        }),
        lines: [line(0, "{}")],
        firstSeq: 0,
        truncated: false,
        active: false,
      }),
      save_run_log: () => "/home/u/run-5.log",
    });
    renderConsole();
    expect(await screen.findByRole("list", { name: "Verification checks" })).toHaveTextContent("284.5 s");
    await userEvent.click(screen.getByRole("button", { name: /Save log/ }));
    expect(invokedCalls("save_run_log")).toEqual([{ runId: 5 }]);
    expect(await screen.findByText("Log saved to /home/u/run-5.log")).toBeInTheDocument();
  });

  it("does not offer saving while the run is still writing its log", async () => {
    mockInvoke({
      get_run_output: () => ({ run: makeRun({ id: 5, status: "running", exitCode: null }), lines: [], firstSeq: 0, truncated: false, active: true }),
    });
    renderConsole();
    expect(await screen.findByRole("button", { name: /Save log/ })).toBeDisabled();
  });

  it("colours by meaning: Explainroo progress on stderr is not a warning", () => {
    expect(lineClass(line(0, "voice: scene 2/6", "stderr"))).toBe("text-fg/85");
    expect(lineClass(line(0, "error: script.md is missing", "stderr"))).toBe("text-danger");
    expect(lineClass(line(0, "Warning: slow machine", "stdout"))).toBe("text-warning");
    expect(lineClass(line(0, "✗ media: no file", "studio"))).toBe("text-info");
  });
});
