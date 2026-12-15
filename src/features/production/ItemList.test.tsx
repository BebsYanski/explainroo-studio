import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import { ItemList } from "./ItemList";
import { renderWithApp } from "../../test/utils";

describe("Preflight items", () => {
  it("send a missing key to Provider keys and a missing isolation to Diagnostics", () => {
    renderWithApp(
      <ItemList
        kind="blocker"
        items={[
          { code: "keyMissing", message: "This project's voice is ElevenLabs. Add your ElevenLabs key in Settings › Provider keys.", action: "providers" },
          { code: "isolationUnsupported", message: "The installed Explainroo cannot be told to ignore its .env key files.", action: "diagnostics" },
        ]}
      />,
    );
    expect(screen.getByRole("link", { name: "Open Provider keys" })).toHaveAttribute("href", "/settings/providers");
    expect(screen.getByRole("link", { name: "Open Diagnostics" })).toHaveAttribute("href", "/diagnostics");
  });
});
