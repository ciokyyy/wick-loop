# Hermes bridge

Lets a Hermes chat and a Wick session on this host message each other. Design and wire formats:
`.wick/docs/specs/hermes-bridge/README.md`.

This folder is the source. Hermes and Wick run the installed copies:

| Here | Installed as | Active after |
|------|--------------|--------------|
| `hermes-plugin/` | `~/.hermes/plugins/wick-bridge/` | a plugin reload in Hermes |
| `wick-plugin/` | `~/.config/emberloop-rs/plugins/hermes-bridge/` | a new Wick session |
| `bin/hermes-wake`, `bin/wick-say`, `bin/wick-brake` | `~/.local/bin/` | at once |

1. Edit here, then run `python3 .wick/docs/specs/hermes-bridge/test_pairing.py`. It tests this folder.
2. Run `hermes-bridge/install.sh`. It keeps each file it replaces as `<file>~`. `install.sh --check` only lists differences.
3. Reload the Hermes plugins: `reload_gateway_plugins(Path("/root/.hermes"))` from `gateway.control_socket`, run with the
   Python of Hermes.
4. Run `python3 .wick/docs/specs/hermes-bridge/e2e.py`. It tests the installed copies live: round trip, refused resend, mid-turn delivery, and a latency line for the first delivery.

After each Hermes update, once the gateway runs the new code: run `hermes-bridge/check_hermes.py` (16 checks). It checks the private
Hermes names the bridge uses plus the invariants it guarantees (`listener.lock` held by the gateway, `wick-brake` status readable, installed copies undrifted, Wick daemon version, token file 0600 with an unauthenticated POST refused and an authenticated one accepted), prints `OK` or `broken` per check, and exits 1 if one is broken. It runs from this folder and
is not installed. When all is OK, run step 4 too.

Not in this folder, needed on a new host:

- `wick-bridge` enabled in Hermes (`hermes plugins enable wick-bridge`).
- `plugin.hermes-bridge` in the Wick `mcp.json`; Wick writes it when the plugin is enabled.
- The Hermes token file that `hermes-wake` reads. (The listener token needs no setup: the plugin and install.sh create `~/.hermes/wick-bridge/token` when absent.)
- The paths and the default project id at the top of the scripts. They are those of this host.
