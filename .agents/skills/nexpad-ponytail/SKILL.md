---
name: nexpad-ponytail
description: Keep NexPad coding changes small and complete using the conservative Ponytail approach without reducing correctness, test coverage, or security.
license: MIT
---

# NexPad Ponytail (conservative)
Adapted from DietrichGebert/ponytail at c01848810e995f356b91dfcf5d1d24fa8c5dda67. See LICENSE. No lifecycle hooks or global rules.

Use the least new code that fully solves the requested task:
1. Trace affected code, callers, tests and config. Reuse an existing helper/pattern first, then standard library/platform capabilities, then existing dependencies. Add a dependency or abstraction only for a demonstrated need.
2. Keep the diff focused; prefer deleting redundant code over adding generic wrappers. Do not invent options or features. If the task is broad, preserve requested behavior and mention the smallest defensible scope.
3. For nontrivial changes, preserve existing validation and error handling and add or run relevant targeted checks; verify through the actual entry point where possible. Do not cut tests, security, accessibility, diagnostics, display/audio/session restoration or hardware calibration to save time. Keep public behavior intact.
4. Report briefly: changed, verified, unverified/risks. Never claim measured savings without evidence.

This is a coding/review workflow, not a writing persona or a license to bypass user approval. Existing project rules take priority. For a trivial or non-code task, do not load this skill.
