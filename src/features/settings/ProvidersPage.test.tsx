import { describe, expect, it } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ProvidersPage, { keyStatus, voiceSetting } from "./ProvidersPage";
import { invokedCalls, mockInvoke, renderWithApp } from "../../test/utils";
import type { KeyReply, KeyRow, ProviderService, ProvidersView } from "../../lib/api";

const KEY = "sk-canary-0123456789abcdef";

const service = (over: Partial<ProviderService>): ProviderService => ({
  id: "x",
  name: "X",
  about: null,
  free: false,
  status: "available",
  uses: [{ step: "voice", cost: "Paid per character.", dataLeaves: "The narration text goes to X." }],
  env: ["X_API_KEY"],
  login: null,
  url: null,
  explainrooHasKey: false,
  storable: false,
  ...over,
});

function view(over: Partial<ProvidersView> = {}, keys: KeyRow[] = []): ProvidersView {
  return {
    store: { available: true, message: null },
    catalogue: {
      steps: [],
      skipped: 0,
      services: [
        service({ id: "kokoro", name: "Kokoro", free: true, env: [], explainrooHasKey: null }),
        service({ id: "elevenlabs", name: "ElevenLabs", env: ["ELEVENLABS_API_KEY"], storable: true, explainrooHasKey: true }),
        service({ id: "cartesia", name: "Cartesia", env: ["CARTESIA_API_KEY"], storable: true }),
        service({ id: "openrouter", name: "OpenRouter", env: ["OPENROUTER_API_KEY"], uses: [{ step: "images", cost: null, dataLeaves: null }, { step: "clips", cost: null, dataLeaves: null }] }),
        service({ id: "youtube", name: "YouTube", free: false, login: "oauth", env: ["YOUTUBE_CLIENT_ID"] }),
      ],
    },
    catalogueError: null,
    keys: keys.length
      ? keys
      : [
          { env: "ELEVENLABS_API_KEY", providerId: "elevenlabs", state: "notSet" },
          { env: "CARTESIA_API_KEY", providerId: "cartesia", state: "notSet" },
        ],
    keysError: null,
    ...over,
  };
}

const card = (name: string) => screen.getByRole("heading", { name }).closest("section, div[class*='rounded']") as HTMLElement;

