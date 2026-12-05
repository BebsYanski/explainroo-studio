import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import SettingsPage from "./SettingsPage";
import { invokedCalls, mockInvoke, renderWithApp } from "../../test/utils";

describe("Settings: paid voices", () => {
  it("is blocked by default and asks before allowing", async () => {
    mockInvoke({});
    renderWithApp(<SettingsPage />, { route: "/settings", path: "/settings" });
    const allowed = await screen.findByRole("radio", { name: "Allowed with confirmation" });
    expect(screen.getByRole("radio", { name: "Blocked" })).toHaveAttribute("aria-checked", "true");
    await userEvent.click(allowed);
    expect(screen.getByRole("dialog", { name: "Allow paid voices?" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(invokedCalls("set_setting").filter((c) => (c as { key: string }).key === "allow_paid_voice")).toEqual([]);
    await userEvent.click(allowed);
    await userEvent.click(screen.getByRole("button", { name: "Allow paid voices" }));
    expect(invokedCalls("set_setting")).toContainEqual({ key: "allow_paid_voice", value: "true" });
    expect(await screen.findByText(/asks you to confirm first/)).toBeInTheDocument();
  });

  it("blocks again in one click without a dialog", async () => {
    mockInvoke({ get_settings: () => ({ allow_paid_voice: "true" }) });
    renderWithApp(<SettingsPage />, { route: "/settings", path: "/settings" });
    await userEvent.click(await screen.findByRole("radio", { name: "Blocked" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(invokedCalls("set_setting")).toContainEqual({ key: "allow_paid_voice", value: "false" });
  });
});
