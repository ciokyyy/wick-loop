# Find in a Session

`⌘F` (`Ctrl+F` on Linux and Windows) opens a find bar under the Session's quota line. The search icon beside the Session header opens it too.

- With an empty query the bar lists every delivered prompt and steer as `Prompt 1`, `Prompt 2`, ..., which is the turn navigator. `Enter` steps to the next prompt, `Shift+Enter` to the previous one, and clicking a row jumps to that turn.
- Typing searches every loaded turn: prompts, steers, assistant text, notices, compression rows, errors and tool calls. A tool hit matches the tool name, its target and its readable input, so a code block or shell command matches its own text rather than escaped JSON.
- `Enter` and `↓` step forward, `Shift+Enter` and `↑` step back, `Esc` closes the bar. The counter reads `3/42 matches`, or `4 prompts` while the query is empty.
- A jump scrolls the feed to the row and flashes it for a moment. Switching Sessions closes the bar.

Only loaded turns are searched. Press `Load earlier` in the feed to pull in older turns; the bar then lists them too.

Example: open a long Session, press `⌘F`, type `worker`, and press `Enter` until the flash lands on the turn you want. Clear the query to walk the prompts instead.
