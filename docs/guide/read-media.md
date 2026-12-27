---
title: Reading audio and video
description: "How read hands an audio or video file to a model that takes that input, on any harness."
sidebar:
  order: 3
---

# Reading audio and video

`read` on an audio or video file attaches the file for the model to hear or watch. It works the same under every harness, because harnesses carry tool results as text: `read` returns a marker line, and the Wick proxy swaps the marker for the file bytes on the request it sends to the model.

## What it does

1. `read clip.mp4` returns `Video attached: /abs/clip.mp4 [video/mp4]` and a `[[wick-media video/mp4 /abs/clip.mp4]]` marker.
2. On each request upstream, the proxy reads that file and attaches it in the wire's shape:
   - Gemini (`generateContent`): an `inlineData` part beside the function response.
   - Chat Completions (OpenRouter, OpenCode Go and similar): a user message after the tool results, with `input_audio` (format `mp3`, `wav`, ...) or `video_url` (a `data:` URL).
3. Anthropic Messages and OpenAI Responses take no inline audio or video, so the marker becomes `(media not attached: ...)` and the model sees that it did not get the file.

Formats: mp3, wav, aif/aiff, aac, ogg/oga/opus, flac, m4a, mp4/m4v, mpeg/mpg, mov, avi, flv, webm, wmv, 3gp. The file must be 20 MiB or less, and one request carries at most 20 MiB of media.

The proxy reads only a regular file whose extension names the marker's MIME type, so a marker a tool prints cannot send any other file.

## Example

```python
print(tools.read("~/Downloads/standup.mp3"))
# Audio attached: /root/Downloads/standup.mp3 [audio/mpeg]
```

Then ask the model what the recording says. If the model has no audio input, the provider rejects the request; drop the turn or fold it with `compress`.

Not built: no catalogue check for audio or video input, and no upload through a Files API for files over 20 MiB.
