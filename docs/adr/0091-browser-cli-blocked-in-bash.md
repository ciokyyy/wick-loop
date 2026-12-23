# The old browser CLI is blocked in Session shells

Browser skills and guide pages now teach browser-python inside `execute` instead of CLI commands (D1). The bash tool prelude defines a dash-safe shell function named `__wick_agent_browser_block` and aliases `agent-browser` to it. Dash rejects hyphenated function names, so the function uses underscores while the alias keeps the CLI name and expands for direct commands, environment-prefixed commands and command substitutions. The function writes `use browser-python in execute` to stderr and returns 127, including in the background composite shell.

An explicit command word bypasses shell aliases, so `command agent-browser` still reaches the installed binary (D2). That bypass is a factual limit only: the guide, skills and AGENTS files do not document it as a recipe.

Modules: crates/tools/src/browser.rs, crates/tools/tests/tools.rs, .agents/skills/browser-exploration/SKILL.md, .agents/skills/emberloop-rs-web-ui/SKILL.md, .agents/skills/emberloop-rs-web-ui/references/live-browser-checks.md, .agents/skills/emberloop-rs-web-ui/references/drawer-grammar.md, .agents/skills/emberloop-rs-ship-workflow/references/release-and-install.md, docs/guide/browser.md, docs/guide/README.md, site/astro.config.mjs, crates/tools/AGENTS.md, web/AGENTS.md, README.md
