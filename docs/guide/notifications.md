---
title: Notifications
description: Receive Web Push alerts for hidden Notify blocks, question floors, and terminal errors without noisy idle chatter.
sidebar:
  order: 8
---

# Notifications

Wick sends Web Push notifications only when a top-level Session needs your attention: when the model emits a hidden `Notify` alert, when a turn ends with an unanswered question (`Grill` or trailing `?`), or when a terminal error stops a turn. Ordinary finished replies stay silent.

## Enabling notifications

Web Push requires three things:

1. **`plugin.push` enabled**: built-in plugins are enabled by default in **Settings → Plugins**. While `plugin.push` is disabled, Settings hides the **Notifications** section, `/api/push/*` routes return `404`, and the daemon drops alerts without sending.
2. **A secure browser origin**: open Wick over `https://` (for example via Tailscale or your reverse proxy) or `http://localhost` so the browser allows Service Worker push registration.
3. **Browser permission and toggle**: open **Settings → Preferences → Notifications**, switch on **Enable notifications**, and allow notification permission when your browser prompts you.

Subscriptions are saved per browser on the daemon (`<data root>/push-subscriptions.json`) and signed with the daemon's VAPID keypair (`<data root>/push-vapid.json`). Clicking **Send test** dispatches a sample notification (`Wick` / `Notifications work.`) that opens `/` when clicked; use **Remove subscription** or toggle off to unsubscribe that browser.

## What triggers a push

For each top-level Session (`meta.reviewer` absent), the push watcher inspects persisted turn events and applies three rules in order:

- **Hidden `Notify` block**: milestone `Notify` blocks apply to top-level final replies only. When a top-level turn reaches `idle` (`stopReason` other than `refusal` or `cancelled`), Wick reads that turn's persisted reply and extracts the first valid closed `openui` `Notify(title, body)` block (`title` capped at 120 characters, `body` at 500 characters). A valid `Notify` wins over the question floor.
- **Question floor**: when no valid `Notify` block is present and the reply ends on a closed `Grill` block or a trailing `?` / `？` (ignoring trailing closed fenced blocks), Wick sends the Session title with body `Waiting for your answer`.
- **Terminal error floor**: when an active turn emits a terminal `Error` (`terminal: true`), Wick sends one alert immediately with the Session title and up to 140 characters of the error message (falling back to `Session error`). Non-terminal or duplicate errors and cancelled turns do not push.

### Subagents and visible Sessions stay quiet

- **Subagents and reviewers**: background workers, scouts, and reviewers receive no OpenUI prompt section and never send push notifications.
- **Visible tabs**: while a browser tab has a Session open, it sends a visibility heartbeat every 20 seconds (`/api/push/visible`). If the Session was seen within the last 30 seconds, alerts for that Session are dropped instead of buzzing a tab you are already reading.

### Hidden Notify blocks in the Web UI

Hidden `Notify` blocks never render as feed content. Wick omits them from assistant messages, so a reply containing only a hidden `Notify` shows no row, live beam or Copy button; copying an assistant message strips hidden `Notify` blocks and copies only the visible text. Subagent reports strip hidden `Notify` blocks from both the summary and the full report. The alert is delivered only as a Web Push notification.

## Ten-minute per-Session guard

Each Session allows at most one push every **10 minutes**:

- The first alert for a Session sends right away and starts its 10-minute window.
- Extra alerts for the same Session within those 10 minutes are held in memory rather than sent immediately.
- When the window ends (or on the first alert after 10 minutes), all held extras merge into a single deferred notification keeping the first extra's title and combining bodies as `title — body` (up to 500 characters total).
- Dropped alerts (while the Session is visible, `plugin.push` is disabled, or the Session is archived/deleted) never start or advance the 10-minute timer.
- Guard timers live in memory and reset if the daemon restarts.

## Clicking a notification

Session alerts carry `/p/<project>/s/<session>` (plus `projectKind` and `appId` for App Sessions) so clicking the notification focuses or opens that exact Session in Wick. Test notifications from **Settings → Notifications → Send test** carry `/` and open the home screen.

## Privacy limits

Payloads are encrypted end-to-end between the daemon and your browser's push endpoint using Web Push VAPID + P-256 ECDH (`p256dh`/`auth`), so third-party push relays (Apple, Google, Mozilla) see delivery metadata and timing rather than plaintext. Once delivered, your browser and operating system render the notification title and body in local notification centers and lock screens according to your OS privacy settings.

## Troubleshooting

- **No Notifications section in Settings**: confirm `plugin.push` is enabled under **Settings → Plugins**.
- **Permission prompt never appears or fails**: check that the URL is `https://` or `http://localhost` and that browser notifications are not blocked in site settings; on iOS/iPadOS, add the web app to the Home Screen first.
- **Clicking Send test delivers nothing**: inspect browser site permissions, wait a moment for the Service Worker (`sw.js`) to activate, or toggle notifications off and back on to refresh the saved subscription.
- **Pushes not arriving while testing**: make sure the target Session is not open in another active browser tab within the 30-second visibility grace window, and remember extra alerts within 10 minutes are merged into one deferred push at the end of the window.
- **Dead subscriptions**: if a browser uninstalls or revokes push permission (`404`/`410` from the push service), the daemon drops that subscription automatically.
