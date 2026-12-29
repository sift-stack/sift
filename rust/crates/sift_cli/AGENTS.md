# sift_cli — agent skill guidance

## One canonical skill

`assets/skills/sift/SKILL.md` is the only source for Sift's agent instructions.

Do not add per-client copies of the skill. The pair of near-identical files this
replaced drifted apart, which is the failure this layout exists to prevent.
Claude installs the canonical file to `~/.claude/skills/sift/SKILL.md`; Codex,
Cursor, Gemini CLI, and OpenCode share `~/.agents/skills/sift/SKILL.md`.
Antigravity CLI installs it to `~/.gemini/config/skills/sift/SKILL.md`.

The skill is embedded at compile time, so rebuild `sift-cli` after changing it.

## CLI lifecycle

`src/cmd/agent/` implements four stateless, user-scoped commands:

- `sift-cli agent install`
- `sift-cli agent update`
- `sift-cli agent doctor`
- `sift-cli agent uninstall`

Install and update operate on every detected supported client. They preflight
all targets before writing and refuse to overwrite an unmanaged same-name skill
or MCP entry. Doctor checks installed files, client configs, and Sift profiles.
Doctor does not write files. It treats a missing required `app_uri` as an error.
It prints the config command. Uninstall removes only identifiable Sift content.
Do not add a state file or version tracking.

The `mcp` command rejects a profile without a usable `app_uri`. Other commands
can load an incomplete old profile so the user can recover it.

Install defaults every MCP registration to read-only. Install accepts
`--allow-destructive` as an explicit opt-in. Install uses the default Sift
profile unless `--profile <name>` selects a named profile. An ordinary update
preserves the access mode and profile discovered from the managed client
configs. Update accepts `--allow-destructive` or `--read-only` to switch access.
`--profile <name>` and `--default-profile` limit an update to the entries that
use that profile; update never moves an entry to another profile. Doctor
reports both settings. Mixed modes or profiles are errors rather than values
the CLI silently resolves.

`install --hosted` writes a native HTTP entry for hosted Sift MCP into Claude
Code and Codex, one per profile (`sift` or `sift-<profile>`). Its header helper
runs `sift-cli agent auth-headers --endpoint <url>`, which prints only the
profile's `Authorization` header as JSON, so the API key never enters client
config. It refuses when the profile's `rest_uri` no longer matches the entry's
URL, so a changed profile never sends its key to the old server. Keep anything
else off that command's stdout. The helper command must run in both `sh` and
`cmd`, so the binary path uses forward slashes and double quotes. A client
whose `sift` entry is hosted is left out of local-server handling, so update
does not add the local `sift` entry back. `update --hosted` replaces local
entries in Claude Code and Codex. The other clients cannot run a header helper
and keep the local server. `--profile <name> agent uninstall` removes only that
profile's local and hosted entries and keeps the skills.

The `agent` command and `mcp` sidecar ship in every build. The prior `mcp`
Cargo feature was removed in 0.4.0.

## Updating the skill

Keep the skill accurate to the CLI and `sift_mcp` tool surfaces. In particular:

- The MCP tool list must mirror the tools registered by `sift_mcp`.
- The `sift-cli` subcommand list must mirror `src/cli/mod.rs`.
- Keep the preference order MCP → CLI → REST/cURL → Python.
- Keep `sift_client` as the recommended Python module; `sift_py` is deprecated.
- Teach agents to use `agent doctor`, `install`, and `update` instead of editing
  one client. They must obtain explicit user approval before running
  `agent update --allow-destructive` and tell the user to reload the client.
- Do not cite flag names or enumerate flag-gated tools in prose docs; the registry
  is the source of truth and prose copies go stale.

Write in direct voice and keep it concise. The skill is loaded under context
pressure, so every line should change what the agent does.

## Local development

From the repository root:

```sh
cargo build -p sift_cli
cargo test -p sift_cli cmd::agent
./target/debug/sift-cli agent doctor
```

`agent install` changes real user-level client configuration and points it at
the exact `sift-cli` executable that runs the command. Use `doctor` for a
read-only check. Run install, update, or uninstall only when those client
changes are intended.
