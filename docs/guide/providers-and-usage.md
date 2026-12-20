---
title: Providers and Usage
description: Connect provider keys and accounts, refresh models, and read quota windows and balances on Usage.
sidebar:
  order: 2
---

# Providers and Usage

Providers is where accounts and keys live; Usage is where a connected provider's quota windows and balance are read.

## Providers

Open it from the Settings menu (Usage, Providers, Status, Settings).

- **Connected** lists every provider with an account. A key provider reads `API key · Configured`; a sign-in provider reads `Browser sign-in · Signed in`. `Add account` saves another Antigravity account under an optional label, `Reconnect` replaces an expired Claude or ChatGPT token, and `Remove key` / `Sign out` deletes the saved credential.
- **Available** lists the API-key providers the daemon knows. Type in `Search providers` to narrow the list; `Connect` opens a password field, and `Save key` writes it through `PUT /api/providers/:id/key`.
- `Refresh models` re-reads the provider catalogue after a key or login changes.

## Usage

Usage shows one card per connected provider, with a pinned `Ready`, `Needs attention` or `Off` badge.

- Each quota window draws a bar coloured by the used share: green under 70%, amber from 70%, red from 90%.
- Every window keeps a reset line; a provider that reports no reset time shows `No reset time reported`, so cards stay aligned.
- A failed read and a signed-out provider both link to Providers, which is where the fix lives.

Usage reads through the daemon's 60 s cache; `Refresh` forces a new read without touching saved credentials.
