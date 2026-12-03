import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { DiagnosticsCard } from "./DiagnosticsCard";
import { ToastProvider } from "../../components/ui";
import { emitTauriEvent, invokedCalls, makeRun, mockInvoke } from "../../test/utils";
import type { RunRecord } from "../../lib/api";

const tasks = [
  { id: "output", label: "Output test", description: "prints lines" },
  { id: "long", label: "Long task", description: "runs long" },
];

function renderCard(disabled = false) {
  return render(
    <ToastProvider>
      <DiagnosticsCard projectId={7} disabled={disabled} />
    </ToastProvider>,
  );
}

describe("DiagnosticsCard", () => {
  it("starts a task, shows its console, and blocks a second start while it runs", async () => {
    let runs: RunRecord[] = [];
    const running = makeRun({ id: 11, stage: "diagnostic:long", status: "running", exitCode: null, summary: null });
    mockInvoke({
      list_runner_tasks: () => tasks,
      list_runs: () => runs,
      start_run: () => {
        runs = [running];
        return running;
      },
      get_run_output: () => ({ run: running, lines: [], firstSeq: 0, truncated: false, active: true }),
    });
    renderCard();
    expect(await screen.findByText(/No runs yet/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Long task" }));
    expect(invokedCalls("start_run")).toEqual([{ projectId: 7, task: "long" }]);
    expect(await screen.findByRole("region", { name: "Run 11" })).toBeInTheDocument();
    expect(await screen.findByText(/Studio allows one run per project at a time/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Output test" })).toBeDisabled();

    // When the run finishes, the history refreshes and tasks are available again.
    runs = [{ ...running, status: "succeeded", exitCode: 0 }];
    emitTauriEvent("run-state", runs[0]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Output test" })).toBeEnabled());
  });

  it("shows the backend's refusal when the project is busy", async () => {
    mockInvoke({
      list_runner_tasks: () => tasks,
      start_run: () => {
        throw "Run #3 is still active for this project. Wait for it to finish or cancel it.";
      },
    });
    renderCard();
    await userEvent.click(await screen.findByRole("button", { name: "Output test" }));
    expect(await screen.findByText(/Run #3 is still active/)).toBeInTheDocument();
  });

  it("lists recent runs and switches the console when one is chosen", async () => {
    const a = makeRun({ id: 2, stage: "diagnostic:output", status: "succeeded" });
    const b = makeRun({ id: 1, stage: "diagnostic:fail", status: "failed", exitCode: 3 });
    mockInvoke({
      list_runner_tasks: () => tasks,
      list_runs: () => [a, b],
      get_run_output: (args) => ({ run: args!.runId === 2 ? a : b, lines: [], firstSeq: 0, truncated: false, active: false }),
    });
    renderCard();
    expect(await screen.findByRole("region", { name: "Run 2" })).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Recent runs" });
    await userEvent.click(screen.getAllByRole("button", { name: /Failing task/ }).find((el) => list.contains(el))!);
    expect(await screen.findByRole("region", { name: "Run 1" })).toBeInTheDocument();
  });

  it("disables tasks when the project folder is missing", async () => {
    mockInvoke({ list_runner_tasks: () => tasks });
    renderCard(true);
    expect(await screen.findByRole("button", { name: "Output test" })).toBeDisabled();
    expect(screen.getByText(/Unavailable while the project folder is missing/)).toBeInTheDocument();
  });
});
