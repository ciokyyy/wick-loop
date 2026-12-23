---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 09: Hardcoded placeholder VAPID contact email in push notifications

`crates/api/src/push.rs` uses `"mailto:emberloop@localhost"` as `CONTACT` because Chrome rejects VAPID requests without a contact claim.

Fix: configure or derive a valid operator contact URL/email for non-localhost deployments.
