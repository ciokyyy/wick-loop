---
status: done
check: python3 ../../test_pairing.py and python3 ../../e2e.py; first build in ../build-log.md, later changes in ../improve-log.md
docs: ../README.md, ../build-log.md
---

# 01: Hermes ↔ Wick bridge plugins

Native plugins on both sides: Hermes plugin (`wick_send`/`wick_list_sessions`/`wick_status`,
listener 127.0.0.1:9177, `ctx.inject_message`) and Wick external plugin
(`hermes_send`/`hermes_status` MCP tools). Wick core fix: dotted MCP server names
(`plugin.<id>.<tool>`) resolve by longest registered server prefix instead of `split_once('.')`
in `crates/tools/src/mcpclient.rs` and `crates/tools/src/mcp_host.rs`, with regression tests
`dotted_server_names_resolve_by_longest_prefix` and
`a_dotted_server_name_resolves_by_longest_prefix`.
