---
title: Project page
description: "Use the Project screen: Sessions list, General, Rules, Tools, Env, App Secrets and Skills tabs, and the Settings menu."
sidebar:
  order: 1
---

# Project page

The Project screen is the home of one Project, at `/p/<project>/project/<tab>`. Phones have no sidebar: the header switches Projects and starts a New session, and the Sessions list shows the Project's Sessions. From 1024 px up, every other screen also has a left sidebar with the same switcher, New session, the Session list, a Project settings button and the Settings menu.

## Open it

Pick a Project in the header's switcher. On wide screens the screen opens on `general` (a URL ending in `/project/sessions` redirects to `/project/general`). The Sessions list lives at `/p/<project>/project/sessions`: rows show the title, how long ago it ran and its model, with Working, Failed or Goldfish on the right. Inside a Session, the back arrow in its header returns to the Sessions list. On phones the header shows one Session menu button beside the back arrow; it opens a sheet with the Project card, search, Session pages (Session, Context, Files, Spec, Cache, Editor), Project pages (Prompts, Skills, Plugins), settings links and New session. The Session panel on desktop opens with the same menu.

The header's Settings menu opens Usage, Providers, Status and Settings.

## Add a Project

The **Add project** dialog has two tabs. **Open folder** takes the path of an existing folder; **Browse…** opens the same folder picker as General. **Clone from GitHub** clones a repository into **Clone into** (**Browse…** there too): the location defaults to the one you used last, else the first allowed root. A clone stops after 120 s; a failed or stopped clone removes the folder it created and says so, so a retry does not fail with `already exists`.

## Tabs

The Project settings shell has five shared tabs: `general`, `rules`, `mcp`, `env` and `skills`; App Projects also show `secrets`. Its **General** tab lives at `/p/<project>/project/general`; the **Sessions** tab at `/p/<project>/project/sessions`.

- **General** edits the Project's name and root folder and its model default override. The name shows in the switcher and the Session list and does not rename the folder. A root must be an existing folder (`~` expands to your home folder first); a missing one is refused with `400 Folder not found` under the field. **Browse…** opens a folder picker served by the daemon: it lists folders under `allowed_roots` in `settings.json` (default `~/projects` and `/srv`), creates a folder, and shows dot folders on request. Sessions keep their history, and the Project's rules and design file are read from the new root.

  The **Model defaults** section can override the global default model for this Project. Pick a **Project model** and **Reasoning effort**, then **Save override**; the status chip reads `Overrides Global` or `Inherits Global default`. **Reset to Global** removes the override.

  The **Danger Zone** deletes the Project: the Sessions stay stored on disk but are no longer listed, files in the folder are never touched, and a Project with a running Session is refused with `409 Stop its running Sessions first`. The confirmation dialog requires typing the Project name.
- **Sessions** lists the Project's Sessions in bands (Active, Recent, the rest); double-click a title to rename, hold the trash to delete. A search field and `All | Active | 10m | Today | 7d` pills stay pinned above the list and narrow it by title, model or Project name and by age.
- **Skills** lists the Project's skills and the global ones; a search field and one pill per origin (`All (140)` first) narrow the list, and a row opens the skill's page, whose header stays pinned while its SKILL.md scrolls.
- **Rules** holds the Project's standing instructions, sent with every turn (see [Rules](rules.md)).
- **Tools** lists the MCP servers in `mcp.json` with a switch per Project (a gated server starts off, a global one starts on; a flip reaches `mcp/list` and `mcp/call` at once, but a running Session's own tool process keeps its launch list; see [MCP servers](mcp-servers.md)). Below them, **Built-in tools** lists the toggleable built-in tools from `GET /api/projects/{id}/builtins`. Each switch saves the Project's `tools` list through `PATCH /api/projects/{id}`.
- **Env** holds this Project's environment variables: `GET`/`PUT /api/projects/{id}/env` reads and writes names, and the values are write-only. They reach the Project's Sessions (bash, background and execute) and its Project-scope MCP servers, after the global env file, so a Project value wins. A global-scope MCP server runs one process for every Project, so it never sees them.
- **Secrets** (App Projects only) holds the App server's environment variables: `GET`/`PUT /api/plugins/{id}/secrets` reads and writes names, and the values are write-only. These reach only the App server process; Sessions use **Env** instead. When a change needs a restart, a banner says so until the App restarts.

The Project switcher lists each Project as `name — root`, so two Projects with the same name are told apart.

## Example

Open a Project's skills:

1. Go to any Session of the Project.
2. Open the Settings menu from the header and choose **Project settings** (or use the Project settings button in the sidebar on a wide screen).
3. Choose the **Skills** tab.

The URL becomes `/p/<id>/project/skills`. The older `/p/<id>/skills` URL redirects there too, so an old link still works.
