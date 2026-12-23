---
type: note
---
# Open questions

Answers go beside each question. "ok" takes every recommended pick.

1. `PUT 245.=$:` (a range end of `$`): accept or refuse?
   - Context: models invent it twice in the window; the valid form is `PUT >$:`.
   - a. Accept `N.=$` as "N to end of file" (recommended: costs one parse arm, saves a failed call).
   - b. Refuse, and put `PUT >$:` in the error text.
   - Answer:

2. How does a steer reach the model while `bash` runs?
   - Context: the steer waits for the running tool call; `sleep 90` cost 77 s of delay.
   - a. Deliver the steer by interrupting a `bash` whose command is only `sleep` or `wait`-like, and say so in the tool result (recommended: smallest, matches the observed waste).
   - b. Deliver every steer at once by cancelling any running `bash` (risk: kills real builds).
   - c. Keep it, rely on the skill text ("end the turn").
   - Answer:

3. `seen/` cap per Session while live.
   - Context: the largest file is 37 MB; the text of each read file is stored per tag.
   - a. `4 MiB` of `content_lines` per Session, oldest tag dropped first (recommended: a dropped tag already has a clear error, "no recorded view").
   - b. Store a hash only and re-read the file on the first retry (smaller, needs a disk read per stale check, and loses the changed-hunk error in D1 goal 1).
   - c. No cap; delete only at archive.
   - Answer:

4. Remove `graph.*` entirely, or first measure its use behind `find` for one more retro?
   - Context: ticket 02 shipped it behind `find`; the digest has no `find.graph.fallback` counts yet. Your message asked for removal.
   - a. Remove now (recommended: you asked, and the cost list above is certain).
   - b. Measure first; remove in the next retro cycle.
   - Answer:

5. `code-index/` (237 MB) after removal.
   - a. Leave it and print the path once at startup (recommended: no delete of user data without asking).
   - b. Delete it on the first start after the update.
   - Answer:

6. Archive format for `spill/`, `splices.jsonl`, `agent-work/`.
   - a. One second archive per Session (`session.zstd`, tar plus zstd), `events.zstd` untouched (recommended: old readers keep working).
   - b. One combined archive replacing `events.zstd` (one file, but changes the format `session_event_lines` and the digest read).
   - Answer:

Reply like "1a 2a 3a 4a 5a 6a"; "ok" takes every recommended pick.
