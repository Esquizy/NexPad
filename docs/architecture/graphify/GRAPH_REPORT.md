# Graph Report - NexPad

## Corpus Check
- cluster-only mode — file stats not available

## Summary
- 496 nodes · 1189 edges · 19 communities (18 shown, 1 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 74 edges (avg confidence: 0.76)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `e8d92214`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `scripts/update-graph.ps1` after committed source changes (no API cost).

## Community Hubs (Navigation)
- Community 0
- Community 1
- Community 2
- Community 3
- Community 4
- Community 5
- Community 6
- Community 7
- Community 8
- Community 9
- Community 10
- Community 11
- Community 12
- Community 13
- Community 14
- Community 15
- Community 16
- Community 17
- Community 18

## God Nodes (most connected - your core abstractions)
1. `App` - 35 edges
2. `log()` - 31 edges
3. `Screen` - 27 edges
4. `main()` - 24 edges
5. `plan()` - 17 edges
6. `Config` - 14 edges
7. `listen()` - 14 edges
8. `Device` - 13 edges
9. `muted()` - 13 edges
10. `apply()` - 12 edges

## Surprising Connections (you probably didn't know these)
- `screens()` --references--> `Device`  [INFERRED]
  src/editor.rs → src/display.rs
- `timing()` --references--> `Device`  [INFERRED]
  src/editor.rs → src/display.rs
- `map()` --references--> `Screen`  [INFERRED]
  src/editor.rs → src/display.rs
- `screens()` --references--> `Screen`  [INFERRED]
  src/editor.rs → src/display.rs
- `timing()` --references--> `Screen`  [INFERRED]
  src/editor.rs → src/display.rs

## Import Cycles
- 1-file cycle: `src/updates.rs -> src/updates.rs`
- 2-file cycle: `src/config.rs -> src/main.rs -> src/config.rs`
- 2-file cycle: `src/audio.rs -> src/config.rs -> src/audio.rs`
- 3-file cycle: `src/audio.rs -> src/config.rs -> src/main.rs -> src/audio.rs`

## Communities (19 total, 1 thin omitted)

### Community 0 - "Community 0"
Cohesion: 0.08
Nodes (38): Config, presets(), screens_title(), active(), apply(), assign(), check(), compatible() (+30 more)

### Community 1 - "Community 1"
Cohesion: 0.08
Nodes (28): Attempt, Action, Cancel, Capture, Restore, Watch, big(), capture_positions() (+20 more)

### Community 2 - "Community 2"
Cohesion: 0.09
Nodes (21): read(), log(), App, App, changing_profiles_does_not_restore_the_previous_foreground(), Destination, Launcher, Tray (+13 more)

### Community 3 - "Community 3"
Cohesion: 0.07
Nodes (33): current(), file(), main(), available_window(), BACK, CLASS, close(), dismiss_overlay() (+25 more)

### Community 4 - "Community 4"
Cohesion: 0.12
Nodes (29): title(), align(), screen(), App, map(), output(), screens(), timing() (+21 more)

### Community 5 - "Community 5"
Cohesion: 0.07
Nodes (23): defaults(), devices(), Endpoint, endpoint(), fade(), list(), mute(), peak() (+15 more)

### Community 6 - "Community 6"
Cohesion: 0.08
Nodes (13): Answer, inventory(), OVERLAY, Asset, check(), download(), Handle, install() (+5 more)

### Community 7 - "Community 7"
Cohesion: 0.09
Nodes (26): runs-on, steps, GH_TOKEN, jobs, build, release, name, on (+18 more)

### Community 8 - "Community 8"
Cohesion: 0.12
Nodes (9): DOWN, label(), LEFT, legacy(), no_repeats(), PS, RIGHT, UP (+1 more)

### Community 9 - "Community 9"
Cohesion: 0.23
Nodes (4): Icons, Item, read_desktop(), view()

### Community 10 - "Community 10"
Cohesion: 0.24
Nodes (9): battery(), decode(), inventory_xinput(), KEYS, Pads, read(), shoulders_do_not_include_stick_or_trigger_noise(), Sample (+1 more)

### Community 11 - "Community 11"
Cohesion: 0.24
Nodes (10): Row, Back, Close, Mic, Mute, Output, Pick, Profile (+2 more)

### Community 12 - "Community 12"
Cohesion: 0.24
Nodes (5): append(), init(), LIMIT, LOCK, rotates_and_sanitizes()

### Community 13 - "Community 13"
Cohesion: 0.31
Nodes (9): hold_does_not_transfer_across_controllers(), Msg, Disconnected, Key, Open, Progress, Raw, open_choose_tv_then_reopen_with_game_input() (+1 more)

### Community 14 - "Community 14"
Cohesion: 0.22
Nodes (5): mapped(), playstation(), Source, Mapped, Native

### Community 15 - "Community 15"
Cohesion: 0.25
Nodes (6): Cmd, Config, Menu, Record, Rumble, Pad

### Community 16 - "Community 16"
Cohesion: 0.38
Nodes (5): Input, listen(), Info, rumble(), wake_menu()

### Community 17 - "Community 17"
Cohesion: 0.50
Nodes (4): Hold, matches_chord(), owner_is_not_stolen_by_another_pad(), select()

## Knowledge Gaps
- **19 isolated node(s):** `Cancel`, `Restore`, `Back`, `Close`, `Mic` (+14 more)
  These have ≤1 connection - possible missing edges. (Counts symbols only; 120 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **1 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `log()` connect `Community 2` to `Community 0`, `Community 1`, `Community 3`, `Community 4`, `Community 5`, `Community 6`, `Community 8`, `Community 12`, `Community 16`?**
  _High betweenness centrality (0.220) - this node is a cross-community bridge._
- **Are the 8 inferred relationships involving `App` (e.g. with `Route` and `Router`) actually correct?**
  _`App` has 8 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Cancel`, `Restore`, `Back` to the rest of the system?**
  _19 weakly-connected nodes found - possible missing edges._
- **Should `Community 0` be split into smaller, more focused modules?**
  _Cohesion score 0.0825136612021858 - nodes in this community are weakly interconnected._
- **Why does `App` connect `Community 2` to `Community 0`, `Community 1`, `Community 4`, `Community 5`, `Community 6`, `Community 15`?**
  _High betweenness centrality (0.091) - this node is a cross-community bridge._
- **Are the 22 inferred relationships involving `log()` (e.g. with `router()` and `apply()`) actually correct?**
  _`log()` has 22 INFERRED edges - model-reasoned connections that need verification._
- **Should `Community 1` be split into smaller, more focused modules?**
  _Cohesion score 0.07532467532467532 - nodes in this community are weakly interconnected._