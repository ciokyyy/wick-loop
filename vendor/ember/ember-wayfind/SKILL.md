---
name: ember-wayfind
description: Use when work is too big to grill in one pass - a destination wrapped in fog, open decisions that keep branching, independent areas, or a Session that cannot hold the whole plan. Charts a map of decision tickets on disk under .wick/docs/specs/<slug>/ and resolves them one at a time until the way is clear, then hands off to ember-design or ember-slice.
metadata:
  origin: agent
---

# Ember wayfind

Adapted from Matt Pocock's `wayfinder` (`vendor/ember/UPSTREAM.md`). The map and its tickets are files, not tracker issues, because disk is ember's contract: any Session, long-lived or fresh, picks the work up from the files alone.

A wayfinder ticket is a decision to resolve, not a build to slice. Build tickets (`ember-slice`) come after the way is clear.

## When

Use it when the first grill round shows any of: more open decisions than one round can ask, decisions that branch into independent areas, a question that needs a prototype or research before the user can answer, or a plan the Session cannot hold. A small or plainly stated change never needs a map (`ember-flow`, "Pick the entry point"). If charting surfaces no fog, stop and tell the user; run `ember-grill` instead.

## Plan, don't do

Each ticket resolves a decision. The map is done when nothing is left to decide before someone builds. The urge to start building is the signal that you have reached the edge of the map: hand off. The map's Notes may override this for one effort.

## Files

```
.wick/docs/specs/<slug>/map.md
.wick/docs/specs/<slug>/issues/NN-<ticket-slug>/issue.md
```

`map.md` is an index, not a store: a decision lives in one place, its ticket (or `decisions.md`, see Resolve), and the map only gists it and links.

```markdown
# <Effort>: map

## Destination
<what the end of this map looks like: the confirmed decisions.md, a spec, a locked decision, a migration. One or two lines.>

## Notes
<domain; skills every Session consults; standing preferences>

## Decisions so far
- [<closed ticket title>](issues/NN-<slug>/issue.md): <one-line gist>

## Not yet specified
<in-scope fog you cannot yet phrase as a sharp question>

## Out of scope
- <gist and why>, [<closed ticket title>](issues/NN-<slug>/issue.md)
```

Ticket file:

```markdown
---
type: research | prototype | grilling | task
status: open
blocked_by: []
---
# <NN>: <Title: the question in a few words>

## Question
<the decision or investigation; sized to one Session's work>

## Answer
<written when resolved: the answer, the decision ids it created, links to assets>
```

Name every map and ticket by its title in anything the user reads, never by a bare number. A number rides inside a link.

## Types

HITL needs the user live; AFK the agent does alone. An agent never answers a HITL question for the user.

- `research` (AFK): a fact outside the working tree that a decision waits on. Spawn a `scout` (tier `mid`) that follows the `research` skill and writes findings into the ticket's Answer.
- `prototype` (HITL): a cheap, rough artifact to react to, built with the `prototype` skill and linked from the ticket. Use when "how should it look or behave" is the question. Read `ember-grill`, "Prototype when talk cannot answer", whole and follow it: capture, reaction rounds, restore the tree. On close, also write the verdict as a numbered decision and a `## Prototypes` entry in `.wick/docs/specs/<slug>/decisions.md`, so design and slice find it; the ticket's Answer cites the ids. Keep the Session going through the iterations (compress, never clear).
- `grilling` (HITL): the default. Run `ember-grill` rounds in the question format on this one question.
- `task` (HITL or AFK): manual work that must happen before a decision can be made (sign up, provision, move data). It unblocks a decision; it is never the destination.

## Fog of war

Chart only what you can see. The test for a ticket is whether you can state the question precisely now, not whether you can answer it. Sharp but blocked: a ticket. Not sharp: a line in Not yet specified. Do not pre-slice fog into ticket-sized pieces. Resolving a ticket graduates the fog it clears into new tickets and removes those lines from Not yet specified. Work beyond the destination is out of scope: close that ticket, add one line with the reason, and never graduate it.

## Chart the map

1. Name the destination: a short `ember-grill` pass for what this map finds its way to. The destination fixes the scope.
2. Map the frontier: grill breadth-first across the whole space for the open decisions and the first steps takeable now.
3. Write `map.md`: Destination and Notes, empty Decisions so far, the fog in Not yet specified.
4. Scaffold each ticket with `doc_create(template="issue", slug="<ticket-slug>", spec="<slug>")` when the tool is available, then add `type:` and fill `blocked_by` in a second pass once every title exists.
5. Start the `research` tickets: spawn one scout per ticket, in one `spawn(batch=...)`.
6. Stop. Charting resolves nothing. Compress, keeping the map path and the frontier titles.

## Work the map

One ticket per pass, except research.

1. Read `map.md` only, not every ticket. Frontier = `status: open` with every `blocked_by` ticket `done`.
2. Take the ticket the user named, or the first frontier ticket by number. Claim it first: set `status: in-progress`. Another Session may run beside you; an `in-progress` ticket is not yours.
3. Resolve it as its `type`. Zoom into a related or closed ticket on demand.
4. Record: append the answer under `## Answer`, set `status: done`, add one line to Decisions so far. A `grilling` decision also goes into `.wick/docs/specs/<slug>/decisions.md` as a numbered decision (`ember-grill`, "Outputs"), and the Answer cites its ids, so `design.md` later cites `D<n>` as usual.
5. Graduate the fog the answer cleared, rule out what now sits beyond the destination, and update or delete tickets the decision invalidated.
6. Compress. Keep the map path, the ticket path, the decision ids and the frontier titles.

## Done and hand off

The map is done when the frontier is empty and Not yet specified is empty or only out of scope. Play the destination back to the user in one paragraph and the decision ids, and get a confirmation, as `ember-grill` does at exit. Then continue at `ember-design` (or `ember-slice` for a small result) from the confirmed `decisions.md`. Planning still ends at `ember-slice` and its handoff note; the build is a new Session (`ember-flow`, "Plan, then build").
