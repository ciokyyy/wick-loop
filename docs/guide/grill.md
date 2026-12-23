---
title: Grill
description: Answer OpenUI Grill rounds with options, option notes, custom answers, skip and a compact reply that restores after reload.
sidebar:
  order: 8
---

# Grill

An OpenUI `Grill` block asks one round of questions in a Session, Issue editor or other chat surface. The card shows one question at a time, with the question's helper text and 2-4 option buttons; options can carry a detail and a recommended marker.

## Answering a round

For each question you can:

- Pick an option. Typed text in the answer field is kept as an optional note on the picked option; the field is labelled `Answer note` and shows the `NOTE` badge.
- Click the picked option again to deselect it and return to the custom-answer field.
- Type your own answer. The field is labelled `Custom answer`, shows the `CUSTOM` badge, and typing does not clear a picked option.
- Press **Skip** to clear both the choice and the text for that question.
- Add an optional final **Broader clarification** after the last question.

Use **Back** to return to a previous question. Pick an option or type a custom answer and press **Send answer** (or the letter button) to move on, or press **Skip**. The header shows how many questions are answered.

## Session replies

In a Session, the card sends a compact message. It keeps the round title, each numbered answer, and the optional broader clarification:

```text
Grill answers: Round 1
1a — keep it small
2b
3: my own text
4 skipped
Also: Keep it short
```

- A picked option is its number and lowercase letter (`1a`), with an optional ` — note` when the option note is not empty.
- A custom answer is `N: text`.
- A skipped question is `N skipped`.
- `Also: ...` is present only when a broader clarification is non-empty.
- Option labels and details are not repeated in the message; the agent maps each number from the round's question list.

Submitting does not mark the card as sent locally. While the send is pending the card shows **Sending answers…**. If the action returns an error or throws, the wizard reopens with an inline error and a **Send all answers again** button, keeping the answers you entered.

The sent view is derived from the matching persisted reply (`Grill answers: <title>` with the same title and question count). It shows **Answers sent to the agent** with one displayed row per answer, including the question, chosen option label and detail, and any note. Because the sent state comes from the persisted reply, reloading the Session restores the same view without local component state. A reply with a different title or question count does not resolve this block.

In the Session Feed, a persisted compact reply that pairs with a preceding Grill block collapses its user or steer message into an `Answers sent` pill with a check icon. A reply pairs with the nearest preceding assistant item that contains a parsed Grill block with the same normalised title and question count, even when later assistant messages or tool calls follow. A reply with a different title or count, or with no matching block before it, stays as a normal bubble. A paired steer pill keeps the `Steer` label and route chip inside the pill.

Click `Answers sent` to expand the raw compact message under the pill and use Copy to copy that text. The paired reply is also passed to the matching Grill card, so the card restores its sent state from the persisted feed on reload, including when other messages separate the card and reply. Unpaired messages keep their normal bubbles, copy controls and attachments.

## Issue answers

When a Grill block renders inside an Issue editor, it uses the full question-and-answer form instead of the compact Session lines. Each numbered line repeats the question and the chosen option label and detail, with an optional `(note: ...)`; custom answers read `custom answer — text`, skipped questions read `skipped`, and the broader clarification gets its own section.

Saving writes that block once into the Issue's first exact `## Answers` section, before the next H2 heading, or creates the section when it is absent, so later sections such as `## Fix notes` and its `###` subsections stay intact. A count-bearing marker `Grill: <normalised title> (<N> question[s])` heads the block; question and answer lines follow once. Saved detection scans every exact `## Answers` section for a matching title and count marker, so legacy count-less markers are not treated as saved.

Because saved status is read from the persisted Issue text, reloading the Issue shows only the `Answers saved to the issue` status row and the header count on the Grill card, with no repeated question or answer list. While saving or on a failed or 409 save, the card keeps the wizard open with an inline error and retry button; the editor keeps the optimistic text and the Issues panel keeps its conflict actions until the save succeeds.

## Multiple rounds

Use a distinct descriptive title for each round, such as `Round 1` then `Round 2`. The card pairs a Session reply with a block by the normalised title and the question count, so reusing the same title and count for different questions would make the pairing ambiguous.
