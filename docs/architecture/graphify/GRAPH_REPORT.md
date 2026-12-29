# Graph Report - NexPad

## Corpus Check
- cluster-only mode — file stats not available

## Summary
- 675 nodes · 1731 edges · 19 communities (17 shown, 2 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 98 edges (avg confidence: 0.76)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `46cdb5f7`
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
- Community 18

## God Nodes (most connected - your core abstractions)
1. `App` - 38 edges
2. `log()` - 32 edges
3. `main()` - 31 edges
4. `Screen` - 27 edges
5. `invalid()` - 20 edges
6. `pin_directory()` - 19 edges
7. `Config` - 18 edges
8. `Channel` - 18 edges
9. `listen()` - 17 edges
10. `plan()` - 17 edges

## Surprising Connections (you probably didn't know these)
- `output()` --references--> `Endpoint`  [INFERRED]
  src/editor.rs → src/audio.rs
- `Config` --references--> `Channel`  [INFERRED]
  src/config.rs → src/updates.rs
- `timing()` --references--> `Device`  [INFERRED]
  src/editor.rs → src/display.rs
- `map()` --references--> `Screen`  [INFERRED]
  src/editor.rs → src/display.rs
- `timing()` --references--> `Screen`  [INFERRED]
  src/editor.rs → src/display.rs

## Import Cycles
- 1-file cycle: `src/updates.rs -> src/updates.rs`
- 2-file cycle: `src/audio.rs -> src/config.rs -> src/audio.rs`

## Communities (19 total, 2 thin omitted)

### Community 0 - "Community 0"
Cohesion: 0.07
Nodes (54): allowed(), apply(), autostart(), can_replace(), can_replace_known(), check_install_root(), delete_checked(), digest() (+46 more)

### Community 1 - "Community 1"
Cohesion: 0.07
Nodes (45): Endpoint, align(), Config, DisplayRoles, manual_roles_survive_a_changed_inventory(), presets(), Profile, screen() (+37 more)

### Community 2 - "Community 2"
Cohesion: 0.06
Nodes (48): change_folder(), copy_default_logs(), DAY, directory(), entries(), Entry, epoch(), identified() (+40 more)

### Community 3 - "Community 3"
Cohesion: 0.07
Nodes (29): log(), App, App, changing_profiles_does_not_restore_the_previous_foreground(), Destination, Launcher, Tray, Exit (+21 more)

### Community 4 - "Community 4"
Cohesion: 0.07
Nodes (42): main(), activate(), available_window(), BACK, choose_folder(), CLASS, close(), dialog() (+34 more)

### Community 5 - "Community 5"
Cohesion: 0.07
Nodes (28): Attempt, Action, Cancel, Capture, Restore, Watch, big(), capture_positions() (+20 more)

### Community 6 - "Community 6"
Cohesion: 0.12
Nodes (29): title(), App, map(), output(), timing(), Wizard, folder(), action() (+21 more)

### Community 7 - "Community 7"
Cohesion: 0.08
Nodes (20): Answer, OVERLAY, UPDATES_TAB, Asset, Channel, .ALL, Dev, Main (+12 more)

### Community 8 - "Community 8"
Cohesion: 0.07
Nodes (23): current(), defaults(), devices(), endpoint(), fade(), list(), mute(), peak() (+15 more)

### Community 9 - "Community 9"
Cohesion: 0.08
Nodes (29): runs-on, steps, GH_TOKEN, jobs, build, release, name, on (+21 more)

### Community 10 - "Community 10"
Cohesion: 0.10
Nodes (10): DOWN, label(), LEFT, legacy(), no_repeats(), Pad, PS, RIGHT (+2 more)

### Community 11 - "Community 11"
Cohesion: 0.22
Nodes (9): battery(), decode(), inventory_xinput(), KEYS, Pads, read(), shoulders_do_not_include_stick_or_trigger_noise(), Sample (+1 more)

### Community 12 - "Community 12"
Cohesion: 0.23
Nodes (4): Icons, Item, read_desktop(), view()

### Community 13 - "Community 13"
Cohesion: 0.24
Nodes (9): Hold, Input, listen(), matches_chord(), Info, SettingsKey, rumble(), owner_is_not_stolen_by_another_pad() (+1 more)

### Community 14 - "Community 14"
Cohesion: 0.31
Nodes (9): hold_does_not_transfer_across_controllers(), Msg, Disconnected, Key, Open, Progress, Raw, open_choose_tv_then_reopen_with_game_input() (+1 more)

### Community 15 - "Community 15"
Cohesion: 0.22
Nodes (5): mapped(), playstation(), Source, Mapped, Native

### Community 16 - "Community 16"
Cohesion: 0.33
Nodes (6): Cmd, Config, Menu, Record, Rumble, Settings

## Knowledge Gaps
- **27 isolated node(s):** `Data`, `Journal`, `Program`, `Shortcut`, `Disconnected` (+22 more)
  These have ≤1 connection - possible missing edges. (Counts symbols only; 171 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **2 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `log()` connect `Community 3` to `Community 1`, `Community 2`, `Community 4`, `Community 5`, `Community 6`, `Community 7`, `Community 8`, `Community 10`, `Community 13`?**
  _High betweenness centrality (0.199) - this node is a cross-community bridge._
- **Are the 10 inferred relationships involving `App` (e.g. with `Route` and `Router`) actually correct?**
  _`App` has 10 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Data`, `Journal`, `Program` to the rest of the system?**
  _27 weakly-connected nodes found - possible missing edges._
- **Should `Community 0` be split into smaller, more focused modules?**
  _Cohesion score 0.06944444444444445 - nodes in this community are weakly interconnected._
- **Why does `App` connect `Community 3` to `Community 1`, `Community 5`, `Community 6`, `Community 7`, `Community 8`, `Community 10`, `Community 14`?**
  _High betweenness centrality (0.078) - this node is a cross-community bridge._
- **Are the 23 inferred relationships involving `log()` (e.g. with `router()` and `apply()`) actually correct?**
  _`log()` has 23 INFERRED edges - model-reasoned connections that need verification._
- **Should `Community 1` be split into smaller, more focused modules?**
  _Cohesion score 0.06812291743798593 - nodes in this community are weakly interconnected._