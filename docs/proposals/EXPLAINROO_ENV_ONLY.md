# Proposal: an opt-in "environment only" switch for Explainroo credentials

Status: **proposal, not applied.** It changes the Explainroo repository, so it needs separate authorization from the owner. Nothing in Studio F.1 depends on it.

## Why

Explainroo finds a credential in the first of these places that has it (`src/env.js`, `findEnvSource`):

1. the process environment;
2. the project's `.env`;
3. the source checkout's `.env`;
4. the settings file `configRoot()/.env`.

When Studio starts a stage with a key from the OS keychain (Phase F.2), it can block place 4 (with an empty `EXPLAINROO_CONFIG`) and strip inherited variables. It **cannot** stop places 2 and 3 from supplying another provider's credential to that run. A switch inside Explainroo is the only clean way to make a run see exactly the credentials it was given.

## The change (backward compatible)

One environment variable, read from the environment only (like the `EXPLAINROO_*_URL` overrides, so a project cannot turn it on or off):

```js
// src/env.js
export function findEnvSource(name, projectDir, root = ROOT) {
  if (process.env[name]) return { value: process.env[name], file: null };
  // A caller that hands over every credential itself (such as Explainroo Studio) can
  // turn the .env files off, so a run sees exactly what it was given.
  if (process.env.EXPLAINROO_ENV_FILES === '0') return null;
  for (const file of [path.join(projectDir, '.env'), path.join(root, '.env'), settingsEnvFile()]) {
    const value = readEnvFile(file, name);
    if (value) return { value, file };
  }
  return null;
}
```

```js
// src/connect.js, at the start of saving a key or a login
if (process.env.EXPLAINROO_ENV_FILES === '0') throw new ProjectError('EXPLAINROO_ENV_FILES=0 is set, so keys are not read from .env files here, and connect saves nothing.');
```

**Effects when the switch is set:**

- `services --json` reports `connected` from the environment only.
- `doctor` should say that `.env` files are off.
- Settings that every command reads through `settingValue` (such as `EXPLAINROO_ESPEAK`) then come from the environment only. Studio would pass them when the owner sets them in Studio.

**When the variable is unset** (all terminal use), behaviour is byte-for-byte the same as today.

## Tests (in Explainroo's own suite)

- With `EXPLAINROO_ENV_FILES=0`, `findEnv` ignores a key in a project `.env`, a checkout `.env` and the settings `.env`, and still returns an environment value.
- Unset, and set to any other value: the current order, unchanged (the existing tests keep passing).
- `connect` with the switch saves nothing and says why.
- `services --json` `connected` follows the switch.

## Size and risk

About 10 lines of code plus one test file. The risk is low, because the default path is untouched. It could also be offered upstream as a pull request (Explainroo's `docs/connectors.md` invites contributions), or kept as a local patch; that is the owner's choice.

## How Studio would use it (F.2, after approval)

Studio checks Explainroo's version, or that `doctor --json` mentions the switch. When the switch is supported, stage runs that carry a Studio key set `EXPLAINROO_ENV_FILES=0`. When it is not, Studio uses the fallback in PHASE_F_DESIGN section 12.1: it checks only whether the project or checkout `.env` exists, tells the owner before the run, and never edits or moves them.
