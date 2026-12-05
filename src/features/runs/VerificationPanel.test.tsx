import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import { VerificationPanel } from "./VerificationPanel";

describe("VerificationPanel", () => {
  it("lists checks and orders findings by severity with where they occur", () => {
    render(
      <VerificationPanel
        result={{
          checks: [
            { name: "check", passed: false, detail: "1 error(s)" },
            { name: "media", passed: true, detail: "232.4 s, 1920x1080" },
          ],
          findings: [
            { level: "hint", scene: null, t: null, message: "consider a pause" },
            { level: "error", scene: "data-types", t: 3.25, message: "text overflows the safe area" },
            { level: "warn", scene: "intro", t: 1.5, message: "text close to the edge" },
          ],
        }}
      />,
    );
    const checks = screen.getByRole("list", { name: "Verification checks" });
    expect(within(checks).getByLabelText("failed")).toBeInTheDocument();
    expect(within(checks).getByText("232.4 s, 1920x1080")).toBeInTheDocument();
    const rows = within(screen.getByRole("list", { name: "Findings" })).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("text overflows the safe area"),
      expect.stringContaining("text close to the edge"),
      expect.stringContaining("consider a pause"),
    ]);
    expect(rows[0]).toHaveTextContent("data-types @ 3.25s");
    expect(rows[2]).toHaveTextContent("whole video");
    expect(screen.getByText("1 error")).toBeInTheDocument();
  });

  it("renders nothing without checks or findings", () => {
    const { container } = render(<VerificationPanel result={{ facts: { seconds: 1 } }} />);
    expect(container).toBeEmptyDOMElement();
  });
});
