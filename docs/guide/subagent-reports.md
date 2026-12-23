---
title: Subagent reports
description: Read compact batch and standalone sub-agent report cards in the Session feed, with child titles, role chips and expandable full reports.
sidebar:
  order: 10
---

# Subagent reports

When a subagent (worker, scout, reviewer, designer or goldfish) finishes or fails, its report arrives in the parent Session feed as a steer item. Wick shows it as a compact card instead of a full chat bubble.

- Reports from one supervision batch (`batch` in the report event) appear together in one card whose header reads `Batch <name> · X/Y done`. If any member failed, the header adds `· Z failed` in the failed colour.
- Contiguous reports without a shared batch stay as standalone one-row cards using the same row style.
- Each row shows a status icon, the child Session `title` as a link to that Session (falling back to `Subagent` when no title was set), a lowercase role chip, and `Queued` only while the report is still pending delivery.
- Click `Full report` on a row to expand its summary, ticket path and Markdown report. Hidden `Notify` blocks are stripped from both the summary and the body.

The feed keeps this grouping on live events and on history replay, because `steer_queued` and `steer_delivered` carry the child title, batch name and report metadata. The raw Session id is no longer shown in the card footer.

## Example

A supervisor starts three subagents in batch `fleet`: two succeed and one fails. The parent feed shows one card headed `Batch fleet · 2/3 done · 1 failed` with three rows. Click a child title to open that subagent's Session, or click `Full report` on the failed row to read its error and the ticket path it was working on.
