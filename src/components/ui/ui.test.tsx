import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Button, ConfirmDialog, EmptyState, ErrorState, Segmented, Tabs } from ".";

describe("Button", () => {
  it("is disabled and busy while loading", async () => {
    const onClick = vi.fn();
    render(
      <Button loading onClick={onClick}>
        Save
      </Button>,
    );
    const b = screen.getByRole("button", { name: "Save" });
    expect(b).toBeDisabled();
    expect(b).toHaveAttribute("aria-busy", "true");
    await userEvent.click(b);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("defaults to type=button so it never submits forms by accident", () => {
    render(<Button>Go</Button>);
    expect(screen.getByRole("button", { name: "Go" })).toHaveAttribute("type", "button");
  });
});

function DialogHarness({ onConfirm = () => {} }: { onConfirm?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>open</button>
      <ConfirmDialog
        open={open}
        title="Remove it?"
        description="Nothing on disk changes."
        confirmLabel="Remove"
        onConfirm={() => {
          onConfirm();
          setOpen(false);
        }}
        onCancel={() => setOpen(false)}
      />
    </>
  );
}

describe("ConfirmDialog", () => {
  it("is a labelled modal that focuses Cancel and closes on Escape, returning focus", async () => {
    render(<DialogHarness />);
    const opener = screen.getByRole("button", { name: "open" });
    await userEvent.click(opener);
    const dialog = screen.getByRole("dialog", { name: "Remove it?" });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(dialog).toHaveAccessibleDescription("Nothing on disk changes.");
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it("traps Tab inside the dialog", async () => {
    render(<DialogHarness />);
    await userEvent.click(screen.getByRole("button", { name: "open" }));
    // Close (x), Cancel, Remove: tabbing from the last wraps to the first.
    screen.getByRole("button", { name: "Remove" }).focus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(screen.getByRole("button", { name: "Remove" })).toHaveFocus();
  });

  it("runs the action only on confirm", async () => {
    const onConfirm = vi.fn();
    render(<DialogHarness onConfirm={onConfirm} />);
    await userEvent.click(screen.getByRole("button", { name: "open" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(onConfirm).toHaveBeenCalledOnce();
  });
});

describe("Tabs and Segmented", () => {
  it("moves between tabs with arrow keys", async () => {
    function T() {
      const [v, setV] = useState<"a" | "b">("a");
      return <Tabs idPrefix="t" label="Views" value={v} onChange={setV} items={[{ id: "a", label: "A" }, { id: "b", label: "B" }]} />;
    }
    render(<T />);
    screen.getByRole("tab", { name: "A" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "B" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tab", { name: "B" })).toHaveFocus();
  });

  it("exposes segmented choices as radios", async () => {
    const onChange = vi.fn();
    render(<Segmented label="Mode" value="x" onChange={onChange} options={[{ id: "x", label: "X" }, { id: "y", label: "Y" }]} />);
    expect(screen.getByRole("radio", { name: "X" })).toHaveAttribute("aria-checked", "true");
    await userEvent.click(screen.getByRole("radio", { name: "Y" }));
    expect(onChange).toHaveBeenCalledWith("y");
  });
});

describe("states", () => {
  it("error state is an alert with an optional retry", async () => {
    const onRetry = vi.fn();
    render(<ErrorState message="disk unavailable" onRetry={onRetry} />);
    expect(screen.getByRole("alert")).toHaveTextContent("disk unavailable");
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(onRetry).toHaveBeenCalled();
  });

  it("empty state shows its title, description and actions", () => {
    render(<EmptyState title="Nothing here" description="Add something" actions={<button>Add</button>} />);
    expect(screen.getByRole("heading", { name: "Nothing here" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add" })).toBeInTheDocument();
  });
});
