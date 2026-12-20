---
title: Skills
description: Write SKILL.md skills, use skill_search, edit skill files safely, and understand provenance and locking.
sidebar:
  order: 2
---

# Skills

A Skill is a folder with a `SKILL.md` (frontmatter `name`, `description`, optional body and `references/`). The Session catalog lists Skills by name and description; the agent reads one on demand with `wick://skills/<name>`.

## Skill roots

Wick reads Skills from three roots. A Project Skill shadows a global Skill, and a global Skill shadows a plugin Skill of the same name.

1. The Project: `<project>/.agents/skills/`.
2. The global root: `~/.agents/skills/` (`--global-skills`).
3. Plugin roots: one folder per enabled external plugin, named by the `skills` field in its `plugin.json` (see [Plugins](plugins.md)). Plugin roots are read-only: the agent can read them but not write, and they show in the Skills page. Disabling the plugin removes them from the next Session.

## Tie a Skill to an MCP server

Add a top-level `requires-mcp: <server>` line to the frontmatter:

```yaml
---
name: figcraft
description: Use when a task involves FigCraft...
requires-mcp: figcraft
---
```

The Skill appears in a Session only while that server is offered to it: the server is `enabled` in `mcp.json` and, when it is `gated`, listed in the Project's tools. Turn the server off in `mcp.json` and the Skill leaves the catalog, `skill_search` and the `read` index.

Limits:

- The catalog is frozen when a Session starts, so a toggle reaches the next Session.
- A direct read by exact name still works.
- If the MCP registry fails to load, Skills with `requires-mcp` are hidden.
