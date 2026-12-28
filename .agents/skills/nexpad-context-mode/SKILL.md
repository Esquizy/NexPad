---
name: nexpad-context-mode
description: Use local Context Mode index/search to inspect approved committed NexPad text or already-approved lengthy output without dumping it all into the model context.
---
# NexPad Context Mode

Use only when the task benefits from searching large text. Prefer normal source navigation for a small known file and Graphify for symbol/call relationships.

- The project-local Context Mode MCP exposes `ctx_index`, `ctx_search` and `ctx_stats` only. If unavailable, fall back to targeted source search rather than installing software or changing configuration unprompted.
- Index a committed project-relative UTF-8 source/docs file or task-approved raw text. Do not index secrets, logs with personal information, external URLs, private configs or personal communications. Use the returned source label and focused queries; request only needed results.
- Search results are excerpts, not authoritative facts. Verify relevant source before editing; preserve test and safety checks.
- No automatic hooks or compression claims. Keep local MCP data/configuration out of Git; never turn on unrestricted shell or network access merely to reduce token usage.
