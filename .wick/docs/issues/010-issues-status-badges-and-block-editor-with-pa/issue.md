---
title: Issues status badges and block editor with image paste
status: in-progress
---

## Problem

Show status on issues, replace the Preview/Edit toggle with an always-rendered block editor, and paste or drop images instead of the Attach button.

## Design report (waiting for approval)

Decisions already made: status badge on every row and in the detail header; always-rendered Tiptap editor (@tiptap 3.35.3 + tiptap-markdown 0.9.0, lazy-loaded, user chose it over the dependency-free block plan); openui, html and table blocks stay rendered atoms with an edit-source button; paste and drop images only, Attach and ImageMarker removed; small Source toggle for whole-file raw Markdown.

```openui
root = Board("issue-editor", "02-block-editor", "Block editor", 760)
```

```openui
root = Board("issue-editor", "01-list-status", "List with status badges", 420)
```

```openui
root = Board("issue-editor", "03-phone", "Phone", 620)
```

### Plan
1. **Badges**: `IssuesPanel.svelte` list row and detail header show a status badge (grey open, orange waiting-approval, blue accepted, green fixed). Accept stays beside it only for waiting-approval. Supersedes issue 003's "no pills".
2. **Editor** (`web/src/lib/components/IssueEditor.svelte`, `web/src/lib/issueEditor/`): Tiptap renders every block; untouched top-level nodes keep their exact source text; openui/html/table blocks are RawBlock atoms with edit-source. Save, version and 409 conflict handling unchanged.
3. **Images**: paste and drop upload through the existing attachment path (10 MiB, png/jpg/webp/gif), insert `![name](attachments/name.ext)`, then auto-save. Attach button removed.
4. **Tests**: Markdown round-trip fixtures, RawBlock edit, paste and drop upload, paste-XSS, badge per status, conflict bar unchanged.

### Questions
```openui
root = Grill("Issue 010 open points", [{question: "Keep Preview/Edit as a whole-file raw Markdown fallback?", options: [{label: "Yes, small 'Source' toggle", detail: "Escape hatch for odd Markdown", recommended: true}, {label: "No, blocks only", detail: "Simpler UI"}]}])
```
