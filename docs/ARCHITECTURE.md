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
| `updater` | `updater.rs` | App updates: what is available and the background checks and downloads |
| `chips` | `chips.rs` | Restart, warning and stall chips, and stall restarts |
| `notifier` | `notifier.rs` | Whether a notification is due, its targets and text |
| `evictions` | `evictions.rs` | Recordings stopped for a higher priority |
| `web_server` | `web_server.rs` | The web front end and its status |
| `jobs` | `job_channels.rs` | Channels to background tasks |

| `App` field | File in `gui/` | Holds |
|---|---|---|
| `board` | `policy/board.rs` | Live state of streamers and sites |
| `site_form` | `site_form.rs` | The Livestreams site settings screen |
| `streamer_form` | `streamer_form.rs` | Adding streamers and their settings popups |
| `appearance` | `appearance.rs` | Sizes, scale, outlines, name length |
| `display_prefs` | `display_prefs.rs` | Window size and rendering |
| `disk_panel` | `disk_panel.rs` | Drives and low-space limits |
| `global_drafts` | `global_drafts.rs` | Settings for every site, while being edited |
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
| `General` | `global_drafts.rs` | `GlobalDrafts::update` |
| `Site` | `site_form.rs` | `SiteForm::update` |
| `Streamer` | `streamer_form.rs` | `StreamerForm::update` |

A handler on a screen component changes only that component. When `App` has to act, the component's `update` returns what is needed: a `PolicyCommand`, or for the Livestreams and global settings screens a `Reply` holding commands and a task, which `App::act` carries out. A component follows a settings change in its own `sync`. What two components must agree on is handled in `reducer.rs`.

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
| `sites` | Built-in Livestreams presets and stream URL rules. |
| `prefs` | `gui.json`, read by both front ends. |
| `gui`, `web` | Presentation. They send `PolicyCommand`s and show `PolicyEvent`s. |

## Read model

`policy::Board` holds what the policy layer reports about streamers and sites (status, checks, chips, live times). `posts::PostsBoard` does the same for Posts (sites, library, check progress). Both front ends keep one of each and pass it the events. A new kind of reported state goes there, not into `App` or the web `Snapshot`.

## Rules without side effects

Decisions are kept apart from the code that acts on them, so they can be tested without the policy loop:

- `policy/admission.rs`: who may record under the priority order and limit, and whether that starts or stops a recording.
- `policy/schedule.rs` `take_due`: which schedules have come due.
- `policy/parts_state.rs` `next_part`: which part number a starting recorder writes.

`on_recording.rs` and `on_parts.rs` call them and then act.

## Settings edits

`policy/catalog.rs` changes sites, streamers and their order. They are plain functions on `Settings`; `on_commands.rs` calls them, then saves and applies.

Inside `policy`, `mod.rs` holds the state and event loop; `on_commands`, `on_engine`, `on_recording`, `on_parts`, `on_notify` and `on_background` hold the handlers.

## What is passed in

Where a lower layer needs something from a higher one, the higher one supplies it:

| Need | Supplied as | By |
| --- | --- | --- |
| Tools the Posts sites need, for the engine's setup checks | `api::ToolNeedsSource`, `Command::ToolNeedsChanged` | `posts::tool_needs_from_disk`, `posts::tool_needs` |
| Somewhere for the Posts monitor to report | `posts::PostsSink` | `policy` |
| A web server for the policy layer to drive | `policy::WebHost` | `web::host`, from `main.rs` |
| Log lines from the startup config resets | argument of `policy::start` | `main.rs` |
