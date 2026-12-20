---
title: Reading URLs
description: "How read fetches a page: site handlers, user-agent rotation, remote readers, and the keys they use."
sidebar:
  order: 2
---

# Reading URLs

`read` with an `http://`, `https://` or `www.` target fetches the page and returns Markdown. The fetch runs on the `omp-web` reader, which picks the cheapest way that works.

## What it does

1. A site handler reads URLs it knows (GitHub, GitLab, Reddit, arXiv, Hacker News, crates.io, docs.rs, Hugging Face and about 70 more) through their APIs.
2. Otherwise it fetches the page and rotates the user agent when a site refuses.
3. HTML is rendered to Markdown. When the page renders to nothing or a bot wall answers, it tries a Markdown alternate, `llms.txt`, a feed or a linked doc.
4. Last, it asks a remote reader: Firecrawl, then Parallel (each only with a key), then Jina (works without a key).

The header line names the way that won: `[url] 120 lines via jina as text/markdown`. `:raw` returns the fetched body with no rendering. Loopback addresses are refused unless `WICK_EL_URL_ALLOW_LOOPBACK=1`.

## Keys

Open **Settings** and use the **Web search and fetching** section to save a key. The tools read saved keys on their next call; an empty value removes a key. No restart needed.

- **Firecrawl reader**: `FIRECRAWL_API_KEY`
- **Parallel reader**: `PARALLEL_API_KEY`
- **Jina reader**: `JINA_API_KEY` (raises its limits)
- **GitHub token (reads)**: `GITHUB_TOKEN` (lifts the 60 requests an hour limit of the GitHub handler)

`WICK_EL_FIRECRAWL_ENDPOINT`, `WICK_EL_PARALLEL_ENDPOINT` and `WICK_EL_JINA_ENDPOINT` replace a service's base URL.

## Example

```python
page = tools.read("https://github.com/can1357/oh-my-pi/issues/1")
print(page[:400])
```

Not built: a headless browser step for script-rendered pages. Those fall to the remote readers.
