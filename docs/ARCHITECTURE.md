# Architecture

A modular monolith built as a Cargo workspace. Each layer is its own crate, so the compiler enforces that dependencies point downwards only.

```
composition root   jj-dlp (main.rs, watcher.rs)
presentation       jj-desktop (gui/)    jj-web (web/)
application        jj-app (policy/, resets, changelog)
domains            jj-livestreams       jj-posts
files              jj-files (filemgr/)
execution          jj-engine
foundation         jj-foundation
model and basics   jj-model (api), jj-core
```

## Crates

| Crate | Holds | May use, of the crates here |
|---|---|---|
| `jj-core` | `check_priority`, `checkqueue`, `delay`, `disks`, `experimental`, `logwords`, `netinfo`, `partname`, `password`, `procs` | none |
| `jj-model` | The shared model (imported as `api`) and `reset_rules` | `jj-core` |
| `jj-foundation` | `settings`, `prefs`, `persist`, `perf`, `logfile`, `uilog`, `template`, `layout`, `outpath`, `notify`, `instance`, `crash`, `sites/`, `disabled`, `testutil` | the two above |
| `jj-engine` | The engine (imported as `engine`) | foundation and below |
| `jj-files` | `filemgr/` | engine and below |
| `jj-posts` | `posts/` | `jj-files` and below |
| `jj-livestreams` | `livestreams/` | engine and below |
| `jj-app` | `policy/`, `resets`, `changelog` | domains and below |
| `jj-web` | `web/` | `jj-app` and below |
| `jj-desktop` | `gui/` | `jj-app` and below |
| `jj-dlp` | `main.rs`, `watcher.rs` | all |

Each `lib.rs` imports the lower modules under their own names, so code says `crate::settings` or `crate::posts` whichever crate it is in. Add the `use` there, and the dependency in `Cargo.toml`, when a crate starts using another.

Versions of the app and of every dependency are set once, in the root `Cargo.toml` (`workspace.package`, `workspace.dependencies`). The updater and the crash report read `CARGO_PKG_VERSION`, so every crate takes `version.workspace = true`.

`cfg!(test)` in a lower crate is not set for the tests of the crates above it. The `test-support` feature of `jj-foundation` carries its test-only behaviour to them, and only dev-dependencies turn it on.

| File in `jj-model` | Holds |
|---|---|
| `ids.rs` | Ids and built-in site keys |
| `site.rs` | `Site` and its groups of settings |
| `streamer.rs` | `Streamer`, its options and schedule |
| `settings.rs` | `Settings` and the global settings types |
| `checking.rs` | Check intervals and priority groups |
| `defaults.rs` | What a blank setting falls back to |
| `engine.rs` | `Command`, `Event`, `EngineClient` |
| `rules.rs` | `SiteRules`: the site knowledge the engine is given |
| `runtime.rs` | Statuses, qualities and process information |

Every settings group of `Site` is `#[serde(flatten)]`, so the stored keys are those of the site itself.

## State ownership

New state goes into the struct that owns the subject, not directly onto `Policy` or the GUI's `App`.

`Policy` (`policy/mod.rs`) is the coordinator. It takes commands and messages and passes each to the part that owns the subject.

| `Policy` field | File in `policy/` | Holds |
|---|---|---|
| `rec` | `recording.rs` | Recording control, and the loaded settings |
| `updater` | `updater.rs` | App updates: what is available, the background checks and the downloaded update |
| `posts` | (`jj-posts`) | The Posts monitor |
| `web_server` | `web_server.rs` | The web front end and its status |

`Recording` handles the engine's events and every recording decision. It cannot reach Posts, the updater or the web server.

| `Recording` field | File | Holds |
|---|---|---|
| `parts` | `jj-livestreams` `parts_state.rs` | Splitting recordings into parts |
| `recorders` | `policy/recorder_state.rs` | Recorder processes and their output |
| `chips` | `policy/chips.rs` | Restart, warning and stall chips, and stall restarts |
| `notifier` | `policy/notifier.rs` | Whether a notification is due, its targets and text |
| `evictions` | `jj-livestreams` `evictions.rs` | Recordings stopped for a higher priority |
| `jobs` | `policy/job_channels.rs` | Channels to background tasks |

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

Where one type's methods cover several subjects, the type and its entry points stay in the parent file and each subject has a file in the folder of the same name. The child starts with `use super::*;`. A method it offers to its siblings is `pub(super)`; in `recording/`, where `Policy` calls it too, `pub(in crate::policy)`.

| Parent | Children |
|---|---|
| `posts/monitor.rs` | `checks`, `downloads`, `accounts`, `library` |
| `posts/runner.rs` | `listing`, `download`, `files` |
| `posts/model.rs` | `commands`, `listing` |
| `jj-engine` `lib.rs` | `checks`, `recording`, `setup` |
| `jj-engine` `checker.rs` | `parse`, `gallery` |
| `policy/recording.rs` | `on_engine`, `on_recording`, `on_parts`, `on_notify`, `on_background` |

