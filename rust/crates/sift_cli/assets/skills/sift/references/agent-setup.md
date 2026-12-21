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
  every client.
- If the CLI is outdated, relay the exact curl or PowerShell installer printed
  by `agent doctor` or `agent update`. After the user updates `sift-cli`, rerun
  `sift-cli agent update`.
- Never repair or update only one detected client. If doctor reports mixed
  access modes, ask the user to choose `sift-cli agent update --read-only`,
  `--allow-create`, or `--allow-destructive`. If it reports mixed profiles,
  ask for the intended profile and use `sift-cli agent update --profile <name>`
  or `sift-cli agent update --default-profile`. For mixed update-check settings,
  use `--enable-update-check` or `--disable-update-check`.

## Hosted MCP

`sift-cli agent install --remote` registers every detected client against
hosted Sift MCP through `sift-cli mcp --remote`. The CLI adds the profile's API
key to each request, so the key is never in the client config. Hosted MCP must
be enabled for the user's organization. Switch existing clients with
`sift-cli agent update --remote`, and switch back with `--local`.

Hosted MCP has two access levels: read-only (default) and write
(`--allow-write`). It cannot limit a connection to creates, so a client with
create access must choose `--allow-write` or `--read-only` before it moves to
hosted MCP. Get explicit user approval before you run any command with
`--allow-write`. Hosted MCP cannot read local files, so local upload and export
to disk tools are not available in remote mode.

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
