DeepSeek fold addendum:
- Write the summary in four parts: task state, citing the user turn it comes from; facts as exact path, symbol, command, error and id; `Lessons:` tried X, failed because Y; `Open objectives:` next steps.
- No code bodies. Cite a user turn or a block instead of restating its text.
- Trust the fold: your old compress call shows only the start of your summary, and the full text is stored in the block. Call `decompress` only for a named missing fact.