## Test modules

A large file keeps its tests in `tests.rs` (or `e2e.rs`) in the folder named after it, declared with `#[cfg(test)] mod tests;`. Small ones may stay inline at the end of the file.

## Rules

The compiler enforces the direction between crates. Within a crate, these are kept by review:

- `engine` takes no application decisions and knows no particular site. What depends on a site is passed in as `SiteRules`.
- `policy` does not call `resets`.
- A domain does not use the other domain. `posts` may use `filemgr`.

## Ownership

| Module | Owns |
| --- | --- |
| `api` (`jj-model`) | The stored settings types and the engine contract. No I/O. |
| `engine` | Running checkers and recorders, process health, setup checks, for the settings it is handed. |
| `policy` | Settings edits, when to record, priority, schedules, splits, warnings, notifications, updates. |
| `posts` | Post discovery, the download queue, the library and `posts.json`. |
| `filemgr` | Scanning, sorting, file operations and ffmpeg jobs. |
| `sites` | Built-in Livestreams presets, stream URL rules and the bundled plugins. |
| `prefs` | `gui.json`, read by both front ends. |
| `gui`, `web` | Presentation. They send `PolicyCommand`s and show `PolicyEvent`s. |

## Read model

`policy::Board` holds what the policy layer reports about streamers and sites (status, checks, chips, live times). `posts::PostsBoard` does the same for Posts (sites, library, check progress). Both front ends keep one of each and pass it the events. A new kind of reported state goes there, not into `App` or the web `Snapshot`.

## Livestreams domain

`livestreams/` holds the Livestreams rules and state: admission, decisions, priority, schedules, restarts, stalls, warnings, quality, probing, live history, recording files and part splitting. It sends no commands or events. `policy/recording/` calls it and acts. It also holds the X broadcast parsing (`xbroadcast.rs`) and supplies `site_rules()`.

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

The handlers in `policy/recording/` call them and then act.

## Settings edits

`policy/catalog.rs` changes sites, streamers and their order. They are plain functions on `Settings`; `on_commands.rs` calls them, then saves and applies.

Inside `policy`, `mod.rs` holds the event loop, `on_commands.rs` handles commands and updates, and `recording/` holds the recording handlers.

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
| What a click on a desktop notification does | argument of `notify::deliver` | `policy`, `posts` |
| Somewhere for the Posts monitor to report | `posts::PostsSink` | `policy` |
| A web server for the policy layer to drive | `policy::WebHost` | `web::host`, from `main.rs` |
| Log lines from the startup config resets | argument of `policy::start` | `main.rs` |
| The saved settings | argument of `engine::start`, then `Command::Reload(settings)` | `policy` or `main.rs` |
| Which site loads a live plugin, and how broadcasts are listed | `api::SiteRules` | `livestreams::site_rules()` |
| Whether the web UI's files are there | `gui::Launch::web_bundle_ready` | `web::static_ready`, from `main.rs` |
| Policy events and whether to show the changelog | `gui::Launch` | `main.rs` |

## Processes

A new place that starts a process lists it through `procs` (`register`, or the `output` and `status` helpers), so that the Processes tab shows it. Recorders are tracked by the engine instead. `engine/sampler/tasks.rs` measures the listed processes while the list is watched; they are never written to the pid file.

## Static variables

State that belongs to a component is a field of it. A `static` is used only where one instance per process is the point:

| Where | What | Why it is process-wide |
|---|---|---|
| `settings` | Config folder, the save guard | Set once at launch; every writer must see that saving is paused |
| `posts/store.rs` | The save guard for `posts.json` | As above |
| `disabled` | Sites switched off | Read by every layer on each use |
| `persist`, `perf`, `uilog`, `logfile`, `crash` | Writer thread, counters, logs, session record | One file or thread each; `crash` is reached from the panic hook |
| `experimental`, `disks`, `notify` | Launch flag, space limits, log-once flag | Read from anywhere |
| `checkqueue`, `engine/rates.rs` | Per-website turns and request counts | Livestreams and Posts must share them |
| `filemgr/owners.rs` | Cache of `file_owners.json` | Two caches would overwrite each other |
| `notify.rs` | The registered toast app id (Windows) | The registry entry is written once per process |
| `posts/runner.rs` | Log notes from background downloads | A mailbox the monitor empties |
| `jj-core` `procs.rs` | The processes started other than recorders, and whether they are being shown | Every layer starts processes, and one list has them all |
| `watcher.rs`, `gui` image handles | Signal flag, decoded image cache | Reached from a signal handler or the view functions |
