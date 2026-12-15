# Phase F design proposal: providers and credentials

Status: **proposal for owner review** (2026-12-15). No provider code is written until it is approved.

## 0. Summary

**The finding that shapes everything: Explainroo already talks to the providers.** Explainroo 0.5 has its own connectors (`src/connectors/`):

- voice: ElevenLabs, Cartesia
- images and AI clips: OpenRouter
- posting: Blotato, YouTube, Buffer

For every paid request it also applies its own buying rules (`src/history.js`):

- an exclusive job claim, so two commands cannot both buy;
- an outcome per job: `refused`, `failed` or `lost`;
- never re-sending a paid request after a timeout;
- recording each job's cost in the project's `history/`.

Studio already reads that record for spend (M5.1).

The one weak point is where the keys live. Explainroo keeps them as plain text in `~/.config/explainroo/.env` (or a project's `.env`). But it reads the **environment first**.

**Proposal.** Studio does not build a second set of provider clients. Phase F gives Studio:

1. **A credential vault in the OS keychain** (Secret Service, Windows Credential Manager, macOS Keychain). Keys are never in plaintext files, SQLite, logs or the webview.
2. **A provider catalogue** read from `explainroo services --json`, so Studio always matches the installed Explainroo version.
3. **Key injection:** when a stage needs a provider, Studio passes that provider's key to that one Explainroo process as an environment variable, and to nothing else.
4. **Cost and usage reporting** from Explainroo's own history, plus each provider's quota where a free endpoint gives it.

Studio-native provider code (Studio calling an AI API itself) is deferred until a Studio feature needs a capability that Explainroo lacks; the likely first case is help with writing scripts. That feature would be proposed separately.

**Recommended first provider:** ElevenLabs voice, through the existing Voice stage. Section 4 explains why.

---

## 1. Architecture

```mermaid
flowchart LR
  subgraph Webview["Webview (React, CSP-restricted)"]
    UI["Settings › Providers<br/>Stage panels"]
  end
  subgraph Rust["Studio backend (Rust)"]
    CMD["commands/providers.rs"]
    CAT["services/providers<br/>catalogue + status"]
    VAULT["services/credentials<br/>CredentialStore"]
    RUN["runner<br/>(env per run)"]
    RED["redaction<br/>(patterns + exact secrets)"]
    DB[("SQLite<br/>metadata only")]
  end
  subgraph OS["Operating system"]
    KC[("Keychain<br/>Secret Service / Credential Manager / Keychain")]
  end
  subgraph ER["Explainroo (unchanged)"]
    CLI["explainroo CLI<br/>connectors, buying rules, history/"]
  end
  API[("Provider APIs<br/>ElevenLabs, Cartesia, OpenRouter…")]

  UI -- "IPC: names, states, never secret values" --> CMD
  UI -. "a key once, on Save" .-> CMD
  CMD --> CAT
  CMD --> VAULT
  VAULT <--> KC
  CAT -- "services --json, voices --json" --> RUN
  VAULT -- "key for one run" --> RUN
  RUN -- "argv + env (one key)" --> CLI
  CLI --> API
  RUN -- "output" --> RED --> UI
  CMD --> DB
```

**New modules** (small, following the existing layout):

| Module | Job | Size estimate |
|---|---|---|
| `services/credentials.rs` | `CredentialStore` trait: get, set and delete by variable name. Implemented by the OS keychain (`keyring` crate) and by an in-memory store for tests. | ~200 lines |
| `services/providers.rs` | Parses `explainroo services --json` into a catalogue (id, steps, free, variable names, cost and data notes). Status per provider: configured, tested, and whether Explainroo's own key file also has a key. | ~250 lines |
| `commands/providers.rs` | `list_providers`, `save_credential`, `test_credential`, `remove_credential`. | ~150 lines |
| Migration 7 | Table `credentials_meta (env_name, provider_id, saved_at, last_test_at, last_test_result)`. Metadata only, never a secret or any part of one. | small |
| Runner change | `RunSpec` gains `secret_env`: injected like `env`, but never stored, displayed or logged; its values are added to exact-value redaction for that run. | small |

**Deliberately not built now:**

- a generic provider trait hierarchy;
- per-category adapter interfaces (text, image, audio, speech, video);
- an HTTP client layer;
- retries and rate-limit handling in Studio.

Explainroo already does all of these for every service it supports. Building them in Studio would duplicate it, drift from it, and allow two different behaviours to buy the same thing.

**Text, image, audio, speech and video.** These are modelled as Explainroo's *steps*: `voice`, `timing`, `images`, `clips`, `music`, `sharing`, `posting`.

- A new provider that Explainroo adds appears in Studio's catalogue automatically.
- It works for key injection without new Studio code.
- It gets a key test as soon as there is a free Explainroo command that uses its key (section 5).

**Video generation** is the `clips` step (OpenRouter today).

**Text (LLM)** has no Explainroo step. If a Studio-native feature needs it later, the minimal interface would be:

```rust
// Only when a Studio feature needs a provider Explainroo does not wrap. Not part of F.1–F.3.
trait TextProvider {
    fn id(&self) -> &str;
    async fn test(&self, key: &Secret) -> Result<(), ProviderError>;      // free call
    async fn complete(&self, key: &Secret, req: TextRequest) -> Result<TextReply, ProviderError>;
}
```

It would sit behind the same vault, consent and redaction, and it is introduced with its first real use, not before.

---

## 2. OS-native credential storage

**Library:** the [`keyring`](https://crates.io/crates/keyring) crate, version 3, which has a backend per platform.

| Platform | Backend | What protects the key | Notes |
|---|---|---|---|
| Linux | Secret Service over D-Bus: GNOME Keyring, KWallet (5.97+) or KeePassXC (`sync-secret-service`, pure-Rust crypto) | The user's login keyring, encrypted at rest and unlocked at login | Running on this machine (`gnome-keyring-daemon` owns `org.freedesktop.secrets`). The kernel keyutils backend is **not** used: it does not survive a reboot. |
| Windows | Credential Manager, a generic credential (`windows-native`) | DPAPI, per user | Blob limit is 2.5 KB, which is plenty for API keys and OAuth refresh tokens. |
| macOS | Login keychain, a generic password (`apple-native`) | Keychain access control list (ACL) | **Unsigned builds:** after an update, macOS may ask again for access, because the ACL is tied to the code signature. Signing (Phase I) removes this. |

**Entries:**

- service = `com.yan.explainroostudio` (the app identifier);
- account = the variable name Explainroo reads, for example `ELEVENLABS_API_KEY`.

One entry per variable. OAuth services (YouTube, Buffer) have several variables and will use one entry each; they come later.

**When no secure store is available** (Linux without a Secret Service daemon, such as a headless or minimal desktop):

- Studio says so: "No secure key store is available. Studio will not save keys in plain text."
- It shows how to install or unlock a keyring.
- It points out that Explainroo's own key file still works for runs; Studio then just reports that the key comes from Explainroo's settings file.

**No plaintext fallback.**

| Option | Verdict |
|---|---|
| A. Keychain only; refuse to store otherwise | **Recommended.** Simple, honest, meets your rule. |
| B. Encrypted file, key derived from a master password | Possible later. Adds a password prompt, key-derivation tuning and recovery questions; justified only if users without a keyring appear. |
| C. Plaintext file with a warning | Rejected. It breaks the credential rule. |

A **locked keyring** (for example after a screen lock with some daemons) makes the daemon show its own unlock prompt. If the user cancels, Studio shows "The key store is locked; unlock it and try again." It never treats this as "no key".

---

## 3. Provider comparison for Explainroo's actual workflow

All of these are already supported by Explainroo 0.5; Studio would add no new vendor code. Prices are **not** quoted here. They change, and Studio will show only dated prices from a reliable source (section 6). The cost models are taken from Explainroo's `services.json`.

| Step | Provider | What it adds to the workflow | Cost model | Studio work needed | Risk |
|---|---|---|---|---|---|
| Voice | **ElevenLabs** | Much more natural narration, voice cloning, and **German** (Kokoro can't do German). Voice is part of every video. | Per character, on the user's ElevenLabs plan (monthly character quota) | Small. The Voice stage, cost gate and spend display already exist; adds key storage, injection, key test and a voice picker. | Low. Paid speech is cached in `history/`, so re-runs don't re-buy. |
| Voice | Cartesia | Similar to ElevenLabs; fast; also German | Per character | Same as ElevenLabs once ElevenLabs works | Low |
| Images | OpenRouter | Generated illustrations (`explainroo image`). The same key also does clips. | Per image; the real price comes with each answer. Explainroo's own estimates are about $0.07–0.13 per image (`src/images.js`). | Medium. Studio has no Images action yet; needs prompt input, model choice and per-image consent. | Medium: open-ended spend, so it needs a budget UI. |
| Clips | OpenRouter | Short AI video clips (`explainroo clip`) | Per second; `--dry-run` gives today's price, and there is a `clipBudget` per project | Medium-large. Long-running jobs (`--resume`) and budget display. | Higher: the most expensive feature. |
| Posting | YouTube, Buffer | Publishing | Free tiers (OAuth) | Large. Browser sign-in flow (OAuth callback). Separate design. | Medium (account access) |
| Posting | Blotato | Multi-network posting | Paid plan ($29/month Starter on 2026-11-07, per `services.json`) | Small (a key), but it publishes publicly | Publishing is irreversible; it needs its own consent design. |
| Text (LLM) | Anthropic, OpenAI, Google (direct or via OpenRouter) | Not in Explainroo. Scripts are written by the user's coding agent. Possible Studio features: script review, scene suggestions. | Per token | New Studio-native adapter (section 1) | Scope creep; product decision first. |

---

## 4. Recommendation: ElevenLabs first (Cartesia right after)

**Why ElevenLabs:**

1. **Value on every video.** Narration quality is the most visible quality gap: your projects use the free Kokoro `af_heart` voice. ElevenLabs is also the route to German narration.
2. **Smallest new surface.** The Voice stage, Studio's cost gate (paid voices blocked unless opted in, then confirmed per stage), spend from `history --json`, verification, and automatic mode's halt-on-failure all exist and are tested. F.2 adds only the key, its injection and its test.
3. **Free key test and voice list.** `explainroo voices --provider elevenlabs --json` lists the voices the key can use. It is a free call and uses Explainroo's own connector. Studio uses it both to test the key and to fill a voice picker, with no Studio HTTP code.
4. **Explainroo's protections apply unchanged.** It caches each bought sentence and never re-buys it, and it never re-sends a request after a timeout.
5. **Quota is visible.** ElevenLabs plans are a monthly character quota. A free subscription endpoint can show "characters used / left this month", which is more honest than an estimated dollar figure. The exact endpoint will be confirmed at implementation.

**Cartesia** has the same shape (a voice list via `voices --provider cartesia`) and costs little extra once ElevenLabs works. **OpenRouter** comes after: images and clips need new Studio actions, budgets and per-request consent, which deserve their own small design.

---

## 5. Credential lifecycle, boundaries and errors

```mermaid
sequenceDiagram
  actor U as Owner
  participant W as Webview
  participant R as Studio (Rust)
  participant K as Keychain
  participant E as explainroo (child)
  U->>W: paste key, Save
  W->>R: save_credential(provider, key)  (only time a key crosses IPC)
  W->>W: clear the field (key not kept in state)
  R->>E: voices --provider elevenlabs --json  [env: ELEVENLABS_API_KEY]
  E-->>R: voice list / refusal (output redacted)
  alt test passed
    R->>K: set(com.yan.explainroostudio, ELEVENLABS_API_KEY)
    R->>R: credentials_meta: saved_at, last test ok
    R-->>W: {configured: true, tested: ok}
  else refused (401)
    R-->>W: "ElevenLabs refused the key. Nothing was saved."
  else no answer
    R-->>W: "Could not reach ElevenLabs." [Save untested] [Cancel]
  end
```

**Lifecycle:**

| Action | What happens |
|---|---|
| **Add** | Paste the key, then a free test. The key is saved only if the test passes. If the provider can't be reached, Studio offers "Save untested", clearly marked as untested. |
| **Replace (rotate)** | Same as Add. The old key stays until the new one passes its test. |
| **Test again** | Uses the stored key. Records the time and result. |
| **Remove** | Confirmation dialog, then the key is deleted from the keychain and its metadata row removed. Explainroo's own key file is never touched. |
| **Use** | The key is read from the keychain at run start, for that run only. It is not cached in memory between runs. |

**Explainroo's own keys.** `explainroo connect <id> --json` without a terminal reports `connected` (whether Explainroo can find a key) and saves nothing. Studio uses it to show "Explainroo also has its own key for this service (in its settings file)".

**Precedence.** For runs Studio starts, Studio's key wins, because Explainroo reads the environment first. The UI states this. Studio never reads, imports or edits Explainroo's `.env`.

**Security boundaries:**

| Boundary | Rule |
|---|---|
| Webview | Sends a key once, on Save; never receives a key back (only names, states and times). The field is a password input, cleared right after submit. The CSP already confines the page. |
| IPC responses and errors | Never contain a key; tests assert this. |
| SQLite | Metadata only. |
| Logs, console, saved logs | Pattern redaction (exists), **plus exact-value redaction** of every key injected into that run (new; the same idea as Explainroo's `rememberSecret`). |
| argv | A key never goes on a command line. Environment only. |
| Child processes | Only the keys that run needs (least privilege). The cost assessment names the providers, and the catalogue maps each provider to its variables. |
| Projects and Explainroo | Never written. No `.env` is created. |
| Diagnostics and exports | Show "configured: yes/no" only. |
| Residual risk | A process's environment is readable by other processes of the same OS user (for example `/proc/<pid>/environ`). That is the same trust level as the user's own files and the keychain session, and better than a plaintext `.env`. Documented, not mitigated further. |

**Errors (shown in plain language, never with the key):**

| Situation | Message and next step |
|---|---|
| No secure store | See section 2. |
| Keyring locked or access denied | "Unlock your key store and try again." Not treated as "no key". |
| Key missing at stage start | Preflight blocks: "This project's voice is ElevenLabs. Add your ElevenLabs key in Settings › Providers." The same check runs in automatic mode's whole-batch preflight. |
| Key refused (401/403) | "ElevenLabs refused the key. Replace it in Settings › Providers." The status changes to *refused*. |
| Quota exhausted or payment needed (402/429) | Shown from Explainroo's message. The stage fails as *refused* (nothing was bought). |
| Paid job `failed` or `lost` | Explainroo stops and asks for `--new`. Studio never adds `--new` on its own; the stage panel explains that a retry may cost money again and needs an explicit decision. This matches the existing no-automatic-retry rule. |

---

## 6. Pricing and usage tracking

**Principles:**

- Never invent prices.
- Prefer what the provider or Explainroo reports.
- Date every price shown.

**Phased plan:**

1. **Actual spend (exists, extended).** Explainroo's history `spend` block gives `usd`, `attempts`, `unknown_price`, `may_have_cost_usd`, and `characters` per provider for per-character voices. Studio already reads it per project. F.3 adds:
   - spend across all projects, by provider and by month, on the dashboard;
   - per-run spend: the change in spend between a run's start and end.
2. **Quota where the provider offers it.** ElevenLabs: characters used and left this cycle, from a free call made on demand on the Providers page. This is the most useful "cost" for subscription plans.
3. **Estimates before a run, only when reliable.** For voice: the characters still to synthesise (Explainroo knows which sentences are cached) times a dated price that the owner confirms, entered in Settings. Without one, Studio shows "estimate unavailable", never a guess. For clips, `explainroo clip --dry-run` gives today's price.
4. **Budgets (later).** A per-project or monthly limit that blocks a stage before it starts. Explainroo's `clipBudget` is the model.

---

## 7. Testing strategy

| Layer | Tests |
|---|---|
| Vault | Contract tests that every `CredentialStore` must pass: set, get, replace, delete, missing, and a locked store as an error. They run on the in-memory store everywhere. **Real-backend round trip:** on Windows and macOS in CI (Credential Manager and login keychain work on GitHub runners); on Linux in CI inside `dbus-run-session` with a throwaway `gnome-keyring-daemon --unlock`; locally against the real keyring under a test-only service name that the test cleans up. |
| Redaction | A canary key (`sk-canary-…`) is stored, injected and printed by a fake Explainroo. Then: the key never appears in run output, the log file, `runs` rows, IPC responses, error messages or diagnostics; and the whole Studio data folder plus the scratch project are searched byte for byte for the canary afterwards. |
| Injection | A fake Explainroo reports which variables it received (names only), proving that only the needed key is passed and only to the run that needs it. |
| Catalogue | Parse a fixture of `explainroo services --json` (copied from 0.5) and the real installed Explainroo (read-only); unknown fields ignored, missing fields an error. |
| Key test outcomes | The fake Explainroo returns a voice list, a 401-style refusal, or no answer. Studio's save rules are checked for each (saved, not saved, "Save untested"). |
| UI | Component tests for the Providers page: states, the key never rendered back, the field cleared after save, the remove confirmation. |
| E2E (release build, Linux) | Runs inside a private D-Bus session with its own keyring daemon, so the owner's real keyring is never touched. Covers: add a key (fake Explainroo), status shown, a Voice stage with a paid voice blocked without a key and running with it, the canary search, and key removal. |
| Real provider | **Only with your explicit approval:** one ElevenLabs test on an `explainroo init` scratch project with a one-sentence script, on your key. Never a real episode, never automatic. |

**Network:** no test reaches a real provider, except that single approved manual test.

---

## 8. Interaction with production orchestration

```mermaid
flowchart TD
  A["Start Voice (guided) or a batch (automatic)"] --> B{"Cost assessment<br/>(video.json voice provider)"}
  B -- free voice --> R["Run explainroo voice<br/>(no keys in env)"]
  B -- "paid: elevenlabs" --> C{"Key in vault?"}
  C -- no --> X["Preflight blocks:<br/>Add key in Settings › Providers"]
  C -- yes --> D{"Paid voices opted in<br/>+ confirmed for this stage?"}
  D -- no --> Y["Blocked by existing cost gate"]
  D -- yes --> E["Run explainroo voice<br/>env: ELEVENLABS_API_KEY only"]
  E --> F["Output redacted<br/>(patterns + exact key)"]
  F --> G{"Outcome"}
  G -- success --> H["Verify outputs (existing)<br/>Spend from history --json"]
  G -- "refused / failed / lost" --> I["Stage failed with Explainroo's reason<br/>No automatic retry; batch halts"]
```

- **Preflight:** the key check is part of stage preflight and of automatic mode's whole-batch preflight. A batch never starts if a later stage would lack its key.
- **Cost gate:** unchanged (owner decision Q4): paid voices stay blocked until opted in, then each stage that can buy needs confirmation. The key alone never enables spending.
- **Runs Studio did not start:** a terminal run of Explainroo uses Explainroo's own key file as before. Studio doesn't interfere.
- **Concurrency:** unchanged. One run per project. Explainroo's job claim protects against a terminal run buying at the same time.

---

## 9. Implementation stages and acceptance criteria

**F.1 Credential vault and Providers page** (no paid calls possible)

- Settings › Providers lists Explainroo's services by step, from `services --json`: free ones first, with cost and data-leaves notes, configured or not, and whether Explainroo has its own key.
- Add, test, replace and remove keys for key-based services. Saving requires a passing free test (or an explicit "Save untested"). Remove asks for confirmation.
- Keys exist only in the OS keychain. **Acceptance:** canary search finds no key in SQLite, logs, the data folder or IPC; contract tests pass on all three platforms in CI; a real-keyring round trip passes on this Linux machine; no secure store means a clear refusal and nothing written.
- Exact-value redaction is in the runner. **Acceptance:** a printed canary shows as `[redacted]`.

**F.2 ElevenLabs voice through Studio** (then Cartesia)

- The key is injected only into runs whose cost assessment names the provider. Preflight and batch preflight block when it is missing.
- A voice picker from `voices --provider elevenlabs --json`. Changing the voice in `video.json` uses `explainroo set`, with the existing backup-before-save.
- **Acceptance:** E2E with a fake Explainroo covers blocked without a key, run with it (names-only env check) and the canary. **With your approval:** one real one-sentence run on a scratch project, with spend shown from history.

**F.3 Usage view**

- Spend across projects by provider and month; ElevenLabs quota; a dated price setting for voice estimates ("estimate unavailable" otherwise).
- **Acceptance:** numbers match `history --json` exactly; no figure without a source.

**F.4 OpenRouter images and clips:** separate short design first (prompting UI, per-request consent, budgets, `clip --dry-run` pricing, long jobs).

**Later, each with its own proposal:** OAuth posting (YouTube, Buffer); Studio-native text (LLM) features.

**Kept on the roadmap (owner request):**

- Windows and macOS automated UI testing (WebView2 via Edge WebDriver; macOS needs another approach because tauri-driver has no macOS support).
- A development-mode security review: `tauri dev` serves the page without the CSP, and the dev server origin is allowed for navigation.

---

## 10. Trade-offs

| Choice | Benefit | Cost |
|---|---|---|
| Delegate provider calls to Explainroo | No duplicated vendor code; Explainroo's buying rules and history stay the single source of truth; new Explainroo services appear in Studio automatically. | Studio features are limited to what Explainroo exposes; tied to Explainroo's CLI and JSON output (already the case for stages). |
| Keys via environment | No files, no Explainroo change, exact precedence. | Visible to same-user processes for the run's lifetime (documented). |
| Keychain only, no fallback | Meets the credential rule simply. | Users without a keyring daemon can't store keys in Studio; they can still use Explainroo's own setup. |
| Key test via Explainroo commands | Reuses Explainroo's connector code. | Only services with a free key-using command can be tested (voice today). Others get "Save untested" until one exists, or a small Rust test call if needed later. |

## 11. Decisions needed from you

1. **Approve the delegation model:** Studio stores and injects keys, and Explainroo makes the provider calls. No Studio-side provider clients until a Studio-native feature needs one.
2. **First provider: ElevenLabs** (recommended), with Cartesia next. Do you have an ElevenLabs account, or want one, for the single approved real test in F.2?
3. **No plaintext fallback** when no secure key store exists (recommended), rather than an encrypted file with a master password.
4. **Studio's key wins** over Explainroo's own key file for runs Studio starts, and the UI shows when both exist (recommended).