describe("Provider keys", () => {
  it("lists the keys Studio can keep, notes Explainroo's own key, and sends other services to the terminal", async () => {
    mockInvoke({ get_providers: () => view() });
    renderWithApp(<ProvidersPage />);
    expect(await screen.findByText("ElevenLabs")).toBeInTheDocument();
    expect(screen.getByText("Cartesia")).toBeInTheDocument();
    expect(screen.getAllByText("Not set")).toHaveLength(2);
    expect(screen.getByText(/Explainroo also has its own ElevenLabs key/)).toBeInTheDocument();
    expect(screen.getByText("explainroo connect openrouter")).toBeInTheDocument();
    expect(screen.getByText("explainroo connect youtube (browser sign-in)")).toBeInTheDocument();
    expect(screen.queryByText("Kokoro")).not.toBeInTheDocument();
    expect(screen.getByText(/Saving a key never spends money/)).toBeInTheDocument();
  });

  it("checks and saves a key, never shows it again, and clears it from the form", async () => {
    let saved = false;
    mockInvoke({
      get_providers: () =>
        saved
          ? view({}, [
              { env: "ELEVENLABS_API_KEY", providerId: "elevenlabs", state: "saved", meta: { providerId: "elevenlabs", savedAt: "2026-12-15 10:00:00", checkedAt: "2026-12-15 10:00:00", checkResult: "ok" } },
              { env: "CARTESIA_API_KEY", providerId: "cartesia", state: "notSet" },
            ])
          : view(),
      save_provider_key: (): KeyReply => {
        saved = true;
        return { outcome: "saved", message: "ElevenLabs accepted the key (3 voices available). It is saved in your key store.", saved: { replaced: false, warning: null } };
      },
    });
    const { container } = renderWithApp(<ProvidersPage />);
    const add = await screen.findAllByRole("button", { name: "Add key" });
    await userEvent.click(add[0]);
    const dialog = screen.getByRole("dialog", { name: "Add ElevenLabs key" });
    const input = within(dialog).getByLabelText("ElevenLabs API key");
    expect(input).toHaveAttribute("type", "password");
    expect(input).toHaveAttribute("autocomplete", "off");
    await userEvent.type(input, KEY);
    await userEvent.click(within(dialog).getByRole("button", { name: "Check and save" }));
    expect(invokedCalls("save_provider_key")).toEqual([{ providerId: "elevenlabs", key: KEY, saveUntested: false }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Saved and checked")).toBeInTheDocument();
    expect(container.innerHTML).not.toContain(KEY);
    expect(document.body.innerHTML).not.toContain(KEY);
  });

  it("a refused key is not saved and is cleared; an unreachable provider offers saving without a check", async () => {
    let calls = 0;
    mockInvoke({
      get_providers: () => view(),
      save_provider_key: (args: unknown): KeyReply => {
        calls++;
        const { saveUntested } = args as { saveUntested: boolean };
        if (calls === 1) return { outcome: "refused", message: "ElevenLabs refused the key: rejected. Nothing was saved.", saved: null };
        if (!saveUntested) return { outcome: "unreachable", message: "ElevenLabs could not be reached. Nothing was saved.", saved: null };
        return { outcome: "saved", message: "saved without a check", saved: { replaced: false, warning: null } };
      },
    });
    renderWithApp(<ProvidersPage />);
    await userEvent.click((await screen.findAllByRole("button", { name: "Add key" }))[0]);
    const dialog = screen.getByRole("dialog");
    const input = within(dialog).getByLabelText("ElevenLabs API key");
    await userEvent.type(input, KEY);
    await userEvent.click(within(dialog).getByRole("button", { name: "Check and save" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("refused the key");
    expect(input).toHaveValue("");
    expect(within(dialog).queryByRole("button", { name: "Save without checking" })).not.toBeInTheDocument();

    await userEvent.type(input, KEY);
    await userEvent.click(within(dialog).getByRole("button", { name: "Check and save" }));
    expect(await within(dialog).findByText(/could not be reached/)).toBeInTheDocument();
    expect(input).toHaveValue(KEY);
    await userEvent.click(within(dialog).getByRole("button", { name: "Save without checking" }));
    expect(invokedCalls("save_provider_key").slice(-1)[0]).toEqual({ providerId: "elevenlabs", key: KEY, saveUntested: true });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("without a key store nothing can be added, and the reason is shown", async () => {
    mockInvoke({
      get_providers: () => view({ store: { available: false, message: "No secure key store is available on this computer." }, keys: [] }),
    });
    renderWithApp(<ProvidersPage />);
    expect(await screen.findByText("No key can be saved right now")).toBeInTheDocument();
    expect(screen.getByText(/No secure key store is available/)).toBeInTheDocument();
    for (const b of screen.getAllByRole("button", { name: "Add key" })) expect(b).toBeDisabled();
  });

  it("removing asks first and only then removes", async () => {
    mockInvoke({
      get_providers: () =>
        view({}, [
          { env: "ELEVENLABS_API_KEY", providerId: "elevenlabs", state: "savedNoRecord" },
          { env: "CARTESIA_API_KEY", providerId: "cartesia", state: "notSet" },
        ]),
      remove_provider_key: () => null,
    });
    renderWithApp(<ProvidersPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Remove" }));
    const confirm = screen.getByRole("dialog", { name: "Remove the ElevenLabs key?" });
    expect(confirm).toHaveTextContent("Explainroo's own key file is not touched");
    await userEvent.click(within(confirm).getByRole("button", { name: "Cancel" }));
    expect(invokedCalls("remove_provider_key")).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove key" }));
    expect(invokedCalls("remove_provider_key")).toEqual([{ providerId: "elevenlabs" }]);
  });

  it("an unusable Explainroo is explained and kept keys are still shown", async () => {
    mockInvoke({
      get_providers: () =>
        view({ catalogue: null, catalogueError: "This Explainroo version did not list its services." }, [
          { env: "ELEVENLABS_API_KEY", providerId: "elevenlabs", state: "savedNoRecord" },
        ]),
    });
    renderWithApp(<ProvidersPage />);
    expect(await screen.findByText("Explainroo's services could not be listed")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open Diagnostics" })).toBeInTheDocument();
    expect(screen.getByText("elevenlabs")).toBeInTheDocument();
    expect(card("elevenlabs")).toHaveTextContent("ELEVENLABS_API_KEY");
  });

  it("describes each state without any key value", () => {
    expect(keyStatus(undefined).label).toBe("Not set");
    expect(keyStatus({ env: "E", providerId: "p", state: "savedNoRecord" }).tone).toBe("warning");
    const meta = { providerId: "p", savedAt: "t1", checkedAt: "t2", checkResult: "refused" as const };
    expect(keyStatus({ env: "E", providerId: "p", state: "saved", meta }).label).toBe("Refused");
    expect(keyStatus({ env: "E", providerId: "p", state: "saved", meta: { ...meta, checkResult: "untested", checkedAt: null } }).label).toBe("Saved, not checked");
  });
});

describe("Voices", () => {
  it("lists the voices a saved key may use and copies a ready setting, nothing more", async () => {
    mockInvoke({
      get_providers: () =>
        view({}, [
          { env: "ELEVENLABS_API_KEY", providerId: "elevenlabs", state: "saved", meta: { providerId: "elevenlabs", savedAt: "t", checkedAt: "t", checkResult: "ok" } },
          { env: "CARTESIA_API_KEY", providerId: "cartesia", state: "notSet" },
        ]),
      list_provider_voices: () => [
        { name: "Rachel", id: "21m00Tcm4TlvDq8ikWAM", labels: ["accent: american"] },
        { name: "Adam", id: "pNInz6obpgDQGcFmaJgB", labels: [] },
      ],
    });
    renderWithApp(<ProvidersPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Voices" }));
    const dialog = screen.getByRole("dialog", { name: "ElevenLabs voices" });
    expect(await within(dialog).findByText("Rachel")).toBeInTheDocument();
    expect(within(dialog).getByText("21m00Tcm4TlvDq8ikWAM")).toBeInTheDocument();
    expect(invokedCalls("list_provider_voices")).toEqual([{ providerId: "elevenlabs" }]);
    expect(within(dialog).getByRole("button", { name: "Copy the voice setting for Adam" })).toBeInTheDocument();
  });

  it("builds the exact video.json setting", () => {
    expect(voiceSetting("elevenlabs", "abc")).toBe('"voice": { "provider": "elevenlabs", "id": "abc" }');
  });
});
