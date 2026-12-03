import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider, useTheme } from "./theme";
import { invokedCalls, mockInvoke } from "../test/utils";

function Probe() {
  const { theme, setTheme } = useTheme();
  return (
    <>
      <span>theme:{theme}</span>
      <button onClick={() => setTheme("light")}>light</button>
    </>
  );
}

describe("theme", () => {
  it("defaults to dark", () => {
    mockInvoke({});
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    );
    expect(screen.getByText("theme:dark")).toBeInTheDocument();
    expect(document.documentElement).toHaveClass("dark");
  });

  it("persists a change to the database and the startup cache", async () => {
    mockInvoke({});
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    );
    await userEvent.click(screen.getByRole("button", { name: "light" }));
    expect(document.documentElement).not.toHaveClass("dark");
    expect(invokedCalls("set_setting")).toContainEqual({ key: "theme", value: "light" });
    expect(localStorage.getItem("studio.pref.theme")).toBe("light");
  });

  it("applies the theme stored in the database", async () => {
    mockInvoke({ get_settings: () => ({ theme: "light" }) });
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    );
    await waitFor(() => expect(screen.getByText("theme:light")).toBeInTheDocument());
  });
});
