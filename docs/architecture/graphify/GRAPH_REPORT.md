# Graph Report - NexPad

## Corpus Check
- cluster-only mode — file stats not available

## Summary
- 588 nodes · 1433 edges · 19 communities (18 shown, 1 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 87 edges (avg confidence: 0.75)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `5d4bec30`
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
1. `App` - 38 edges
2. `log()` - 32 edges
3. `main()` - 28 edges
4. `Screen` - 27 edges
5. `Config` - 18 edges
6. `listen()` - 17 edges
7. `muted()` - 17 edges
8. `plan()` - 17 edges
9. `Channel` - 16 edges
10. `Release` - 14 edges

## Surprising Connections (you probably didn't know these)
- `Wizard` --references--> `Screen`  [INFERRED]
  src/editor.rs → src/display.rs
- `App` --references--> `Wizard`  [INFERRED]
  src/main.rs → src/editor.rs
- `App` --references--> `Msg`  [INFERRED]
  src/main.rs → src/pad.rs
- `Msg` --references--> `PreviousWindow`  [INFERRED]
  src/pad.rs → src/shell.rs
- `Rules` --references--> `Screen`  [INFERRED]
  src/session.rs → src/display.rs

## Import Cycles
- 1-file cycle: `src/updates.rs -> src/updates.rs`
- 2-file cycle: `src/audio.rs -> src/config.rs -> src/audio.rs`

## Communities (19 total, 1 thin omitted)

### Community 0 - "Community 0"
Cohesion: 0.05
Nodes (52): change_folder(), copy_default_logs(), DAY, directory(), entries(), Entry, epoch(), identified() (+44 more)

### Community 1 - "Community 1"
Cohesion: 0.11
Nodes (27): title(), App, map(), output(), timing(), Wizard, folder(), label() (+19 more)

### Community 2 - "Community 2"
Cohesion: 0.08
Nodes (29): Attempt, log(), Action, Cancel, Capture, Restore, Watch, big() (+21 more)

### Community 3 - "Community 3"
Cohesion: 0.07
Nodes (29): App, App, changing_profiles_does_not_restore_the_previous_foreground(), Destination, Launcher, Tray, Exit, Dismiss (+21 more)

### Community 4 - "Community 4"
Cohesion: 0.08
Nodes (35): main(), activate(), BACK, choose_folder(), CLASS, close(), dismiss_overlay(), existing() (+27 more)

### Community 5 - "Community 5"
Cohesion: 0.07
Nodes (23): current(), defaults(), devices(), endpoint(), fade(), list(), mute(), peak() (+15 more)

### Community 6 - "Community 6"
Cohesion: 0.07
Nodes (15): Endpoint, align(), Config, DisplayRoles, manual_roles_survive_a_changed_inventory(), presets(), Profile, screen() (+7 more)

### Community 7 - "Community 7"
Cohesion: 0.12
Nodes (32): active(), apply(), assign(), check(), compatible(), correct(), Desktop, devices() (+24 more)

### Community 8 - "Community 8"
Cohesion: 0.12
Nodes (17): Asset, Channel, .ALL, Dev, Main, Test, check(), DATA_ROOT_MINIMUM (+9 more)

### Community 9 - "Community 9"
Cohesion: 0.09
Nodes (26): runs-on, steps, GH_TOKEN, jobs, build, release, name, on (+18 more)

### Community 10 - "Community 10"
Cohesion: 0.11
Nodes (9): DOWN, LEFT, legacy(), no_repeats(), Pad, PS, RIGHT, UP (+1 more)

### Community 11 - "Community 11"
Cohesion: 0.23
Nodes (4): Icons, Item, read_desktop(), view()

### Community 12 - "Community 12"
Cohesion: 0.24
Nodes (9): battery(), decode(), inventory_xinput(), KEYS, Pads, read(), shoulders_do_not_include_stick_or_trigger_noise(), Sample (+1 more)

### Community 13 - "Community 13"
Cohesion: 0.24
Nodes (6): hold_does_not_transfer_across_controllers(), Input, open_choose_tv_then_reopen_with_game_input(), pad(), Source, Native

### Community 14 - "Community 14"
Cohesion: 0.33
Nodes (8): Msg, Disconnected, Info, Key, Open, Progress, Raw, SettingsKey

### Community 15 - "Community 15"
Cohesion: 0.29
Nodes (6): listen(), mapped(), rumble(), playstation(), Mapped, wake_menu()

### Community 16 - "Community 16"
Cohesion: 0.33
Nodes (6): Cmd, Config, Menu, Record, Rumble, Settings

### Community 17 - "Community 17"
Cohesion: 0.50
Nodes (4): Hold, matches_chord(), owner_is_not_stolen_by_another_pad(), select()

## Knowledge Gaps
- **23 isolated node(s):** `Disconnected`, `Config`, `Menu`, `Record`, `Rumble` (+18 more)
  These have ≤1 connection - possible missing edges. (Counts symbols only; 150 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **1 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `log()` connect `Community 2` to `Community 0`, `Community 1`, `Community 3`, `Community 4`, `Community 5`, `Community 6`, `Community 7`, `Community 10`, `Community 15`?**
  _High betweenness centrality (0.240) - this node is a cross-community bridge._
- **Are the 10 inferred relationships involving `App` (e.g. with `Route` and `Router`) actually correct?**
  _`App` has 10 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Disconnected`, `Config`, `Menu` to the rest of the system?**
  _23 weakly-connected nodes found - possible missing edges._
- **Should `Community 0` be split into smaller, more focused modules?**
  _Cohesion score 0.05081081081081081 - nodes in this community are weakly interconnected._
- **Why does `App` connect `Community 3` to `Community 1`, `Community 2`, `Community 5`, `Community 6`, `Community 7`, `Community 8`, `Community 10`, `Community 14`?**
  _High betweenness centrality (0.101) - this node is a cross-community bridge._
- **Are the 23 inferred relationships involving `log()` (e.g. with `router()` and `apply()`) actually correct?**
  _`log()` has 23 INFERRED edges - model-reasoned connections that need verification._
- **Should `Community 1` be split into smaller, more focused modules?**
  _Cohesion score 0.10647307924984876 - nodes in this community are weakly interconnected._