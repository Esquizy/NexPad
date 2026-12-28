---
name: nexpad-graphify
description: Navigate NexPad's Rust architecture, locate symbols and callers, or inspect a cross-module change with a local code-only Graphify map.
---

# NexPad Graphify
Use the graph only if it reduces source reading. For a known file or simple edit, use normal search instead. Read the actual Rust code and callers before edits; inferred edges are hints, not proof.

The repository snapshot is `docs/architecture/graphify/graph.json`. Check its built_at_commit / report against the relevant source changes, not merely a documentation-only commit. For precise navigation use `graphify def restore_pc --graph docs/architecture/graphify/graph.json`; `callers`, `callees`, and `outline` are similarly cheap. For a wider question use a specific seed and `--budget 500 --depth 1`. Don't load the entire graph or report into model context.

Use `graphifyy==0.9.137` (official PyPI package, CLI `graphify`), from PATH or an explicit locally installed executable. If absent, use source search rather than install without permission. Refresh with `scripts/update-graph.ps1` after source changes when maintaining the graph; no API, semantic extraction, cloud indexing, automatic hooks or global configuration. Never include private data, binaries, logs, build outputs or untracked personal files. Review generated content before sharing.

On Windows with a project-local installation, use .nexpad-tools/graphify.cmd when present; no global PATH change is needed.
