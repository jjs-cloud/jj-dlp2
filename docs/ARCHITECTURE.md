# Architecture

A modular monolith: the app crate and the library crates under `crates/`, with dependencies that point downwards only. The diagram includes the modules of all of them.

```
composition root   main.rs, watcher.rs
presentation       gui/            web/
application        policy/         resets.rs, changelog.rs
domains            livestreams/    posts/          filemgr/
execution          engine (the jj-engine crate)
foundation         jj-foundation: settings, persist, perf, logfile, template, sites/, disabled
                   jj-model (api), jj-core, and in the app crate: prefs, reset_rules, notify,
                   logwords, uilog, layout, outpath, partname, disks, checkqueue, check_priority, delay,
                   password, netinfo, instance, crash, experimental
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

`crates/jj-foundation` holds `settings`, `persist`, `perf`, `logfile`, `template`, `sites/`, `disabled` and, for tests, `testutil`.

`crates/jj-engine` holds the engine, which the app imports as `engine`.

No library crate can name the app, so the compiler enforces that direction. The `test-support` feature of `jj-foundation` carries its test-only behaviour to the tests of the crates above it, because `cfg!(test)` in a lower crate is not set for them. Only dev-dependencies turn the feature on.

Every settings group of `Site` is `#[serde(flatten)]`, so the stored keys are those of the site itself.

## State ownership

New state goes into the struct that owns the subject, not directly onto `Policy` or the GUI's `App`.

| `Policy` field | File in `policy/` | Holds |
|---|---|---|
| `parts` | `parts_state.rs` | Splitting recordings into parts |
| `recorders` | `recorder_state.rs` | Recorder processes and their output |
| `updater` | `updater.rs` | App updates: what is available and the background checks and downloads |
| `chips` | `chips.rs` | Restart, warning and stall chips, and stall restarts |
| `notifier` | `notifier.rs` | Whether a notification is due, its targets and text |
| `evictions` | `livestreams/evictions.rs` | Recordings stopped for a higher priority |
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
| `General` | `global_drafts.rs` | `GlobalDrafts::update` |
| `Site` | `site_form.rs` | `SiteForm::update` |
| `Streamer` | `streamer_form.rs` | `StreamerForm::update` |
| `Files` | `files.rs` | `FilesState::update`, given a `FilesContext` |
| `Posts` | `posts.rs` | `PostsState::update` |
| `Priority` | `priority.rs` | `PriorityState::update` |
| `Logs` | `logs.rs` | `LogsState::update`; `App::logs_update` for the log switches, which change other screens' drafts |
| `Frequency` | `frequency.rs` | `App::frequency_update`, as every row belongs to another screen |
| `Look` | `look.rs` | `App::look_update` for the theme and log length, else `Appearance::update` |
| `Window` | `window_fit.rs` | `DisplayPrefs::update` for the switches; `App::window_update` fits the window to the monitor |

A handler on a screen component changes only that component. When `App` has to act, the component's `update` returns what is needed: a `PolicyCommand`, or a `Reply` holding commands, a task and lines for the Log tab, which `App::act` carries out. What a component reads from elsewhere is passed in. A component follows a settings change in its own `sync`. What two components must agree on is handled in `reducer.rs` or in the `App` method that calls the component.

## Large modules

Where one type's methods cover several subjects, the type and its entry points stay in the parent file and each subject has a file in the folder of the same name. The child starts with `use super::*;`. A method it offers to its siblings is `pub(super)`.

| Parent | Children |
|---|---|
| `posts/monitor.rs` | `checks`, `downloads`, `accounts`, `library` |
| `posts/runner.rs` | `listing`, `download`, `files` |
| `posts/model.rs` | `commands`, `listing` |
| `jj-engine` `lib.rs` | `checks`, `recording`, `setup` |
| `jj-engine` `checker.rs` | `parse`, `gallery` |

## Test modules

A large file keeps its tests in `tests.rs` (or `e2e.rs`) in the folder named after it, declared with `#[cfg(test)] mod tests;`. Small ones may stay inline at the end of the file.

## Rules

`src/architecture_tests.rs` checks these on every `cargo test`.

- Foundation and `engine` name no domain, application or presentation module.
- Foundation does not name `engine` either.
- A domain names no application or presentation module, and no other domain, except that `posts` may use `filemgr`.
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

## Livestreams domain

`livestreams/` holds the Livestreams rules and state: admission, decisions, priority, schedules, restarts, stalls, warnings, quality, probing, live history, recording files and part splitting. It sends no commands or events. `policy/` calls it and acts.

## Recorder output

`engine::matcher` matches each line against the site's patterns. `Event::Matched` reports the matches, which `policy` counts against the live span. `Event::Output` says that lines wait in `api::OutputTail`, which a front end takes from.

## Events and state

The engine reports what happened and how things are as separate events. `RecordingStarted`, `StopRequested` and `RecordingEnded` say what happened, and each must be delivered. `StreamerStatus` and `ProcessUpdate` say how things are now. Do not work out a start or an end by comparing statuses.

## Channels

- Checker output is bounded: a full queue pauses the pipe readers, so no line is lost.
- Recorder output waits in `api::OutputTail`, which keeps the newest 1,000 lines per recorder. Pattern matches add up behind one report.
- Command, event and job channels are unbounded. They carry little traffic, so they grow only if the receiver has stopped working, and a sender that waited could deadlock two parts that send to each other.

## Files in use

`filemgr::claims::FileClaims` records which files have a job or deletion in progress. Both front ends get it from `PolicyClient::file_claims` and claim a file before changing it.

## Rules without side effects

Decisions are kept apart from the code that acts on them, so they can be tested without the policy loop:

- `livestreams/admission.rs`: who may record under the priority order and limit, and whether that starts or stops a recording.
- `livestreams/schedule.rs` `take_due`: which schedules have come due.
- `livestreams/parts_state.rs` `next_part`: which part number a starting recorder writes.
- `livestreams/segments.rs` `plan`: when a recording splits into its next part.
- `livestreams/check_rules.rs`: what a check result closes off, when a new live span is announced and what a restart does to the quick check.
- `policy/notifier.rs` `live_plan`: whether a live notification goes out now or waits for the file to grow.

The `on_*.rs` handlers call them and then act.

## Settings edits

`policy/catalog.rs` changes sites, streamers and their order. They are plain functions on `Settings`; `on_commands.rs` calls them, then saves and applies.

Inside `policy`, `mod.rs` holds the state and event loop; `on_commands`, `on_engine`, `on_recording`, `on_parts`, `on_notify` and `on_background` hold the handlers.

## Web server

| File in `web/` | Holds |
|---|---|
| `server.rs` | The listener, authentication, the same-origin check and routing |
| `http.rs` | Responses, request bodies, media with byte ranges and the static export |
| `posts_api.rs` | The Posts status and actions |
| `live.rs` | The Livestreams status and streamer actions |
| `files.rs` | The file list and file actions |
| `hls.rs` | Stream playlists and segments |

## What is passed in

Where a lower layer needs something from a higher one, the higher one supplies it:

| Need | Supplied as | By |
| --- | --- | --- |
| Tools the Posts sites need, for the engine's setup checks | `api::ToolNeedsSource`, `Command::ToolNeedsChanged` | `posts::tool_needs_from_disk`, `posts::tool_needs` |
| Somewhere for the Posts monitor to report | `posts::PostsSink` | `policy` |
| A web server for the policy layer to drive | `policy::WebHost` | `web::host`, from `main.rs` |
| Log lines from the startup config resets | argument of `policy::start` | `main.rs` |
