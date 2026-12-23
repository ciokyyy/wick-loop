# AGENTS.md — crates/harness-acp

## Purpose

The ACP driver every ACP harness shares: `start(AcpLaunch, session_id)` spawns the agent process, races initialization against `startup_cancel` (returning `HarnessError::Cancelled` and aborting the driver), runs `initialize`, `session/new`, and the `model` + `thought_level` config picks, then serves `AcpSession` (a `HarnessSession`). `Command::Cancel` emits a single local cancelled `TurnFinished`, ignores a late `PromptRequest` reply, closes the stream if quiesce exceeds `10s`, and causes `AcpSession::send` to fail with `HarnessError::Process` if a prior cancelled turn fails to clear within `2s`. Permission requests are auto-approved with an allow option; tool-call updates (including streamed `InProgress` inputs and unwrapped MCP text outputs), thought chunks (`AgentThoughtChunk`), and message chunks map to `HarnessEvent`; `stop_reason` is serialized verbatim. A harness crate supplies only the launch: process config, cwd, MCP servers, meta, model, thought_level, client name, and `forward_thoughts` (false when the proxy already publishes the agent's reasoning).

## Child DOX Index

(none)
