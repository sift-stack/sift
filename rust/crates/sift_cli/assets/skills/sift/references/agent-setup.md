# Managing the Sift agent integration

Use the CLI lifecycle instead of editing one client's MCP configuration or
skill:

- Run `sift-cli agent doctor` to diagnose setup. It checks the installed
  profile, access mode, update-check setting, and profile `app_uri`.
- Treat `app_uri` as a required profile field. Doctor treats a missing or
  unusable value as an error. The `mcp` command returns the same reason when the
  client lists its tools. For PubCloud or GovCloud, relay the exact config
  command. Show the profile and command, then wait for approval. Ask the user
  to restart the MCP client after the config change.
- For another domain, do not guess `app_uri`. Ask the user to open their Sift
  web app. Ask them to copy the URL origin from the browser address bar. The
  origin contains the scheme and host. It can use any top-level domain. For the
  default profile, propose
  `sift-cli config update --app-uri <SIFT_WEB_ORIGIN>`. For a named profile, add
  `--profile <name>` before `config`. Wait for approval before the config
  change. Ask for an MCP client restart afterward.
- For first-time setup, explain that `sift-cli agent install` installs the
  release-matched skill and read-only MCP registration for every detected
  client using the default Sift profile. If the user selected a named profile,
  pass it as `sift-cli agent install --profile <name>`. Run the command when the
  user asks you to install or approves the change. Add
  `--disable-update-check` only when the user requests it.
- Run `sift-cli agent update` to refresh every detected client together. It
  preserves the existing profile, access mode, and update-check setting. Use
  `--disable-update-check` or `--enable-update-check` to change the setting for
  every client. With `--profile <name>` before `agent`, or with
  `--default-profile`, it refreshes only the entries that use that profile.
- If the CLI is outdated, relay the exact curl or PowerShell installer printed
  by `agent doctor` or `agent update`. After the user updates `sift-cli`, rerun
  `sift-cli agent update`.
- Never repair or update only one detected client. If doctor reports mixed
  access modes, ask the user to choose `sift-cli agent update --read-only`,
  `--allow-create`, or `--allow-destructive`. If it reports mixed profiles,
  ask the user which profile the local server should use, then run
  `sift-cli agent uninstall` and `sift-cli --profile <name> agent install`.
  To refresh one profile's entries without changing them, run
  `sift-cli --profile <name> agent update` or
  `sift-cli agent update --default-profile`. For mixed update-check settings,
  use `--enable-update-check` or `--disable-update-check`.

## Hosted MCP

Hosted Sift MCP must be enabled for the user's organization.

- `sift-cli --profile <name> agent install --hosted` connects Claude Code and
  Codex to hosted Sift MCP at the profile's `rest_uri`. Each profile gets its
  own entry: `sift` for the default profile and `sift-<name>` for a named one,
  so several environments can sit side by side.
- The client gets the API key from the profile when it connects, through
  `sift-cli agent auth-headers`. The key is not written to the client's config
  or environment. Never run `auth-headers` yourself: it prints the API key.
- Hosted entries are read-only unless `--allow-write` is set. `--allow-write`
  allows every action that the API key's permissions allow. Hosted MCP has no
  create-only level, so `--allow-create` is not supported. Get explicit
  approval before you add `--allow-write`.
- `sift-cli agent update --hosted` replaces the local MCP entry in Claude Code
  and Codex with a hosted entry for the same profile and access mode.
- Cursor, Gemini CLI, Antigravity CLI, and OpenCode cannot get the key from a
  profile. Install prints the URL to configure by hand. Do not write an API
  key into their config for the user.
- `sift-cli --profile <name> agent uninstall` removes only the local and
  hosted entries that use that profile.
- Ask the user to restart the client after any change.

## Access modes

Three tiers, each a superset of the last. All are opt-in per detected client
via `sift-cli agent update`:

- **Read-only** (default) — no data-changing writes. Chart share links are a
  read-only exception and need no approval. Other create or destructive calls
  return a structured error naming the remediation command.
- **Create** — enables the other `create_*` tools, `upload_dataset`, and
  `append_test_measurements` (additive writes that don't modify existing data). Enable with
  `sift-cli agent update --allow-create`.
- **Destructive** — enables everything, including `update_*`, `archive_*`, and
  `unarchive_*`. Enable with `sift-cli agent update --allow-destructive`.
  Implies create.

When a call is blocked:

1. Explain to the user which tier is required and that it's disabled by default.
2. Ask for explicit approval to enable it across every detected client.
3. Only after approval, run the exact command in the tool's error message
   (`sift-cli agent update --allow-create` or `--allow-destructive`).
4. Ask the user to reload or restart the MCP client.
5. Wait for the user to confirm the restart before you retry the call.

Never widen access silently. Restore safe mode with
`sift-cli agent update --read-only`.

Hosted entries have two tiers: read-only and write. Widen a hosted entry with
`sift-cli --profile <name> agent update --allow-write`, after the same
approval steps.

## Access modes are the ceiling for the whole session

The MCP access tier is a policy signal for what the user has authorized, not
just an MCP-transport gate. If the tier blocks a write, DO NOT accomplish the
same write another way:

- Do not shell to `sift-cli import`, `curl` against the Sift REST API, or
  `sift_client` Python to route around a blocked MCP tool.
- Do not use one MCP server to make a write another MCP server would block
  (e.g. `sift-dev` in destructive mode is not a bypass for `sift` in read-only).
- Do not compose reads and side-effects to imitate a write (creating an
  annotation with a "create" verb is a create, whichever path runs it).

Treat a blocked MCP tool the same way you would treat any other explicit user
denial: surface the block, name the exact remediation command from the error
payload, and wait for the user to widen access before retrying. The whole
point of read-only and create tiers is to let a user register the agent with
narrow authority; a fallback path that ignores the tier is a foot-gun that
defeats the setting.

Reads work everywhere at every tier. This rule is only about writes.
