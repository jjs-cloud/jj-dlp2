# Architecture

A modular monolith: the app crate, `crates/jj-model` and `crates/jj-core`, with dependencies that point downwards only. The diagram includes the modules of all three.

```
composition root   main.rs, watcher.rs
presentation       gui/            web/
application        policy/         resets.rs, changelog.rs
domains            posts/          filemgr/
execution          engine/
foundation         api (the jj-model crate), settings, persist, sites/, prefs, reset_rules, notify, logwords, uilog,
                   layout, outpath, partname, disks, disabled, checkqueue, check_priority, delay, password, netinfo,
                   instance, crash, perf, experimental
```

## Crates

`crates/jj-core` holds `check_priority`, `checkqueue`, `delay`, `disks`, `experimental`, `logwords`, `netinfo`, `partname` and `password`.

`crates/jj-model` holds the shared model, which the app imports as `api`, and `reset_rules`. It may use `jj-core`.

| File in `jj-model` | Holds |
|---|---|
| `ids.rs` | Ids and built-in site keys |
| `site.rs` | `Site` and its groups of settings |
| `streamer.rs` | `Streamer`, its options and schedule |
| `settings.rs` | `Settings` and the global settings types |
| `checking.rs` | Check intervals and priority groups |
| `defaults.rs` | What a blank setting falls back to |
| `engine.rs` | `Command`, `Event`, `EngineClient` |
| `runtime.rs` | Statuses, qualities and process information |

Neither crate can name the app, so the compiler enforces that direction.

## State ownership

New state goes into the struct that owns the subject, not directly onto `Policy` or the GUI's `App`.

| `Policy` field | File in `policy/` | Holds |
|---|---|---|
| `parts` | `parts_state.rs` | Splitting recordings into parts |
| `recorders` | `recorder_state.rs` | Recorder processes and their output |
| `chips` | `chips.rs` | Restart, warning and stall chips, and stall restarts |
| `notifier` | `notifier.rs` | Whether a notification is due, its targets and text |
| `evictions` | `evictions.rs` | Recordings stopped for a higher priority |
| `updater` | `updater_state.rs` | App updates |
| `web_server` | `web_server.rs` | The web front end and its status |
| `jobs` | `job_channels.rs` | Channels to background tasks |

| `App` field | File in `gui/` | Holds |
|---|---|---|
| `appearance` | `appearance.rs` | Sizes, scale, outlines, name length |
| `display_prefs` | `display_prefs.rs` | Window size and rendering |
| `disk_panel` | `disk_panel.rs` | Drives and low-space limits |
| `global_drafts` | `global_drafts.rs` | Global settings being edited |
| `log_panel` | `log_panel.rs` | Log tab |
| `updates` | `update_panel.rs` | Updater |
| `web_panel` | `web_panel.rs` | Web UI settings |

## Screen components in the GUI

`Msg` carries one enum per screen area. A new message goes into the enum of its area, not onto `Msg`.

| `Msg` variant | File in `gui/` | Handled by |
|---|---|---|
| `Disk` | `disk_panel.rs` | `DiskPanel::update` |
| `Web` | `web_panel.rs` | `WebPanel::update` |
| `LogPanel` | `log_panel.rs` | `LogPanel::update` |
| `Updater` | `update_panel.rs` | `UpdatePanel::update` |
| `Look` | `look.rs` | `App::look_update` |
| `Window` | `window_fit.rs` | `App::window_update` |
| `General` | `general_actions.rs` | `App::general_update` |
| `Site` | `site_actions.rs` | `App::site_update` |
| `Streamer` | `streamer_actions.rs` | `App::streamer_update` |

A handler on a panel changes only that panel. When `App` has to act (send a command, save shared settings), the panel's `update` returns what is needed. A handler on `App` is used where the state is still shared; moving that state into a panel is the next step.

## Test modules

A large file keeps its tests in `tests.rs` (or `e2e.rs`) in the folder named after it, declared with `#[cfg(test)] mod tests;`. Small ones may stay inline at the end of the file.

## Rules

`src/architecture_tests.rs` checks these on every `cargo test`.

- Foundation and `engine` name no domain, application or presentation module.
- `filemgr` names nothing above itself and not `posts`.
- `posts` names no application or presentation module. It may use `filemgr`.
- `policy` names no presentation module and not `resets`.
- `resets` and `changelog` name no presentation module.
- `web` does not name `gui`.

The test looks at `crate::` paths outside test modules. It cannot see `super::` paths that climb out of a module, so do not use them for that.

## Ownership

| Module | Owns |
| --- | --- |
| `api` (`jj-model`) | The stored settings types and the engine contract. No I/O. |
| `engine` | Running checkers and recorders, process health, setup checks. It takes no application decisions. |
| `policy` | Settings edits, when to record, priority, schedules, splits, warnings, notifications, updates. |
| `posts` | Post discovery, the download queue, the library and `posts.json`. |
| `filemgr` | Scanning, sorting, file operations and ffmpeg jobs. |
| `sites` | The new-site model, built-in Livestreams presets and stream URL rules. |
| `prefs` | `gui.json`, read by both front ends. |
| `gui`, `web` | Presentation. They send `PolicyCommand`s and show `PolicyEvent`s. |

Inside `policy`, `mod.rs` holds the state and event loop; `on_commands`, `on_engine`, `on_recording`, `on_parts`, `on_notify` and `on_background` hold the handlers.

## What is passed in

Where a lower layer needs something from a higher one, the higher one supplies it:

| Need | Supplied as | By |
| --- | --- | --- |
| Tools the Posts sites need, for the engine's setup checks | `api::ToolNeedsSource`, `Command::ToolNeedsChanged` | `posts::tool_needs_from_disk`, `posts::tool_needs` |
| Somewhere for the Posts monitor to report | `posts::PostsSink` | `policy` |
| A web server for the policy layer to drive | `policy::WebHost` | `web::host`, from `main.rs` |
| Log lines from the startup config resets | argument of `policy::start` | `main.rs` |
