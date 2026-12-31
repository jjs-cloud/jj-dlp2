# jj-dlp

A desktop app written in Rust that watches streamers with [yt-dlp](https://github.com/yt-dlp/yt-dlp) and automatically records them when they go live. Runs on Windows, Linux and macOS.

## Features

### Monitoring

- One checker per site
    - All of a site's streamers are checked in one yt-dlp call for each check frequency, so a site has up to five checks (see [Streamer settings](#streamer-settings))
    - Frequency check group - The streamers of one site that have the same check frequency, which are checked together in one call. Its name is the site and the level, for example `Twitch – Highest`. The live lane of a site is named `<site> – Live`, and an account's check on the Posts tab is named after its site, level and account, for example `X posts – Normal (<username>)`
    - A check has no time limit as a whole, so a site with many streamers can take a long time. The checker is stopped only when it prints nothing for 120 seconds. The streamers it had already finished are kept, and the ones it had not reached are left as they were (see [Problems](#problems))
- Check interval - How often to run the yt-dlp checker command for that site, counted from when the previous check has finished. Each site has one value for each check frequency: **Highest**, **High**, **Normal**, **Low** and **Lowest**. A streamer or account has one frequency and starts at **Normal**
    - One check at a time - Livestream and Posts checks of the same website (matched by the host of the site's URL template, for example `twitch.tv`) run one after another instead of together. A waiting check with a higher frequency goes first, and a check that has waited longer than its own interval counts as one frequency level higher. Quick checks, the check made when **Record** is turned on, an account's refresh button and the check made when an account is added are not held back
        - Waiting warning - While a frequency check group is waiting for the check of another group on the same website, the check interval button of each of its streamers that is not live has a pulsing dark red outline, and the **Check frequency** popup shows `warning: waiting on <group name>`. On the Posts tab, an account whose scheduled check is waiting has the same outline in the sidebar, and its settings popup shows the same warning. A group, or an account, is only reported as waiting after it has finished its first check since it was created or jj-dlp started, so the checks that all ask for a website's turn at launch show nothing. The outline and the warning go away as soon as the check starts. They do not depend on **Outline the streamer being checked** or **Outline the account being checked on Posts**, and the pulse is steady while animations are off
- Checker command - The yt-dlp arguments or options to pass when checking for livestreams. Whether it uses `--dump-json` or `--simulate` is detected from the arguments (see [Settings tab](#settings-tab))
- Stream checker - A site can find livestreams with yt-dlp alone, or with gallery-dl listing an X profile's newest posts for livestream links that yt-dlp then checks (see [Twitter/X livestreams](#twitterx-livestreams))
- Live time - Shows how long each live streamer has been live (see [Live time](#live-time))
- Last live - Shows how long ago each offline streamer was last live, and looks up the time for Twitch streamers at launch (see [Last live](#last-live))
- Consider a stream ended after (minutes) - How long a streamer must go unseen live before the live time resets, per site
- Pause checking - Stops a site's streamers from being checked, per site or per streamer, while recordings that are already running carry on (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
- Quick check - Checks a streamer again on its own shortly after its recording ends, so a stream that starts again is picked up without waiting for the site's next check, per site and per streamer (see [Quick check](#quick-check))
- Startup delay - Can make the first livestream checks and the first post checks wait half of their interval, then run at a random time in the other half. With the toggles off, the first checks run at a random time within 30 seconds of launch (see [Settings tab](#settings-tab))
- Checking outline - Outlines the streamer the checker is on right now, one at a time as each result comes in. Can be turned off, for the Livestreams tab and for the Posts tab separately (see [Livestreams tab](#livestreams-tab) and [Settings tab](#settings-tab))

### Recording

- Recording starts automatically when a stream goes live, and re-arms automatically afterwards
- Recorder command - The yt-dlp arguments or options to pass when downloading a livestream
- Output folder - The path to save the livestream file, with **Browse** and **Open** buttons beside the field
- Recording subfolders - Saves each recording in a subfolder or nested subfolders of the output folder, per site and per streamer (see [Recording subfolders](#recording-subfolders))
- Intro delay - Waits a set number of minutes after a streamer goes live before recording starts, or records right away and splits the intro into its own file, per streamer (see [Intro delay](#intro-delay))
- Split recordings - Starts a new part of a recording after a set number of minutes, per site and per streamer (see [Split recordings](#split-recordings))
- Auto-suffix - Names a recording that starts again during the same stream with the next `_partN`, per site and per streamer (see [Auto-suffix](#auto-suffix))
- Upgrade quality - Restarts a recording once when the stream starts offering a higher quality than the one being recorded, per site and per streamer (see [Upgrade quality](#upgrade-quality))
- Priority - Limits how many streamers are recorded at once, and decides which streamers are recorded first when the limit is reached, with an **Always record** switch per streamer (see [Recording Priority](#recording-priority))
- Recording file checks - Shows a red `STALLED N×` chip when a recording's file is missing or stops growing, and keeps it until it is dismissed or clears itself, with the timings and the **Warn** switch set per site on the Notifications page (see [Recording file checks](#recording-file-checks))
- Restart stalled recordings - Stops a recording that has become `STALLED` and starts it again, up to a limit for each live time, per site (see [Restart stalled recordings](#restart-stalled-recordings))
- Restart warnings - Shows a `RESTARTED N×` chip when a recorder starts again after exiting unexpectedly, with the timings, the threshold and the **Warn** switch set per site on the Notifications page (see [Restart warnings](#restart-warnings))
- Output warnings - Shows `INTERRUPT N×` and `ERROR N×` chips when a recorder's output has lines that match the site's patterns, and hides `ERROR N×` when both have been triggered in the same live time, with the patterns and the **Warn** switches set per site on the Notifications page (see [Output warnings](#output-warnings))
- Resolution - Shows the resolution and frame rate of a recording once its file is confirmed, read with ffprobe (see [Resolution](#resolution))
- Open button on the Processes tab - Opens the file that is being recorded
- Clickable `RECORDING` chip - Glows and opens the file that is being recorded, once its file is confirmed, from the Livestreams tab and from Compact view (see [Livestreams tab](#livestreams-tab))
- Clickable warning chips - `STALLED N×`, `RESTARTED N×`, `INTERRUPT N×` and `ERROR N×` glow and dismiss their own warning for one streamer when clicked, from the Livestreams tab and from Compact view (see [Livestreams tab](#livestreams-tab))
- Clickable stream URL - Opens the stream URL of a streamer in your default browser, from the stream URL in the Livestreams tab and from the site tag in Compact view (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
- Show all processes - Lists every process jj-dlp has started on the Processes tab, with its CPU and memory use (see [Processes tab](#processes-tab))
- Command output panel - Shows the recorder's full output in the expanded recorder card on the Processes tab, with **Wrap** and **Copy** controls (see [Process panel](#process-panel-1))
- Watcher - Starts jj-dlp again automatically if it crashes or is killed, so recording carries on without anyone reopening it (see [Watcher](#watcher))
- Recorder cleanup - Stops recorder processes that a crash left running when jj-dlp starts again, so the same stream is not recorded twice (see [Recorder cleanup](#recorder-cleanup))


### Streamers

- Add, pause and remove streamers
- Add a streamer by username - Choose the site from the list in the add streamer row at the bottom of the Livestreams tab, in the normal view and in Compact view, and the stream URL is built from the site's URL template (see [Livestreams tab](#livestreams-tab))
- Sites are created as needed - Every site template is always in the site list, and its site is created the first time a streamer is added to it
- Add several streamers quickly - Pressing Enter in the add streamer row adds the streamer and keeps the cursor in the **Streamer username** box, ready for the next username
																																					   
- Streamer row
    - Settings button - opens a popup with the settings for that streamer
														
- Pausing a streamer keeps checking if they are live, but never records
- Skip this stream - Pauses a live streamer for the rest of the current stream and enables them again once it is over (see [Streamer settings](#streamer-settings))
- Schedule - Switches a streamer on and off automatically at set times, one-off or repeating weekly, per streamer (see [Schedule](#schedule))
- Display name - Sets the name shown for a streamer from the streamer's settings, after the streamer has been added (see [Streamer settings](#streamer-settings))
- Remove button in Compact view - Removes a streamer right away from its row, with an `x` beside the Record toggle (see [Compact view](#compact-view))

### Files

- Files tab - Lists the recordings in every site's output folder, with a live status, size and write rate for each file (see [Files tab](#files-tab))
- Sort and group - Click a column header to sort, and group the files by folder, streamer, site, or a site and streamer together, with groups that collapse and expand (see [Files tab](#files-tab))
- File streamer and site - Remembers which streamer and site each recording came from, so files can be grouped by streamer or site even when they are not saved in subfolders (see [Files tab](#files-tab))
- Open, Show in folder and Delete - Opens a recording, shows it in your file manager, or deletes it to the recycle bin or permanently
- Player commands - Opens videos and images with the player or viewer you choose, with its arguments (example: mpv on a second screen), set globally on the General page and per site (see [Player commands](#player-commands))
- Fixup, Trim and Move - Repairs a recording, cuts a section out of it, or moves it to any folder you choose
- Cancel - Stops a running Fixup, Trim or Move and removes the partly written file
- Hide posts - Hides the files of downloaded posts from the list, so they do not show up when a posts folder is also a recording folder (see [Files tab](#files-tab))
- Sync Posts - Links posts that show `Not saved` back to their files by the post id in the file name, after files were moved or renamed (see [Files tab](#files-tab))

### Logging

- Optionally write the checker's and the recorder's stdout and stderr to log files, per site and per streamer
    - Recorder logging can be turned on or off during a recording, from the Output sub-tab (see [Output sub-tab](#output-sub-tab))
    - Open logs folder button - Opens the folder that holds the log files, with the file that is open in the viewer selected, from the Output sub-tab (see [Output sub-tab](#output-sub-tab))
- Posts logging - Optionally write the stdout and stderr of each Posts account's checker and of each Posts site's downloader to log files, turned on from the Output sub-tab (see [Output sub-tab](#output-sub-tab))
- Failed commands - A checker or downloader command that times out or cannot be started is also written to its log files, with the reason (see [Log files](#log-files))
- Output sub-tab - Lists the log files of every site and streamer, and of the checkers and downloaders of the Posts sites, with a switch to turn each one on or off, a switch to start new streamers and accounts with logging on, and a viewer that shows the newest lines of a file and follows it as it grows (see [Output sub-tab](#output-sub-tab))
- Log tab history - Messages are also saved to `ui.log.txt` and shown again after jj-dlp restarts, with times in your local time (see [Log tab](#log-tab))
- Open Log button - Opens `ui.log.txt` in your default app, from the top right of the Log tab (see [Log tab](#log-tab))
- Crash log - A panic on any thread is written to `crash.log` with its location and a backtrace, and the next launch reports a previous session that did not exit cleanly. The watcher also writes how jj-dlp ended each time it was started again (see [Crash log](#crash-log) and [Watcher](#watcher))
- Restart entry - The Log tab shows when jj-dlp was started again by the watcher, and when recorders left running by a crash were stopped (see [Log tab](#log-tab))
- Performance log - `--perf` writes slow operations, message counts and window stalls to `perf.log` (see [Command-line modes](#command-line-modes))
- Request rates - The **Rates** page of the Settings tab shows how many requests each check made in its last run and in the last hour, counted from the verbose output of yt-dlp and gallery-dl (see [Rates](#rates))

### Notifications

- Notifies you when a streamer goes live, and optionally when a recording becomes `STALLED` or `RESTARTED N×`, or when a recorder's output matches an interrupt or error pattern (see [Notifications](#notifications))
- Desktop notifications - A native toast on Windows, and `notify-send` on Linux
- ntfy notifications - Sends the notification to your phone with [ntfy](https://ntfy.sh/)
- Notification settings - Set per site on the Notifications page of the Settings tab, with a per-streamer override that follows the site or turns notifications on or off (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
- Notify and Warn list - Turns the notification of each kind (**Live**, **Stalled**, **Restarts**, **Interrupts** and **Errors**), the warning chip of each kind except **Live**, and its flashing, on or off separately, per site, and an **Enable Warnings** switch hides all of a site's warning chips at once (see [Settings tab](#settings-tab))
- Global switches - Turns off every notification, or every warning, for all sites at once without changing the sites' own settings, and sets an ntfy topic that sites with no topic of their own use, which can be filled with a random one (see [Notifications](#notifications))
- Send test button - Sends a test notification from the Notifications page, so the settings can be checked before saving
- Free space line - Ends every notification with the free space left on the drive of the output folder it is about, and warns when the space is low (see [Disk space](#disk-space))

### Posts

- Posts tab - Checks the accounts you add for new posts and downloads them one at a time with a wait between downloads, shown with thumbnails once downloaded (see [Posts](#posts) and [Paced downloads](#paced-downloads))
- Library lists - **Unviewed**, **Viewed**, **Starred** and **Failed** lists in the sidebar, with a search box, a sort order and a card size (see [Posts](#posts))
- Background checking - Checks and downloads carry on on every tab, and also with `--no-gui` (see [Posts](#posts) and [Command-line modes](#command-line-modes))
- Add and remove accounts - Add an account from the bar at the bottom of the Posts tab, and remove the selected account, along with its posts, with the button at the bottom of the sidebar. A new account is checked on its own, without checking the site's other accounts. Any account can be checked again on its own with the ⟳ button beside its name (see [Posts](#posts))
- Account ID lookup - Adds an account from the URL of one of its videos, and keeps the account's ID for checks that cannot find the account from its profile address alone (see [Account ID lookup](#account-id-lookup))
- Site settings - Every Posts setting is set per site on the Settings tab, with **Save changes**, **Revert** and **Defaults** buttons (see [Posts site settings](#posts-site-settings))
- Cancel - Stops a post that is queued or downloading, and goes back to **Save** (see [Posts](#posts))
- Auto-delete - Deletes the files of unstarred posts and dismisses the posts after a set number of days, per site (see [Auto-delete](#auto-delete))
- Open m3u8 instead of site - Plays a post that is not downloaded from its stream link, instead of opening its page, per site (see [Open m3u8 instead of site](#open-m3u8-instead-of-site))
- Notifications - Desktop and ntfy notifications about new posts, set per site on the Notifications page (see [Posts](#posts))
- Auto-download limits - Skips an automatic download that is larger than a set size or takes longer than a set time, per site (see [Auto-download limits](#auto-download-limits))
- Post lister - Finds the newest posts of an account with yt-dlp, the basic HTML scraper (X only) or gallery-dl, chosen per site with a dropdown, and downloads the files of a gallery-dl listed site directly, with gallery-dl or with yt-dlp (see [Post lister](#post-lister))
- TikTok Photos scraper - Saves the pictures of a TikTok photo post, with one card for each picture, turned on per site with a switch (see [TikTok photos scraper](#tiktok-photos-scraper))

### Interface

- Themes - Switch between four themes
- Site color - Choose a color for each site, used for its name and tags (see [Site color](#site-color))
- Disk space - Shows the free space of every drive that holds an output folder in the header, to the left of the theme list, and turns it to a warning color when the space is low. Extra drives can be added, the drives can be put in any order, and the percentage free, the word `free` and the low limits can be set on the General page of the Settings tab (see [Disk space](#disk-space))
- Status chips - Shows how many streamers are being monitored, how many are live and how many are recording, in the header (see [Livestreams tab](#livestreams-tab))
- Top tabs - **Livestreams** and **Posts** are separate tabs in the tab bar, with **Posts** to the right of **Livestreams** (see [Livestreams tab](#livestreams-tab) and [Posts](#posts))
- Compact view - Shows each streamer as a single row that shrinks as more streamers are added, turned on with the **Compact View** button (see [Compact view](#compact-view))
- Full view columns - Splits the streamers of each site panel into two columns when the window is wide enough, with the minimum column width set on the General page of the Settings tab (see [Livestreams tab](#livestreams-tab) and [Settings tab](#settings-tab))
- Live first - Moves the streamers that are live to the top, in a **Live** panel in the normal view and at the start of the list in Compact view, turned on and off from the first entry of the sort list (see [Sorting](#sorting))
- Sort order - Sorts the streamers by name, when they were added, when they were last live or their priority, in ascending or descending order, from a sort list that always shows the current sort order (see [Sorting](#sorting))
- Group by site - Turns the grouping of the streamers by site on or off, in the normal view and in Compact view, from the second entry of the sort list (see [Sorting](#sorting))
- Site order - Moves a site up or down with the **▲** and **▼** buttons on its panel on the Livestreams tab, which sets the order of the sites in the normal view and in Compact view while **Group by site** is on (see [Livestreams tab](#livestreams-tab))
- Warning pulse - Pulses the **Livestreams** tab button with an amber-to-red gradient while a warning chip is showing, on every tab, unless **Flash** is turned off for the kind of the chip that is showing (see [Livestreams tab](#livestreams-tab))
- Idle animation - The pulsing in the title and on the status dots only runs while something is live, recording, being checked or needs attention, so jj-dlp uses very little CPU while it is idle. It also pauses while the window is minimized, and it stays off while **Enable animations** is turned off (see [Settings](#settings-tab))
- Row colors - Turns a streamer's row red while a recording is stalled and yellow while `STALLED N×` is still shown after the recording has recovered, or while `RESTARTED N×`, `INTERRUPT N×` or `ERROR N×` is shown, in both the streamer row and Compact view, unless **Flash** is turned off for the kind of the chip (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
- Flash switches - Turn the pulsing of the **Livestreams** tab button and the coloring of a streamer's row off for one kind of warning (**Stalled**, **Restarts**, **Interrupts** or **Errors**) of a site, while its warning chips and the **Clear warnings** button still work as normal, set per site on the Notifications page (see [Settings tab](#settings-tab))
- Settings sub-tabs - Switches the Settings tab between **Livestreams**, **Posts**, **Check Frequency**, **Recording Priority**, **Rates**, **Notifications**, **Web UI** and **General** (see [Settings tab](#settings-tab))
- Web UI - A web page served by jj-dlp for watching and managing streamers, and playing recordings, from a phone or another PC on the local network, in GUI mode and in `--no-gui` mode, protected by a username and password and turned on from the **Web UI** page of the Settings tab (see [Web UI](#web-ui))
- Site templates - Every site template is always available in the site list when adding a streamer or a Posts account, so no site needs to be set up first (see [Livestreams tab](#livestreams-tab), [Posts](#posts) and [Settings tab](#settings-tab))
- Settings are saved automatically, and the settings folder can be opened from the GUI
- Config problem banner - Warns when a settings file cannot be loaded, keeps a `.bad` copy of the broken files and does not save until you choose **Start fresh** (see [Config problems](#config-problems))
- Site defaults - Most Site card fields can be left blank to use the default shown in the field (see [Site defaults](#site-defaults))
- Window icon - Shown in the title bar and the taskbar
    - Windows - The icon is also built into `jj-dlp.exe` and set on the window class at launch, so Explorer, pinned taskbar buttons and the taskbar button of a frozen jj-dlp show it instead of the default Windows icon
    - Linux - jj-dlp adds a launcher entry and an icon file under `~/.local/share` at launch, so desktops that take the icon from a launcher entry show it (see [Settings](#settings))
- Centered window - Opens in the center of the screen, and opens smaller when the window would not fit the screen, such as with a large display scale setting (see [Settings tab](#settings-tab))
- Version number - Shown beside the jj-dlp title at the top of the window
- UI scale - Scales the whole window so jj-dlp looks the same on small laptop screens and large monitors, chosen automatically from the monitor or set by hand on the General page of the Settings tab (see [Settings tab](#settings-tab))
- Remember window size - Optionally reopens the window at the size it had when it was last closed (see [Settings tab](#settings-tab))
- Single instance - Only one jj-dlp can run at a time (see [Single instance](#single-instance))
- Settings folder option - `--config-dir=<path>` keeps the settings in another folder, so more than one jj-dlp can run at the same time (see [Command-line modes](#command-line-modes))
- Graphics option - `--backend=<name>` chooses how the window is drawn, for a window that freezes or stutters (see [Command-line modes](#command-line-modes))
- Watcher option - `--no-watcher` runs jj-dlp without the watcher that starts it again after a crash (see [Command-line modes](#command-line-modes))

### Updates

- Checks GitHub for a new release at launch and every 6 hours, and shows **Update available!** in the GUI (see [Updates](#updates))
- One-click install - Downloads the release, checks it, stops the recorders and restarts jj-dlp in the new version
- Release candidates - Optional, off by default
- `jj-dlp --update` - Installs the latest release from the command line
- Settings resets - A release can set chosen settings back, once, the first time the new version starts (see [Settings resets](#settings-resets))
- What's new - The changelog opens after each update and can be reopened from the Updates card (see [Changelog](#changelog))

## Requirements

- [ffmpeg](https://www.ffmpeg.org/) - jj-dlp uses yt-dlp, which uses ffmpeg to download livestreams
    - If ffmpeg is missing, jj-dlp shows a setup notice with the command to install it (see [Setup notices](#setup-notices))
    - The Files tab runs ffmpeg for Fixup, Trim and Move, and only looks for it on your `PATH` (see [Files tab](#files-tab))
    - The Posts tab runs ffmpeg from your `PATH` to make a thumbnail for a downloaded post that has no preview image (see [Posts](#posts))
    - The Files page of the web page runs ffmpeg to play a recording that is still being written, or that is in the MPEG-TS format (see [Web UI](#web-ui))
- ffprobe - Comes with ffmpeg, and is used to read the resolution and frame rate of a recording (see [Resolution](#resolution))
    - If ffprobe is not on your `PATH`, no resolution is shown and a message is written to the Log tab
    - Upgrade quality needs ffprobe to read the recording (see [Upgrade quality](#upgrade-quality))
    - The Files page of the web page needs ffprobe to read the format and codecs of a recording before it is played
- gallery-dl - Needed for the **gallery-dl** post lister and for downloading with gallery-dl (X, Instagram and Snapchat). A copy is bundled for Windows and Linux (see [gallery-dl path](#gallery-dl-path))
- [firefox](https://www.firefox.com/) - Firefox is needed so yt-dlp and gallery-dl can use your cookie for each site
    - Open Firefox at least once so it creates its profile, and log in to each site if you want it's cookies


## Livestreams tab

																																																			 
															   
- Posts tab - Shown to the right of the **Livestreams** tab in the tab bar, and holds the posts of the accounts you have added (see [Posts](#posts))
    - While there are unviewed posts, the tab shows how many, in brackets (example: `Posts (3)`)
- Status chips - Shown in the header, as `N monitoring`, `N live` and `N recording`
    - `N monitoring` - The number of streamers that have **Record** turned on and are on a site that is not paused (see [Settings tab](#settings-tab))
    - `N live` - The number of streamers that are live
    - `N recording` - The number of recorders that are running
- Title row - Shown at the top of the tab, with the **Clear warnings** button, when it is shown, and the **Compact View** button, the sort list and the sort direction button on the right (see [Compact view](#compact-view) and [Sorting](#sorting))
- Switching to the Livestreams tab scrolls the list back to the top (see [Streamer settings](#streamer-settings))
- Checker problems - Shown as warning lines at the top of the list, above the **Live** panel and the site panels, in the normal view (see [Problems](#problems))
    - One line is shown for each site whose last check hit an unexpected yt-dlp error, as `<site>: <message>`, or `<site>: last check failed` when the check failed without a message
    - The lines are the same as the ones shown above the list in Compact view (see [Compact view](#compact-view))
- Live panel - Shown above every site panel while **Live first** is on and at least one streamer is live. It holds the live streamers of every site, and is not shown while none are live (see [Sorting](#sorting))
    - The rows are the same as the streamer rows in the site panels
    - The streamers are in the chosen sort order, and are not grouped by site
    - A streamer that is live is not shown in its site panel while the panel is shown
- Streamers - Grouped by site while **Group by site** is on, and not grouped by site while it is off (see [Sorting](#sorting))
    - Site panel - Only shown while **Group by site** is on and the site has at least one streamer. While **Live first** is on, only the streamers that are not live are counted, so a site whose streamers are all live has no panel until one of them goes offline
    - Columns - When the window is at least twice the **Column Width Min** of the **FULL VIEW** section wide, the streamer rows of a site panel, and of the **Live** panel, are split into two columns, and into one column when it is narrower (see [Settings tab](#settings-tab))
        - The site header stays across the full width of the panel, above the columns
        - The rows fill the left column first and then the right, so 5 streamers are shown as 3 and 2
        - A panel with one streamer stays in one column
        - The site panels are never placed side by side
    - Site header - Shows the site name in its site color (see [Site color](#site-color)), `LOGGING` when checker logging is on for the site, `PAUSED` when checking is paused for the site (see [Settings tab](#settings-tab)), and whether the last check succeeded and how long until the next one (example: `next check in 45s`). The time is replaced by `checking…` while the site's check is running, and by `paused` while checking is paused for the site
																																 
																	 
        - The site's `PAUSED` chip is separate from the `PAUSED` status of a streamer. While it is shown, no new checks run for the site
        - Order buttons - **▲** and **▼**, shown at the top right of the panel, to the right of the check time. Each moves the site up or down one place, swapping it with the neighbouring site panel that is shown. **▲** is unavailable on the first panel and **▼** on the last
            - The order is saved, and it also sets the order of the sites in Compact view (see [Compact view](#compact-view) and [Sorting](#sorting))
    - Streamer row
        - Status - `OFFLINE` or `LIVE`, plus `RECORDING` while a recording is running (hidden once the streamer is paused), `STALLED N×` when the recording file is missing or has stopped growing, where N is the number of stalls in the live time (see [Recording file checks](#recording-file-checks)), `PAUSED` when recording is off, when the streamer's **Pause checking** is on, or when checking is paused for its site, `SCHEDULED` when the streamer has a schedule turned on (see [Schedule](#schedule)), `RESTARTED N×` when the recorder has started again after exiting unexpectedly and the count has reached the site's threshold (see [Restart warnings](#restart-warnings)), `INTERRUPT N×` and `ERROR N×` when the recorder's output has lines that match the site's interrupt or error patterns (see [Output warnings](#output-warnings)), and `LOGGING` when recorder logging is on for that streamer
            - `RECORDING` chip - Becomes a button that glows once the recording file is confirmed, and opens the file in your video player, in the same way as the **Open** button on the Processes tab (see [Player commands](#player-commands), [Recording file checks](#recording-file-checks) and [Processes tab](#processes-tab)). Until then it is shown as a plain chip
            - Warning chips - `STALLED N×`, `RESTARTED N×`, `INTERRUPT N×` and `ERROR N×` are each shown only while the **Warn** switch of their kind is on for the site and **Enable Warnings** is on for the site, and none are shown while all warnings are disabled globally (see [Settings tab](#settings-tab))
            - `ERROR N×` is hidden while `INTERRUPT N×` has also been triggered for the streamer in the same live time, and stays hidden after the `INTERRUPT N×` chip is dismissed or clears itself. It is shown again from the first error of a new live time (see [Output warnings](#output-warnings))
            - Dismissing a warning - Each warning chip is a button that glows, in the same way as the `RECORDING` chip. Clicking it dismisses that warning for that streamer only, and no other streamer is changed
                - `RESTARTED N×` - Hides the chip and keeps the streamer's restart count (see [Restart warnings](#restart-warnings))
                - `INTERRUPT N×` and `ERROR N×` - Hide the chip of that kind only, and the other kind is left as it is. The count is kept, so a later matching line carries it on, or starts it again from 1 in a new live time (see [Output warnings](#output-warnings))
                - `STALLED N×` - Hides the chip and keeps the streamer's stall count, in the same way as the **Clear warnings** button (see [Recording file checks](#recording-file-checks))
                - The row color goes back to normal once no warning chip is left showing on the row
        - Row color - The whole row turns red while a recording is stalled, and yellow while `STALLED N×` is shown after the recording has recovered, or while `RESTARTED N×`, `INTERRUPT N×` or `ERROR N×` is shown. Red is used when a recording is stalled together with a yellow chip, and the row returns to its normal color when the chips disappear. A chip colors the row only while **Flash** is turned on for its kind on the site (see [Settings tab](#settings-tab))
        - Checking outline - The border of the row pulses while the checker is on that streamer, unless **Outline the streamer being checked** is off (see [Settings tab](#settings-tab)). A site's streamers are checked one at a time, so during its regular check the outline moves down the list as each result comes in, and it stops when the check ends
            - Only the streamer being checked is outlined, never the ones still waiting. It also shows during a quick check, and during the first check of a newly added streamer (see [Quick check](#quick-check))
            - The row's red or yellow color is kept, and only its border changes to the outline
            - Twitter/X sites with gallery-dl - A profile is outlined while its newest posts are listed, and while the livestream links found in them are checked (see [Twitter/X livestreams](#twitterx-livestreams))
            - The pulse is only drawn while the Livestreams tab is showing
        - Warning line - Shown under the row when a known setup problem is stopping the recording (see [Problems](#problems))
        - Resolution - The width and height of the recording, followed by its frame rate when it is known, in grey, shown right before the live time (example: `1920 x 1080 · 60 fps`). Only shown once the recording file is confirmed (see [Resolution](#resolution))
        - Live time - `live for` and how long the streamer has been live, shown right after the streamer name, on the same line. Only shown while the streamer is live (see [Live time](#live-time))
        - Skip notice - Shown in the streamer row only, right after the live time, while **Skip this stream** is active (see [Streamer settings](#streamer-settings))
            - `Skipping current stream...` while the streamer is live
            - `Enabling in MM:SS` once the streamer is offline, counting down the time left until **Consider a stream ended after (minutes)** has passed since the streamer was last seen live. The streamer is enabled again at the moment the countdown ends.
            - It disappears when the streamer is enabled again, whether automatically or by turning **Record** on
        - Stream URL - Shown under the streamer name, with its domain in the site's color (see [Site color](#site-color))
            - It is a link. Clicking it opens the stream URL in your default browser, and the whole URL becomes brighter while the pointer is over it
            - Only URLs that start with `http://` or `https://` are opened
        - Last live - `last live` and how long ago the streamer was last live, shown after the stream URL under the streamer name (example: `last live 3h ago`). Hidden while the streamer is live, and when no time is known yet (see [Last live](#last-live))
        - Status dot - Glows green when live and recording is on, and glows grey when live but paused
        - Record toggle - Turn off to pause recording for that streamer
        - Check frequency button - Shown to the left of the **Settings** button, close beside it and the **Remove** button, with the streamer's check interval in a few characters (example: `45s`, `1m`, `1.5m`, `15m`, `1h`). The interval is the site's interval for the streamer's check frequency. Pressing it opens a popup with the five check frequencies and their intervals, such as `Highest (every 1 minute)`, with the current one highlighted. Picking one saves it at once, without saving other unsaved changes in the streamer's settings, and closes the popup. Clicking outside the popup or **X** closes it without a change (see [Streamer settings](#streamer-settings)). While the streamer's frequency check group is waiting for another group on the same website, the button has a pulsing dark red outline and the popup shows `warning: waiting on <group name>` under its title. A live streamer has neither (see [Monitoring](#monitoring))
        - Settings button - Opens a popup with the settings for that streamer. Its text is brighter while any streamer setting is not **Inherit**, **Intro Delay**, **Schedule** or **Pause checking** is on, or **yt-dlp recorder arguments** is filled in (see [Streamer settings](#streamer-settings))
																																																																							 
        - Remove button - Deletes the streamer, and one message `Removed streamer <name>` is written to the Log tab (see [Log tab](#log-tab))
- Offline panel - Shown in place of the site panels while **Group by site** is off (see [Sorting](#sorting))
    - It holds every streamer that is not live, from every site, in the chosen sort order, in the same rows as the site panels
    - It is titled **Offline** while **Live first** is on, and **Streamers** while **Live first** is off, when every streamer is listed in it, live or not
    - It is only shown while it has at least one streamer
    - There are no site headers, so the site's `LOGGING` and `PAUSED` chips, its check time and the **▲** and **▼** buttons are not shown. The site is still shown in each row, in the domain of the stream URL
    - Checker problems are still shown at the top of the list
- Add streamer row - Shown at the bottom of the tab, in the normal view and in Compact view (see [URL template](#url-template) and [Compact view](#compact-view))
    - Site list - Chooses the site the streamer is added to. It lists every site template and every site you have set up on the Settings tab. A template that has no site yet gets its site, with the template's settings, when the first streamer is added to it (see [Settings tab](#settings-tab))
        - The chosen site stays chosen after a streamer is added
																								
    - Streamer username - The streamer's name on the chosen site. A leading `@` is ignored, and the username is added in lowercase letters. After you add a streamer, the cursor stays in this box, so you can type the next username and press Enter again. The streamer is shown under its username until a display name is set in its settings (see [Streamer settings](#streamer-settings))
    - Add streamer button - Adds the streamer, using the site's URL template to build their stream URL, and one message `Added streamer <name>` is written to the Log tab (see [Log tab](#log-tab))
    - First check - A new streamer is checked once on its own. The site's other streamers are not checked again because of it (see [Quick check](#quick-check))
    - Enter - Pressing Enter in **Streamer username** has the same effect as the **Add streamer** button. Nothing is added when the username is blank, and the cursor stays in **Streamer username**
    - Pulse - While no streamer has been added yet, the **Streamer username** box pulses so it is easier to find. It stops pulsing once a streamer has been added
- Empty page - `No streamers yet. Pick a site and add a username below.` is shown while no streamer has been added, in the normal view and in Compact view
- Clear warnings button - Shown in the title row, only while at least one `RESTARTED N×`, `INTERRUPT N×`, `ERROR N×` or `STALLED N×` chip is showing. Hides every chip, and keeps the restart, interrupt, error and stall counts of every streamer, which start again from 1 only when the next warning of that kind comes in a new live time (see [Restart warnings](#restart-warnings), [Output warnings](#output-warnings) and [Recording file checks](#recording-file-checks))
- Pulsing tab button - While at least one of those chips is showing for a streamer whose site has **Flash** turned on for the kind of that chip, the **Livestreams** tab button pulses with an amber-to-red gradient in place of its usual one. It pulses on every tab, and stops when those chips are gone
    - While **Flash** is turned off for a kind on a site, the chips of that kind do not make the tab button pulse (see [Settings tab](#settings-tab))
- Pausing or removing a streamer stops its running recorder
- A paused streamer is still checked, so its status stays current, but no new recorder starts
- Pausing a streamer that is live keeps it shown as live, with `LIVE` and the live time, until a check no longer sees it live
- Turning **Record** off and on again checks that streamer right away, without waiting for the next check, and starts recording immediately if the stream is live, unless the streamer's intro delay has not ended yet (see [Intro delay](#intro-delay))

## Compact view

- Compact View button - Shown in the title row of the Livestreams tab, to the left of the sort list. Switches to Compact view, which replaces the site blocks with one single-line row per streamer. In Compact view the button reads **Full View**, and pressing it goes back to the normal view
    - Order - While **Group by site** is on, the streamers are grouped by site, in the chosen sort order. While **Live first** is on, the streamers that are live are listed first, in the chosen sort order and not grouped by site, followed by the rest grouped by site. While **Group by site** is off, the streamers are not grouped by site, and are listed in the chosen sort order, with the streamers that are live first while **Live first** is on (see [Sorting](#sorting))
    - Site order - While **Group by site** is on, the sites follow the order set with the **▲** and **▼** buttons of the site panels (see [Livestreams tab](#livestreams-tab))
    - Row - Status dot, site, streamer name, resolution, time, status chips, the Record toggle and the Remove button
    - Status chips - The same chips as the streamer row (see [Livestreams tab](#livestreams-tab)), except that `RECORDING` is shown as `REC`, `LOGGING` is shown as `LOG` and `SCHEDULED` is shown as `SCH`
        - `PAUSED` is shown when recording is off, when the streamer's **Pause checking** is on, or when checking is paused for its site
        - `PAUSED` is shown before `LIVE`, and `REC` is hidden as soon as the streamer is paused, so a paused streamer that is still live shows `PAUSED` and `LIVE`
        - `LIVE` is hidden while `REC` is shown, because a recording already means the streamer is live
        - `REC` - Becomes a button that glows once the recording file is confirmed, and opens the file in the same way as the `RECORDING` chip
        - `STALLED N×`, `RESTARTED N×`, `INTERRUPT N×` and `ERROR N×` - Glowing buttons in the same way as on the streamer row. Clicking one dismisses that warning for that streamer only (see [Livestreams tab](#livestreams-tab))
    - Row color - The whole row is colored red or yellow in the same way as the streamer row (see [Livestreams tab](#livestreams-tab)). The color replaces the alternating row shading while it is shown, and a chip's color is not shown while **Flash** is turned off for its kind on the site
    - Checking outline - The row is outlined while the checker is on that streamer, in the same way as the streamer row (see [Livestreams tab](#livestreams-tab))
    - Site column - Sized to fit the longest site name, up to 12 characters, so the name column starts right after it. Longer names are cut off. The site is shown as a tag in its site color (see [Site color](#site-color))
        - The tag is a button. Clicking it opens the stream URL of the streamer in your default browser, and it glows while the pointer is over it
    - Name column - Takes the width left over by the other columns, so the time, the status chips and the Record toggle are never pushed out of the row. Names longer than the **Name length** are shortened to that length and end with `…`, and hovering a shortened name shows the full name
        - The name is a button. Clicking it opens the streamer's Settings popup (see [Streamer settings](#streamer-settings)), and the name gets brighter while the pointer is over it, which turns the pointer into a hand
        - When a streamer has many chips, such as `REC`, `STALLED 2×`, `RESTARTED 2×` and `LOG`, the name is cut off to make room for them, without `…`
    - Time column - While the streamer is live, how long they have been live, without the `live for` label and in the live color, in a monospaced font, with seconds (example: `1h 05m 03s`). Otherwise how long ago they were last live, without the `last live` label (example: `3h ago`). The column is empty when the streamer is offline and no time is known (see [Live time](#live-time) and [Last live](#last-live))
        - The column is shown right before the status chips, so it moves left or right as chips appear or disappear
        - It has a fixed width, so the times line up from row to row
    - Resolution - The smaller of the recording's width and height, followed by `p` and then its frame rate when it is known, in grey (example: `1080p60`, and also `720p` for a vertical recording that is 720 x 1280 when its frame rate is not known). It is shown to the left of the time, right against it, and only once the recording file is confirmed (see [Resolution](#resolution))
    - Remove button - An `x` with no border, shown right beside the Record toggle at the end of the row. Pressing it removes the streamer at once, without asking, in the same way as the **Remove** button of the streamer row (see [Livestreams tab](#livestreams-tab))
        - It is muted until the pointer is over it, and then changes color
    - Site headers and the Settings button are hidden. Click the streamer's name to open its Settings popup, or press **Full View** to use the rest
    - Add streamer row - Shown under the list, in the same way as in the normal view (see [Livestreams tab](#livestreams-tab))
    - Checker problems are shown as warning lines above the list
- Row size - Rows start at the maximum size and shrink toward the minimum size as streamers are added, so that every streamer fits without scrolling
    - The text, chips, status dot, Record toggle and Remove button shrink along with the row
    - The row size follows the window height, so resizing the window changes it
    - The row size leaves room for the add streamer row
- Columns - Three columns when the window is at least three times the **Column Width Min** wide, two columns when it is at least twice that wide, and one column when it is narrower
    - The number of streamers does not change the column count
    - With two columns, the streamers fill the left column first and then the right, so 5 streamers are shown as 3 and 2. With three columns they fill the columns in the same way, left to right
    - A single streamer fills the full width
    - Each column is outlined with a thin border. With more than one column, all borders are the same height, even when the last column has fewer streamers
    - Rows shrink toward the minimum size to fit in either layout, and the list scrolls when the rows do not fit
- Row sizes, the column width and the name length are set in the **COMPACT VIEW** section of the Compact view card on the Settings tab (see [Settings tab](#settings-tab))

## Sorting

- Sorting - Sets the order of the streamers on the Livestreams tab, so the streamers you care about are found first
    - Set with the sort list and the sort direction button in the title row of the Livestreams tab, with the **Compact View** button to the left of the sort list (see [Livestreams tab](#livestreams-tab))
    - Applies to the normal view and to Compact view
    - The settings are saved (see [Settings](#settings))
- Sort list - Chooses what the streamers are sorted by, and whether **Live first** and **Group by site** are on
    - The list always shows the current sort order when it is closed, also while **Live first** is on
    - **Live first** - The first entry of the list, with a check mark to the right of the text while it is on. Choosing it turns it on or off and closes the list, and the sort order is not changed
    - **Group by site** - The second entry of the list, with a check mark to the right of the text while it is on. Choosing it turns it on or off and closes the list, and the sort order is not changed
    - A horizontal line - Shown under **Group by site**, and separates the two switches from the sort options. Choosing the line closes the list without changing anything
    - **Name** - By the name shown for the streamer, ignoring upper and lower case
    - **Added** - By when the streamer was added. Ascending puts the streamer that was added first at the top
    - **Last live** - By when the checker last saw the streamer live (see [Last live](#last-live)). Ascending puts the streamer that was seen live longest ago at the top, and descending puts the most recent first. A streamer with no time yet counts as older than every other streamer
        - A streamer that is live counts as the most recent, and live streamers are equal to each other, so they stay in Priority order and do not change places as the checker sees them live again
    - **Priority** - By the order of the Priority list. Ascending puts the highest priority at the top (see [Recording Priority](#recording-priority))
    - Streamers that are equal for the chosen sort are kept in Priority order
- Direction button - Shown to the right of the sort list. Click it to switch between ascending and descending
    - Ascending - An up arrow followed by horizontal lines that are longest at the top
    - Descending - A down arrow followed by horizontal lines that are longest at the bottom
- Grouping - While **Group by site** is on, the streamers stay grouped by site, in the order of the sites set with the **▲** and **▼** buttons of the site panels, and the sort order applies inside each site. The only time they are not grouped by site is while **Live first** is on, for the streamers that are live
- Group by site - Groups the streamers by their site, or lists them together
    - Turned on and off with the second entry of the sort list. The choice is saved (see [Settings](#settings))
    - On - The normal view shows a site panel for each site, and Compact view groups the streamers by site
    - Off - The streamers are not grouped by site, and the sort order applies to all of them together
        - Normal view - Two panels are shown while **Live first** is on: the **Live** panel, with the streamers that are live, and an **Offline** panel, with every other streamer from every site. While **Live first** is off, one **Streamers** panel holds every streamer (see [Livestreams tab](#livestreams-tab))
        - Compact view - The streamers are listed in one list, with the streamers that are live first while **Live first** is on (see [Compact view](#compact-view))
- Live first - Moves the streamers that are live to the top of the list
    - Turned on and off with the first entry of the sort list
    - Normal view - The live streamers are taken out of their site panels and shown in the **Live** panel, which is always the first panel. The panel is not shown while no streamer is live (see [Livestreams tab](#livestreams-tab))
    - Compact view - The live streamers are listed first, before the rest (see [Compact view](#compact-view))
    - The live streamers are sorted by the chosen sort order, so **Live first** works with every option in the sort list
    - A streamer counts as live while it is shown as `LIVE`, including a streamer that is paused (see [Livestreams tab](#livestreams-tab))
    - A streamer moves back to its site when it is no longer live

## Live time

- Live time - How long a streamer has been live, counted from the first time the checker saw them live
    - Shown for each streamer on the Livestreams tab, in both the streamer row and Compact view (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - Only shown while the checker reports the streamer live, so it is hidden when the streamer is offline, where [Last live](#last-live) is shown instead
    - The streamer row shows seconds (example: `live for 1h 05m 03s`), and Compact view shows the same time without the label (example: `1h 05m 03s`)
    - The time is shown in a monospaced font, so the digits keep their width as the time changes. The `live for` label stays in the normal font
    - If a recorder exits unexpectedly, the live time is hidden until the next check sees the streamer live again, and then continues from the original start
    - Pausing a streamer does not hide the live time, because the recorder is stopped on purpose
- The live time starts over only when the checker has not seen the streamer live for the number of minutes set in **Consider a stream ended after (minutes)** on the site
    - A streamer who goes offline and comes back sooner than that keeps the same live time
    - A check that failed is not counted as the streamer being offline
        - When the yt-dlp error names a streamer, only that streamer's live time is kept. The other streamers of the site still end normally when the checker no longer sees them live (see [Problems](#problems))
        - When a check fails without naming a streamer, for example when it times out or yt-dlp cannot start, the live times of every streamer of the site are kept
    - The time is measured from the last check that saw the streamer live, or from the moment the recorder of a confirmed recording exited, whichever is later
- Paused streamers are still checked, so their live time is tracked the same way
- The live time is saved, and is shown again after jj-dlp restarts
    - When jj-dlp starts, a live time is dropped if the streamer was last seen live longer ago than the site's setting, so a stream that ended while jj-dlp was closed is not counted
    - If jj-dlp was closed for less than that time, the live time continues from the original start. If it was closed for longer, a stream that is still live starts counting again from the first check after launch
- Removing a streamer removes its live times

## Last live

- Last live - How long ago a streamer was last live, counted from the last check that saw them live
    - A recording whose file was confirmed counts as a sighting when its recorder exits, so the time is never older than the end of the recording, however far apart the site's checks are
    - Shown for each streamer on the Livestreams tab, in both the streamer row and Compact view (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - Only shown while the streamer is not live, so it is never shown together with the live time
    - Hidden when no time is known yet. A streamer is not shown as `never` or `unknown`
    - The streamer row shows `last live` and the time (example: `last live 3h ago`), and Compact view shows only the time (example: `3h ago`), in the same column that shows the live time while the streamer is live
    - The time is shown in its largest whole unit: `<1m ago`, minutes, hours or days (examples: `5m ago`, `3h ago`, `2d ago`)
- Every check that sees the streamer live updates the time, so it is the last time the checker saw them live, not the time the recording ended
    - A check that failed does not change it
    - Paused streamers are still checked, so their time is tracked the same way
- Unlike the live time, it is not cleared by **Consider a stream ended after (minutes)**
- The time is saved, and is shown again after jj-dlp restarts
- Removing a streamer removes its last live times
- Twitch lookup - At launch, jj-dlp asks Twitch when each Twitch streamer last broadcast, so streamers who are offline have a time before they are next seen live
    - Only streamers whose stream URL is on `twitch.tv` and who have no last live time yet are looked up. Streamers on other sites get their time the first time the checker sees them live
    - The lookup runs at most once every 24 hours. A lookup that fails still counts, so it is not tried again until 24 hours later
    - Nothing is sent, and nothing counts, when every Twitch streamer already has a time
    - A streamer added after launch is not looked up until the next launch that is at least 24 hours after the last lookup
    - Twitch gives the time the last broadcast started, not when it ended, so a looked-up time can be older than the real end
    - A time the checker has already seen is never replaced by the lookup, and a looked-up time is replaced the next time the checker sees the streamer live
    - The Log tab gets one message when times are found, and one when the request fails (see [Log tab](#log-tab))

## Resolution

- Resolution - The size and frame rate of the video in a recording, read with ffprobe, so you can see at a glance what is being recorded
    - Shown for each streamer on the Livestreams tab, in both the streamer row and Compact view (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - The streamer row shows the width and the height, followed by the frame rate, in grey (example: `1920 x 1080 · 60 fps`)
    - Compact view shows the smaller of the two, followed by `p` and the frame rate, in grey (example: `1080p60`). A vertical video that is 720 x 1280 at 30 frames per second is shown as `720p30`
    - The frame rate is rounded to a whole number. It is left out when ffprobe cannot report one, and the resolution is still shown on its own
- When it is read - Once the recording file is confirmed (see [Recording file checks](#recording-file-checks))
    - A recording that is never confirmed shows no resolution
    - Each new part of a recording is read again when its file is confirmed (see [Split recordings](#split-recordings))
    - The resolution is hidden once the streamer has no recorder left
- ffprobe - Run from your `PATH`
    - If ffprobe is not found, no resolution is shown and a message is written to the Log tab
    - If ffprobe fails or takes too long, no resolution is shown and a message with the reason is written to the Log tab (see [Log tab](#log-tab))
- Upgrade quality - The resolution and frame rate that are read are the recording's quality, which the stream's quality is compared with (see [Upgrade quality](#upgrade-quality))

## Site color

- Site color - The color chosen for a site in its settings (see [Settings tab](#settings-tab))
    - Used for the site tag in Compact view, the site name in the site header on the Livestreams tab, the site tag on the Processes tab, and the domain of each streamer's URL in the normal view
    - A chosen color stays the same in every theme
    - When **Use theme color** is on, the site uses the accent color of the current theme, so it changes when you switch themes

## Disk space

- Disk space - Shows how much space is left on the drives that hold your output folders, so a drive that is filling up is noticed before a recording is lost
    - Shown in the header, to the left of the theme list, and in the Disk space card on the General page of the Settings tab (see [Settings tab](#settings-tab))
    - The free space of the relevant drive is also added to notifications (see [Notifications](#notifications))
- Drives - A drive is a drive letter on Windows, and a mount point on Linux and macOS (example: `C:` or `/mnt/recordings`)
    - Tracked automatically - Every drive that holds the global output folder, the output folder of a livestream site, or the download folder of a Posts site (see [Settings tab](#settings-tab) and [Posts site settings](#posts-site-settings))
        - A folder that does not exist yet is counted on the drive of its nearest existing parent folder
        - Several folders on the same drive are shown as one drive
        - The list follows the folders, so a drive appears when a folder is moved onto it, and goes away when no folder is left on it
    - Added drives - Drives you add yourself in the Disk space card, tracked in the same way, even when no output folder is on them
    - Only real drives are listed. System and virtual mounts are left out
    - A folder on a location that the system does not report as a drive, such as some network shares, is not shown
- Header chips - One chip for each connected drive, with the drive's name and its free space (example: `C: 412 GB free`). **Show percentage** adds the percentage free (example: `C: 412 GB 9% free`), and **Show free** removes or adds the word `free`
    - The name is the drive letter on Windows, and the last part of the mount path on other systems (example: `recordings`), or `/` for the root
    - Hovering a chip shows the full path, the free space out of the total size with its percentage, and the output folders that are on the drive
    - Up to six chips are shown. The rest are collapsed into a `+N` chip, and hovering it lists them
    - The chips follow the order of the list in the Disk space card, so the drives at the bottom of the list are the ones collapsed into the `+N` chip
    - An added drive that is not connected is not shown in the header
    - Nothing is shown while no drive is known
- Low space - A drive is low when its free space is under the percentage of its size or under the number of GB set in the Disk space card (see [Settings tab](#settings-tab))
    - A low drive's chip is shown in the warning color, and its tooltip says `Low on space`. The `+N` chip is shown in the warning color while a drive in it is low
    - A low drive is also shown in the warning color in the Disk space card
    - A notification about a low drive starts its free space line with a warning sign (see [Notifications](#notifications))
- Order - The drives can be moved up and down in the Disk space card, and the order is saved. It decides the order of the header chips and which drives are collapsed into the `+N` chip
    - A drive that is not in the saved order, such as a new one, is put at the bottom
- Display - **Show percentage** adds the percentage free to the header chips and to the notifications, and **Show free** adds or removes the word `free` in the same places. The Disk space card always shows the percentage free
- Refresh - The free space is read in the background about every 30 seconds, and right away when an output folder or an added drive changes, so the window stays responsive
- Sizes - Shown in MB, GB or TB, where 1 GB is 1024 MB. The free space is the space available to your user, which can be less than the total free space of the drive

## Setup notices

- Checked at launch, whenever livestream settings, Posts sites or Posts accounts change and on **Re-check**, and shown as a **SETUP NEEDED** popup on the Livestreams and Posts tabs
    - ffmpeg was not found - Shown when ffmpeg is not on your `PATH`. Not shown if a site's command uses `--ffmpeg-location`, or on Windows if `ffmpeg.exe` is in the yt-dlp folder
    - yt-dlp was not found, gallery-dl was not found - Shown when an enabled Livestreams or Posts site uses the tool and its path is blank or a bare name, but no program is there. A blank path means the bundled copy on Windows and Linux, and your `PATH` on macOS. Paths with folders that you typed yourself are not checked. Every Livestreams site uses yt-dlp, and gallery-dl when **Stream checker** is **gallery-dl**. A Posts site uses gallery-dl when it is the post lister, and yt-dlp when it is not, or when videos are downloaded with yt-dlp
    - Firefox has no profile yet - Shown when a site's command uses `--cookies-from-browser firefox` and no Firefox cookie database is found
    - Plugin jj-tiktok-live, jj-tiktok-feed or snapchat_rsc is missing - Shown when a site's command uses a bundled plugin whose file is not in the `bin` folder (see [TikTok live plugin](#tiktok-live-plugin), [TikTok feed plugin](#tiktok-feed-plugin)). The notice names the folder to copy and where. The plugins are checked for the Tiktok Livestreams site, and for Posts sites that use the feed plugin or the `gallery-dl-custom` folder
    - Plugin jj-tiktok-live is not loading - Shown when the file is there but a check of the Tiktok Livestreams site did not get the plugin's `[jj-tiktoklive]` line. It clears when a check gets the line
- Close the popup with **X** or by clicking outside it. While notices remain, a **Problems found** button at the right of the tab bar on both tabs opens it again. It also opens by itself when a new notice appears, when you add a streamer or account while a notice remains, and at the next launch
- Command - The command that installs the missing ffmpeg, yt-dlp or gallery-dl on your system, with a **Copy** button
    - Windows - `winget install --id Gyan.FFmpeg --exact`, `winget install --id yt-dlp.yt-dlp --exact` or `winget install --id mikf.gallery-dl --exact`
    - macOS - `brew install ffmpeg`, `brew install yt-dlp` or `brew install gallery-dl`
    - Linux - The package manager command for your distribution (apt, dnf, pacman, zypper, apk or xbps). Distribution packages of yt-dlp and gallery-dl can be older than the bundled copies
- macOS - jj-dlp also looks for programs in Homebrew's folders (`/opt/homebrew/bin` and `/usr/local/bin`), including when it is opened from Finder
- **Re-check** button - Runs the checks again, and clears the recording problems shown under streamers
- Windows - Restart jj-dlp after installing a program, because a running app does not see new `PATH` entries
- Each notice is also written to the Log tab

## Problems

- Checker problems
    - An unexpected yt-dlp error is shown as a warning line under the site header, and the last check is shown as failed
    - A channel that is simply offline is not a problem. A Twitter/X livestream that X reports as no longer available is not a problem either
    - A gallery-dl listing that fails, for example because Firefox is not logged in to X, is shown the same way. The error names the streamer, so only that streamer's live time stops ending (see [Twitter/X livestreams](#twitterx-livestreams))
    - An error that names a streamer, such as a channel that does not exist, only stops that streamer's live time from ending. The other streamers of the site carry on as normal. An error that does not name a streamer, and a check that fails without printing any error, stops it for every streamer of the site (see [Live time](#live-time))
    - A check that fails without printing any error is also reported
    - A checker that prints nothing for 120 seconds is stopped. The streamers it had finished are updated as normal, and the streamer it was on and the ones after it are not checked, so they keep their last state until the next check. The Log tab gets a message that names the streamer and says how many streamers were not checked
    - Checker arguments that contain neither `--dump-json` nor `--simulate` are shown the same way, with a hint to add one of them. The checker is not run until the arguments are fixed (see [Settings tab](#settings-tab))
    - The warning clears on the next check that succeeds
    - The Log tab gets one message when a problem appears or changes, and one when it clears
- Recording problems
    - When a recorder exits unexpectedly, jj-dlp writes one message to the Log tab
    - When processes of a recorder cannot be ended after its main process exited, jj-dlp writes one message after 60 seconds, and one when it stops waiting for them after 120 seconds (see [Process panel](#process-panel-1))
    - Pausing, removing, quitting, and a recorder that exits normally are not problems
    - `RESTARTED N×` - Counts how many times the recorder started again after an unexpected exit, and stays until it is cleared (see [Restart warnings](#restart-warnings))
    - `INTERRUPT N×` and `ERROR N×` - Count the lines of the recorder's output that match the site's patterns, and stay until they are cleared (see [Output warnings](#output-warnings))
    - A failure that repeats with the same error is logged only the first time
    - Known setup problems show a warning with the fix under the streamer's row
        - ffmpeg is not installed
        - Firefox has no profile yet
        - The browser has its cookie database locked
    - The warning clears when a recording has run for 30 seconds or ends normally, or when you press **Re-check**
- Recording file problems
    - A recording whose file is missing or has stopped growing is shown as `STALLED N×` (see [Recording file checks](#recording-file-checks))
- If yt-dlp finds no cookies in the browser, a message is written to the Log tab once per live session, because the recording then runs without a login

## Recording file checks

- Recording file checks - Warn you when a recording's file is missing or stops growing, so a recording that is running but not saving is noticed
    - The checks only run once jj-dlp is sure which file the recording is writing (see below)
    - The check times are set per site on the Notifications page (see [Settings tab](#settings-tab)). Changes apply immediately, including to recordings that are already running
- Finding the file - jj-dlp finds the file in two ways, and only trusts it when both agree
    - ffmpeg - The output file on ffmpeg's command line
    - yt-dlp - jj-dlp adds `--print-to-file` options to the end of the recorder command, so yt-dlp writes the file name it plans to use to a small sidecar file (see [Sidecar files](#sidecar-files))
    - The two agree when yt-dlp's file name is the same as ffmpeg's output file. Relative names are resolved against the output folder
    - The recorder command needs `--no-part`. Without it ffmpeg writes to a temporary name, so the two never agree. The Site card shows a warning when `--no-part` is missing
- Not verified yet - Nothing is checked, and the **Open** button on the Processes tab is disabled
    - A recording that is still not verified after 2 minutes gets one warning in the Log tab
- Paths disagree - If ffmpeg's file and yt-dlp's file name still do not match after 5 seconds, the checks stay off for the rest of that recording
    - One warning with both paths is written to the Log tab. Nothing else is shown, and the recording carries on as normal
    - The next recording starts fresh
- Checks - Run for as long as the recorder runs, once the file is verified, and pause while the recorder is stopping
    - Warn if file doesn't exist after (seconds) - The file must exist this many seconds after it is verified. A missing file is `STALLED`, and so is a file that is removed later
    - Warn if file doesn't start growing after (seconds) - Growth is not checked until this many seconds after the file is verified
    - Warn if file stops growing for (seconds) - A file that has not grown for this many seconds is `STALLED`. The time counts from the last growth, or from the end of the growth delay if that is later. A file that exists but never grows is `STALLED` after both times together
    - Check for growth every (seconds) - How often jj-dlp looks at the file, so a problem can take up to this long to show
    - A file that cannot be read, such as one blocked by permissions, is treated like a missing file
- Live check - Made when a recording's file looks stalled, before it is marked `STALLED`. It runs the site's checker command with only that streamer's URL (see [Quick check](#quick-check))
    - Still live, or the check could not be made - The recording is marked `STALLED` as described below. The reason the check could not be made is written to the Log tab first
    - Not live - The stream has ended, so no `STALLED` chip, notification or restart is made. The streamer is shown as offline, its recorders are stopped, and one message is written to the Log tab (example: `<streamer>: checker confirmed stream has ended (no file growth in 120s)`)
    - Made whether or not quick check is on for the streamer. It is not made while the site's checking or the streamer's checking is paused, and the recording is marked `STALLED` at once
    - It is made once for each time the file looks stalled. If the file grows again before the answer arrives, the answer is ignored
    - The `STALLED` chip, the notification and the restart come as late as the check takes
- `STALLED N×` - A red chip shown next to `RECORDING` on the streamer row and in Compact view, and in the State column of the Processes tab, where the status dot also turns red, and where N is the number of times a recording of the streamer has stalled in the live time (see [Livestreams tab](#livestreams-tab), [Compact view](#compact-view) and [Processes tab](#processes-tab))
    - A warning is written to the Log tab when a recording becomes `STALLED`, with the reason
    - Count - Goes up by 1 each time a recording becomes stalled. It starts again from 1 at the first stall of a new live time (see [Live time](#live-time))
        - Clearing the chip does not reset it, so the next stall in the same live time carries on from the count it had
    - Staying - The chip stays after the file is growing again, and one message is written to the Log tab when the file recovers. It stays until it is dismissed or clears itself
    - Clicking the chip - Hides the chip for that streamer and keeps its count, without changing any other streamer (see [Livestreams tab](#livestreams-tab))
    - **Clear warnings** button - Hides every chip and keeps the counts (see [Livestreams tab](#livestreams-tab))
        - A chip that is hidden while the file is still stalled stays hidden until the file is growing again. A later stall is shown as normal
        - The Log tab messages are not changed, and the recording carries on as normal
    - Automatic clearing - When **Clear warnings after (minutes, 0 = never)** is above 0, the chip is cleared once that many minutes have passed since the file was growing again. The time does not run while a recording of the streamer is stalled. 0 turns it off, so the chip stays until you clear it. The count is kept
        - It is checked about every 30 seconds, so a chip can stay a little longer than the time set
    - The whole streamer row is colored red while a recording is stalled, and yellow once it has recovered but the chip is still shown. Red takes priority over the yellow color of `RESTARTED N×`
    - The **Warn** switch of the **Stalled** row turns the chip off for the site, and no chip is shown while all warnings are disabled globally. The checks still run, and the Log tab messages and the stalled notification are not changed (see [Notifications](#notifications))
    - The counts are not saved, so they are gone after jj-dlp restarts. Removing a streamer removes its count
- Open button - On each recorder card on the Processes tab. Opens the file the recorder is writing, in your default app
    - The `RECORDING` chip on the Livestreams tab, and `REC` in Compact view, do the same once the file is confirmed (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - Disabled until the file is verified and exists
    - If the file is not found when you click, a message is written to the Log tab
    - A file that is still being written only plays in players if its format allows it. A file with its index at the end, such as a regular mp4, may not play until the recording ends

### Sidecar files

- One small file per streamer, named after the streamer's id, in the `sidecars` folder inside the settings folder (see [Settings](#settings))
- Written by yt-dlp while a recording starts, and deleted when that streamer's last recorder is gone. The folder is emptied at launch
- The options jj-dlp adds are part of the recorder's full command line in the Process panel and in the `start:` line of the streamer's log file (see [Process panel](#process-panel-1) and [Log files](#log-files))

## Restart stalled recordings

- Restart stalled recordings - Stops a recording that has become `STALLED` and starts it again, so a recorder that has stopped writing its file does not carry on without producing one
    - Set per site with **Restart stalled recordings** in the Site card (see [Settings tab](#settings-tab)). There is no setting for a single streamer
    - It depends on the recording file checks, because a recording is only restarted once it is `STALLED` (see [Recording file checks](#recording-file-checks))
- When it restarts - As soon as a recording becomes `STALLED`, while the streamer is still being recorded
    - A streamer that is paused, switched off by its schedule, or about to be stopped for another reason is not restarted (see [Schedule](#schedule) and [Recording Priority](#recording-priority))
    - The recorder is stopped in the same way as for a paused streamer, so a recorder that does not exit on its own is stopped after a short wait, and the new recording starts once the old one is gone (see [Stopping behaviour](#stopping-behaviour))
    - The new recording is named by the auto-suffix setting (see [Auto-suffix](#auto-suffix))
    - It does not count as a restart (see [Restart warnings](#restart-warnings))
    - It does not depend on the **Warn** switch or the **Notify** switch of the **Stalled** row. The chip and the notification work as normal (see [Recording file checks](#recording-file-checks) and [Notifications](#notifications))
- Ended streams - A recording whose stream has ended is not restarted, because it is not marked `STALLED` (see [Live check](#recording-file-checks))
- Post-live recordings - When yt-dlp reports that the livestream has ended and YouTube is still processing it (`live_status=post_live`), that recorder is stopped at once and the streamer is shown as offline. This stops a recorder started just after a stream ended from downloading the whole stream again
    - It applies to every recorder started with yt-dlp, not only restarted ones, and does not depend on **Restart stalled recordings**
    - `<streamer>: stream has ended (post-live), stopping recording` - Written to the Log tab each time
- Limit - At most 20 stalled recordings are restarted for a streamer during one live time (see [Live time](#live-time))
    - Once the limit is reached, no more are made until the live time starts over, the recording is left as it is, and the Log tab gets one message
    - The count is not saved, so it starts again from 0 after jj-dlp restarts
- Log tab - Messages are only written while **Restart stalled recordings** is on for the site (see [Log tab](#log-tab))
    - `<streamer>: restarting stalled recording (n/20): <reason>` - Each time a recording is restarted, with how many have been made in the live time out of the limit and the reason it stalled (example: `no file growth in 120s`)
    - A message that the limit has been reached - Once for each live time
- A change to the setting applies from the next stall

## Restart warnings

- Restart warnings - Show when a recorder keeps starting again, so a recording that exits over and over is noticed even when the streamer looks like it went offline
    - Shown as a `RESTARTED N×` chip on the streamer row and in Compact view (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - The settings are per site, on the Notifications page (see [Settings tab](#settings-tab))
- What counts as a restart - A new recorder starts for a streamer within **Consider a stream ended after (minutes)** of the previous recorder exiting on its own
    - An exit counts whether the recorder failed or exited normally, with exit code 0
    - The first recorder of a streamer is never a restart
    - An exit that is not followed by a new recorder is not a restart, so a stream that simply ends is not counted
    - A new recorder that starts after more than that many minutes is not counted
    - Pausing or removing a streamer, and quitting jj-dlp, are not counted. Pausing and then turning **Record** back on is not a restart either
    - Stopping a recorder at the end of a split, and the recorder of the new part, are not counted (see [Split recordings](#split-recordings))
    - It does not matter whether the recorder produced a file, or whether the checker reported the streamer offline in between
- Chip - `RESTARTED N×`, where N is the number of restarts
    - Shown once N reaches **Warning threshold (restarts)**. Lower counts are still kept, so the chip appears when the threshold is reached
    - The **Warn** switch of the **Restarts** row turns the chip off for the site, and no chip is shown while all warnings are disabled globally. The counts are still kept, so the chip is shown again when the switch is turned back on
    - Changing the threshold applies immediately
    - The whole streamer row is also colored yellow while the chip is shown, unless a recording is stalled, which colors it red
    - Stays until it is cleared. It is not cleared when the streamer goes offline, or when a recording runs without problems
- Clearing
    - **Clear warnings** button - Shown on the Livestreams tab, only while at least one `RESTARTED N×`, `INTERRUPT N×`, `ERROR N×` or `STALLED N×` chip is showing. Hides every chip, and keeps the restart, interrupt, error and stall counts of every streamer (see [Output warnings](#output-warnings) and [Recording file checks](#recording-file-checks))
    - Clicking the chip - Hides the chip of that streamer and keeps its count, without changing any other streamer. The chip is a glowing button (see [Livestreams tab](#livestreams-tab))
    - Automatic clearing - When **Clear warnings after (minutes, 0 = never)** is above 0, a streamer's chip is cleared once that many minutes have passed since its latest restart. 0 turns it off, so chips stay until you clear them
        - It is checked about every 30 seconds, so a count can stay a little longer than the time set
    - A cleared count is kept, so the next restart in the same live time carries on from it, and the chip is shown again once the count has reached the threshold. The next restart in a new live time starts the count again from 1 (see [Live time](#live-time))
- The counts are not saved, so they are gone after jj-dlp restarts
- Removing a streamer removes its counts

## Output warnings

- Output warnings - Show when a recorder's output has lines that match patterns, so an interruption or an error in a recording is noticed 
    - Shown as `INTERRUPT N×` and `ERROR N×` chips on the streamer row and in Compact view (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - The patterns and the **Warn** and **Notify** switches are set per site, on the Notifications page (see [Settings tab](#settings-tab))
- Warn switches - The **Warn** switches of the **Interrupts** and **Errors** rows turn `INTERRUPT N×` and `ERROR N×` on or off for the site, without having to clear the patterns
    - While the **Warn** switch of a row is off, no lines are counted for its chip. No chip is shown while all warnings are disabled globally
    - While both the **Warn** and **Notify** switches of a row are off, no lines are matched for it, no Log tab message is written, and its pattern box is shown blank and greyed out and cannot be edited. The patterns are kept, and shown again when a switch is turned on
    - Chips that are already showing are not removed. Use **Clear warnings** to clear them (see below)
    - The switches apply from the next line of output, including to recordings that are already running
- Notify switches - The **Notify** switches of the **Interrupts** and **Errors** rows send a notification when a line matches that kind (see [Notifications](#notifications))
    - A **Notify** switch works without its **Warn** switch, so a notification can be sent without a chip being shown
- Patterns - **Interrupt patterns** decide `INTERRUPT N×`, and **Error patterns** decide `ERROR N×`
    - Separate the patterns with `|`
    - A line matches when it contains any of the patterns, in any upper or lower case, anywhere in the line. A pattern is plain text, not a regular expression
    - Spaces around a pattern, and empty entries, are ignored
    - While the **Notify** or **Warn** switch of the row is on, the pattern box is required. It has a red border while it is blank, and **Save changes** is unavailable until it has a value
    - A blank field is only possible while both switches of its row are off, and it is not replaced by a default (see [Site defaults](#site-defaults))
- What is shown - The **Output** panel of a recorder card on the Processes tab shows the same lines (see [Process panel](#process-panel-1)). If jj-dlp falls behind, the panel skips the oldest waiting lines. Matching happens before that, so no match is missed
- What is scanned - Every line of the recorder's stdout and stderr, which includes the lines ffmpeg prints, because yt-dlp passes them through
    - Progress lines that ffmpeg rewrites in place are not scanned
    - The checker's output is not scanned
    - Scanning does not depend on the log switches (see [Log files](#log-files))
- Chip - `INTERRUPT N×` or `ERROR N×`, where N is the number of matching lines
    - Shown as soon as N is 1. There is no threshold setting
    - `ERROR N×` is not shown for a streamer while `INTERRUPT N×` has also been triggered in the same live time. Dismissing or clearing the `INTERRUPT N×` chip does not bring it back, and the error count is still kept. It is shown again at the first matching error line of a new live time
    - Each matching line adds 1, so a single interruption can print many matching lines and raise N by more than 1
    - The counts are kept for each streamer when the recorder starts again, and when the streamer goes offline. A count is also kept when its chip is cleared, and starts again from 1 only at the next matching line of that kind in a new live time
    - The whole streamer row is also colored yellow while either chip is shown, unless a recording is stalled, which colors it red
- Log tab - One message is written the first time each kind matches for a streamer in a live session. Later matches in the same live session only change the count (see [Log tab](#log-tab))
    - The message ends with the pattern that matched, in lower case, and the time since the recorder started in `HH:MM:SS` (example: `recorder output matched an error pattern: packet corrupt at 00:12:34`). When a line matches several patterns of the same kind, the first one in the field is shown
    - Each kind is written again in the next live session
- Log tab summary - One more message per kind is written when a recorder ends, listing when its output matched, as `{streamer}: {file name} recording ended with errors detected at: 00:01:10, 00:14:32` (or `interrupts`). The file name is left out when the recording's file was not verified
    - The times are the time since that recorder started, in `HH:MM:SS`, and a recorder that starts again, or a new part, has its own message and its own clock
    - Every matching line is counted, whether or not its chip is showing, hidden or dismissed. Several lines in the same second are listed once
    - Up to 20 times are listed in full. With more, one time per 5 minutes is listed, then one per 30 minutes if that is still more than 20, and then the first 20, each followed by the total and how it was reduced, such as `(1284 total, 1 per 30 min, first 20 shown)`
    - Nothing is written for a kind that did not match, and the times are lost if jj-dlp is closed while the recorder is running
- Clearing
    - **Clear warnings** button - Shown on the Livestreams tab, while any warning chip is showing. Hides every chip, and keeps the interrupt and error counts of every streamer, together with the restart counts and the stall counts (see [Restart warnings](#restart-warnings))
    - Clicking a chip - Hides the chip of that kind for that streamer only, and keeps its count. The other kind and the other streamers are not changed. Each chip is a glowing button (see [Livestreams tab](#livestreams-tab))
    - Automatic clearing - When **Clear warnings after (minutes, 0 = never)** is above 0, the chip of a kind is cleared once that many minutes have passed since its latest matching line, and the other kind is not changed. 0 turns it off, so chips stay until you clear them
        - It is checked about every 30 seconds, so a count can stay a little longer than the time set
    - A cleared count is kept, so the next matching line of that kind in the same live time carries on from it and shows the chip again. A matching line in a new live time starts the count again from 1 (see [Live time](#live-time))
- Changing the patterns applies from the next line of output, including to recordings that are already running
- The counts are not saved, so they are gone after jj-dlp restarts
- Removing a streamer removes its counts

## Notifications

- Notifications - Tell you when a streamer goes live, and optionally when a recording becomes `STALLED` or `RESTARTED N×`, or when a recorder's output matches an interrupt or error pattern
    - The settings are per site, on the Notifications page of the Settings tab (see [Settings tab](#settings-tab))
    - Each streamer can follow the site's **Enable Notifications** switch, or turn notifications on or off for itself (see [Streamer settings](#streamer-settings))
    - Channels - **Desktop Notifications** and **Mobile Notifications (ntfy)** are turned on separately. They can only be changed while the site's **Enable Notifications** switch is on, and are shown off while it is off
        - Desktop Notifications - A native toast on Windows, and `notify-send` on Linux. macOS has no desktop notifications, so only ntfy is used there
        - Clicking a toast (Windows only) - Restores the window if it is minimized and brings it to the front. A notification about a streamer opens the **Livestreams** tab, one about new posts opens the **Posts** tab, and a test notification leaves the tab as it is
            - Nothing happens once jj-dlp has been closed
            - Windows may only flash the taskbar button instead of bringing the window to the front
        - Windows toasts are shown under the name and icon of jj-dlp. jj-dlp registers these for the current user in the registry, under `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\jj-dlp`, the first time it shows a toast. If that fails, toasts are shown as Windows PowerShell and a line is written to the Log tab
        - Mobile Notifications (ntfy) - Sends the notification to the topic in **ntfy topic (example: j73hd92xl)**, so it reaches the ntfy app on your phone. The notification is sent through `ntfy.sh`. A site with a blank topic uses the global ntfy topic (see below)
        - Tapping an ntfy notification opens the streamer's stream URL
        - Nothing is sent when both channels are off, and the **Notify** switches of the site's notifications and warnings list are greyed out (see [Settings tab](#settings-tab))
        - The **ntfy topic** box cannot be edited, and has no hint text, while the site's **Enable Notifications** switch or **Mobile Notifications (ntfy)** is off
    - Global switches - Set on the **General** sub-page of the Notifications page (see [Settings tab](#settings-tab))
        - **Disable all notifications globally** - Sends no notification of any kind for any site, Livestreams or Posts, without changing the sites' own settings. The notification controls of every site are greyed out while it is on
        - **Disable all warnings globally** - Shows no warning chip for any site, without changing the sites' own settings. The **Warn** controls of every site are greyed out while it is on. Notifications are not affected
        - Global ntfy topic - The topic used by every site, Livestreams or Posts, whose own ntfy topic is blank. A site's own topic is used when it has one
            - The site's topic box shows the global topic as hint text while it is blank. Nothing is shown when no global topic is set
            - A site can be saved with a blank topic while the global topic is valid, and **Send test** uses the global topic in the same way
- What is sent
    - Went live - Sent when a streamer's live time starts (see [Live time](#live-time)). Needs the **Notify** switch of the **Live** row on the site
        - A streamer who goes offline and comes back sooner than **Consider a stream ended after (minutes)** keeps the same live time, so no second notification is sent
        - Pausing and then turning **Record** back on does not start a new live time, so it sends nothing
        - A second went live notification is sent when an intro delay ends and recording starts (see [Intro delay](#intro-delay))
        - A second went live notification is also sent when a streamer that was waiting for a free recording slot starts recording (see [Recording Priority](#recording-priority))
        - The title is `<streamer> is live`, and the body is described below
    - Stalled - Sent once when a recording becomes `STALLED` (see [Recording file checks](#recording-file-checks)). Needs the **Notify** switch of the **Stalled** row on the site
        - It is not sent again while the recording stays `STALLED`, and hiding the chip with **Clear warnings** does not send anything
        - The title is `<streamer>: recording stalled`, and the body shows the site
    - Restarted - Sent when the restart count reaches **Warning threshold (restarts)** (see [Restart warnings](#restart-warnings)). Needs the **Notify** switch of the **Restarts** row on the site
        - Later restarts are not sent while the chip is showing. The first restart after the chip has been cleared is sent again, because the chip is shown again
        - The title is `<streamer>: recording restarted`, and the body shows the site and the number of restarts
    - Interrupt - Sent when a line of the recorder's output matches an interrupt pattern (see [Output warnings](#output-warnings)). Needs the **Notify** switch of the **Interrupts** row on the site
        - It follows the cooldown, so a recording that prints many matching lines sends one notification for each cooldown period
        - The title is `<streamer>: recording interrupted`, and the body shows the site
    - Error - Sent when a line of the recorder's output matches an error pattern. Needs the **Notify** switch of the **Errors** row on the site
        - The title is `<streamer>: recording error`, and the body shows the site
- Free space line - A last line added to every notification, with the free space left on the drive of the output folder the notification is about (example: `💾 412 GB free on D:`) (see [Disk space](#disk-space))
    - The line follows the **Show percentage** and **Show free** switches (example: `💾 412 GB 9% free on D:`)
    - Went live, stalled, restarted, interrupt and error notifications use the folder the streamer's recordings are saved in. New posts notifications use the site's download folder. **Send test** uses the output folder in the Site card as it is now
    - When the drive is low on space, the line starts with a warning sign instead (example: `⚠️ 12 GB free on D:`)
    - The space is read when the notification is sent. The line is left out when the drive cannot be found
    - It is sent to the desktop and ntfy channels, in the same way as the rest of the notification
- Went live notification body - Up to four lines, in this order
    - Status - A colored dot and `Status:`, followed by `Recording` or `Not recording`
        - `Recording (confirmed)` with a red dot - The streamer is being recorded, and **Wait for confirmed growth** is on, so the file was seen growing first
        - `Recording (unconfirmed)` with a red dot - The streamer is being recorded, and **Wait for confirmed growth** is off, so the notification is sent as soon as the streamer is seen live
        - `Not recording` with a yellow dot - The streamer is not being recorded
    - Reason - Shown only when the status is `Not recording`
        - `Reason: Disabled` is shown when **Record** is turned off for the streamer (see [Livestreams tab](#livestreams-tab))
        - `Reason: Intro Delay` is shown while the streamer's intro delay has not ended (see [Intro delay](#intro-delay))
        - `Reason: Lower priority` is shown when the recording limit is reached and no streamer that is recording has a lower priority (see [Recording Priority](#recording-priority))
    - Warning - A yellow dot and `Warning: evicted <streamer>`, with one line for each streamer that was stopped to make room for this one. Only shown when a streamer was stopped (see [Recording Priority](#recording-priority))
    - Site - `Site:` and the name of the streamer's site
- Wait for confirmed growth - Holds the went live notification until the recording file is seen growing (see [Recording file checks](#recording-file-checks))
    - Only applies to the went live notification, and only while the streamer is being recorded. A streamer with **Record** turned off, or one that is waiting out an intro delay, has nothing to confirm, so the notification is sent right away
    - The notification is dropped, and not sent later, when the stream ends before the file is seen growing, or when **Record** is turned off for the streamer while it is held
    - Stalled, restarted, interrupt and error notifications are never held
- Notification Cooldown - The minutes that must pass before the same kind of notification is sent again for the same streamer
    - Went live, stalled, restarted, interrupt and error notifications have separate cooldowns, and each streamer has its own
    - The time is counted from the last notification that was sent. A notification that was held, dropped or skipped does not start it
    - The went live notification that follows an intro delay ignores the cooldown (see [Intro delay](#intro-delay))
    - 0 turns the cooldown off
    - The cooldown times are not saved, so they start again after jj-dlp restarts
- Notification Timeout - How many seconds the desktop notification is shown. It is a request, and the system decides
    - Windows - The nearer of the system's short and long toast times is used
    - Linux - Passed to `notify-send`. Some notification daemons ignore it
    - ntfy notifications have no timeout
- Already live at launch - A streamer who is already live at their first check after jj-dlp starts sends a went live notification only while **Notify when already live at launch** is on for the site
    - Applies to a streamer added while jj-dlp is running too
    - With it off, the first check sends nothing
    - A live time that was saved and is still open after a restart is not a new live time, so it sends nothing either way (see [Live time](#live-time))
- Send test - The **Send test** button on the Livestreams sub-page of the Notifications page sends a test notification to the channels that are turned on there
    - It uses the values on the page as they are now, so it can be used before they are saved
    - It ignores the **Enable Notifications** switch, the cooldown and the global switch that disables notifications
    - Unavailable while **Desktop Notifications** and **Mobile Notifications (ntfy)** are both off, or while **Mobile Notifications (ntfy)** is on and neither the site's topic nor the global topic is valid
    - One message is written to the Log tab, and a message is added if a channel fails (see [Log tab](#log-tab))
- Problems
    - A failed desktop or ntfy notification writes a message to the Log tab. The notification is not sent again
    - Linux - If `notify-send` is not installed, one message is written to the Log tab per session. **Send test** always shows it

## Recording subfolders

- Recording subfolders - Saves each recording in a subfolder, or nested subfolders, of the output folder instead of directly in it
    - Set per site in the Site card, and per streamer in the streamer's settings (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
    - Layouts - Shown with `\` on Windows and `/` on other systems. The examples are for the site `Twitch` and the streamer `Emiru`
        - `No subfolder` - `<output folder>\<filename>.mp4`
        - `streamer\` - `<output folder>\Emiru\<filename>.mp4`
        - `site\` - `<output folder>\Twitch\<filename>.mp4`
        - `streamer\site\` - `<output folder>\Emiru\Twitch\<filename>.mp4`
        - `site\streamer\` - `<output folder>\Twitch\Emiru\<filename>.mp4`
    - Default - `streamer\`, for new sites and for sites that were saved before this setting existed
    - Inherit - A streamer can use its own layout, or **Inherit** to use the layout of its site. A streamer that inherits follows the site whenever the site's layout changes
    - Folder names - The site name and the streamer name are used as the folder names
        - Characters that cannot be used in a folder name (`<>:"/\|?*` and control characters) are replaced with `_`
        - Trailing dots and spaces are removed
        - A name Windows does not allow, such as `CON`, `NUL`, `COM1` or `LPT1`, gets a `_` in front, on every system
        - A blank name becomes `_`
- Effective path - Shown in the Site card and in the streamer's settings, so you can see where recordings will be saved
    - Example: `Effective path: C:\Users\owner\Videos\jj-dlp\Twitch\Emiru\<filename>.mp4`
    - The output folder is the site's output folder, or the global one if the site has none, shown as a full path
    - `<filename>.mp4` is a placeholder. The real file name comes from the `--output` template in the recorder command
    - The Site card shows `<streamer>` in place of the streamer's name, because it applies to every streamer of the site. It follows the site name and output folder as you edit them
    - The streamer's settings show the streamer's own name, and the layout that streamer uses, including an inherited one
- How it works - jj-dlp adds an `--output` option to the end of the recorder command when a recording starts, with the subfolders in front of the `--output` template of the command
    - If the recorder command has no `--output`, yt-dlp's default template, `%(title)s [%(id)s].%(ext)s`, is used
    - `No subfolder` adds nothing
    - Only a plain `--output` template is changed. An `--output` for another type of file, such as `thumbnail:`, is left as it is
    - A recorder command typed with the short `-o` is read the same way as `--output`
    - The subfolders are created by yt-dlp when the recording starts
    - The recording file checks follow the file into the subfolders (see [Recording file checks](#recording-file-checks))
    - The added option is part of the recorder's full command line in the Process panel and in the `start:` line of the streamer's log file (see [Process panel](#process-panel-1) and [Log files](#log-files))
    - From the second part of a recording, the `_partN` suffix is added to the template too, with or without subfolders (see [Split recordings](#split-recordings))
- Absolute `--output` path - If the `--output` template of the recorder command is an absolute path (example: `D:\recordings\%(title)s.%(ext)s`), no subfolders are added
    - A warning is shown under the Effective path in the Site card and in the streamer's settings, unless the layout is `No subfolder`
- A layout change applies to the next recording. A recording that is already running keeps its folder
- Changing a layout, or renaming a site or streamer, does not move recordings that are already saved

## Split recordings

- Split recordings - Starts a new file after a set number of minutes, so a long stream is saved as several parts
    - Set per site in the Site card, and per streamer in the streamer's settings (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
    - Split length - The minutes each part runs before the next part starts, counted from when that part's recorder started
    - Inherit - A streamer uses the site's switch and length, and follows the site whenever they change
    - On - Splits this streamer even when the site's switch is off. It uses the streamer's own length, which must be entered
    - Off - Never splits this streamer
    - Used by the GUI and `--no-gui`. `--engine-only` has no settings layer, so it ignores splitting and suffixes (see [Command-line modes](#command-line-modes))
- Part names - Part 2 and up have `_partN` added before the file extension of the `--output` template (example: `<filename>_part2.mp4`)
    - The first part has no suffix while it is the only part. When part 2 is recording, the first file is renamed to `_part1`, so the parts sort together
    - The suffix is added in the same subfolder, and to an absolute `--output` path too (see [Recording subfolders](#recording-subfolders))
    - The first file is renamed after the recorder that wrote it has exited. It is left as it is when its path was never verified, or when a file with the `_part1` name already exists, and a message is written to the Log tab
- How a split works - The next part starts while the current part keeps recording, so nothing from the stream is missed
    - The old recorder is stopped once the new part's file is seen growing (see [Recording file checks](#recording-file-checks))
    - Both recorders are shown on the Processes tab until the old one has exited (see [Processes tab](#processes-tab))
    - Stopping the old recorder does not count as a restart, and does not show `STALLED` (see [Restart warnings](#restart-warnings))
    - The new part has 30 seconds plus two **Check for growth every (seconds)** times of the site's recording file checks to be seen growing. If it is not, or its recorder exits first, the new recorder is stopped, the current recording carries on and the split is tried again once after 1 minute. If that try fails too, the split is not tried again for the rest of that live time
    - The recorder command needs `--no-part`, because the new part cannot be seen growing without a verified file. Without it every split fails, and after the one retry splitting stops for that live time
- Changing - Turning splitting on, off or changing the length applies to recordings that are already running, counted from when the current part started
    - A split that has already started is finished
    - Pausing or removing a streamer, or the stream ending, stops the recorders and any split in progress
- Part numbers are saved with the live time, so they carry on after jj-dlp restarts. A new live time starts again at the first part (see [Live time](#live-time))
- Log tab - A message is written when the next part starts, when it is recording, when it is not seen growing in time, and when a file is renamed or cannot be renamed (see [Log tab](#log-tab))

### Auto-suffix

- Auto-suffix - Names a recording that starts again during the same live time with the next `_partN`, so the new recording does not use the name of the file the earlier one wrote
    - Set per site with **Name restarted recordings _partN**, and per streamer with **Inherit**, **On** or **Off** (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
    - Applies whenever a new recorder starts for a streamer who has already recorded during the same live time (see [Live time](#live-time))
        - After a recorder exits unexpectedly or normally
        - After **Record** is turned off and on again
        - After jj-dlp restarts while the stream is still live
    - The first file is renamed to `_part1` once the new recording's file is seen growing, in the same way as for a split (see [Split recordings](#split-recordings) and [Recording file checks](#recording-file-checks))
        - A new recorder that ends without a file being seen growing leaves the first file with its own name, so a lone `_part1` file is not left behind
    - With it off, the new recorder uses the same file name as before
    - A recorder that fails to start does not use up a part number. The number only moves on once a recorder has actually started, so the first file saved after failed attempts is not given a higher number than it needs
    - A recorder that ends without having created a file does not use up a part number either. The next recording reuses the number, so no `_partN` is skipped. A recording whose file was created always moves the number on, so the file is never overwritten
    - Closing the window, or quitting jj-dlp in any other way, does not use up a part number either. The recording that starts after jj-dlp is opened again carries on from the next number, so no `_partN` is skipped
    - A streamer whose recordings are split, or whose intro is split, still gets the suffix after a restart when auto-suffix is off, so a new part never uses the name of an earlier one

## Upgrade quality

- Upgrade quality - Restarts a recording once when the stream starts offering a higher quality than the one being recorded, so a stream that goes live at a lower quality and later rises is not recorded at the lower quality for the rest of the stream
    - Set per site with **Upgrade quality when available** in the Site card, and per streamer with **Inherit**, **On** or **Off** (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
    - Inherit - A streamer uses the site's switch, and follows the site whenever it changes
    - On and Off - Apply to this streamer only, whatever the site's switch is
    - Only applies to livestream recordings, not to Posts
    - Used by the GUI and `--no-gui`. `--engine-only` has no settings layer, so it ignores it (see [Command-line modes](#command-line-modes))
- Stream quality - Read from the checker's output at every check, so it needs `--dump-json` in the site's checker arguments (see [Settings tab](#settings-tab))
    - It is the resolution of the format yt-dlp would record, with its frame rate when the output has one
    - A checker that uses `--simulate` reports no quality, so nothing is upgraded for that site
- Recording quality - The resolution and frame rate that ffprobe reads from the recording file once it is confirmed (see [Resolution](#resolution) and [Recording file checks](#recording-file-checks))
    - Each new recorder is read again, so the recording quality always follows the file that is being written now
    - Nothing is upgraded while the recorder has no confirmed file
- Armed - The stream quality is only trusted once it has been matched to a real file, because the two can disagree
    - Armed when the resolution of the recording matches a stream quality that the checker has reported during the same live stream, including checks made before the recording started
    - Frame rate - When both the checker output and ffprobe give a frame rate, and the two are within 1 frame per second, the frame rate is compared as well. Otherwise only the resolution is compared
    - Not armed - No upgrade is made while it is not armed. A later check that matches the recording arms it
    - One message is written to the Log tab when it is still not armed 60 seconds after the recording was first read (see [Log tab](#log-tab))
- When it upgrades - Once armed, a check that reports a higher quality than the recording restarts the recording
    - Higher - A larger picture, whatever the frame rate, so a larger resolution at a lower frame rate is an upgrade. When the frame rate is compared, the same size at a frame rate more than 1 frame per second higher is an upgrade too
    - A lower quality, or the same quality, never restarts a recording
    - The recorder is stopped, in the same way as when a streamer is paused, and a new recorder starts right away, which picks the best quality yt-dlp offers (see [Stopping behaviour](#stopping-behaviour))
    - It does not count as a restart, and does not show `STALLED` (see [Restart warnings](#restart-warnings))
    - A streamer that is about to be stopped for another reason, such as its priority, is not restarted (see [Recording Priority](#recording-priority))
    - One message is written to the Log tab with the old and the new quality
- Once per live stream - A recording is upgraded once for each live time, even when the new recording is not at the higher quality, so a recording is never restarted over and over (see [Live time](#live-time))
    - It is counted when the restart starts
    - It is saved, so it carries on after jj-dlp restarts. A new live time can be upgraded again
- File name - The new recording follows the same rules as any other recording that starts again (see [Auto-suffix](#auto-suffix) and [Split recordings](#split-recordings))
    - With auto-suffix on, the new recording is the next `_partN`
    - With auto-suffix off and no splitting, the new recording uses the same file name as before
- Log tab - Messages are only written while upgrade quality is on for the streamer (see [Log tab](#log-tab))
    - `upgrading quality` - When a recording is restarted for a higher quality, with the old and the new quality (example: `1280x720@30 -> 1920x1080@60`)
    - `quality upgrade not armed` - When it is still not armed after 60 seconds, with the stream quality and the recording quality that did not match
    - `quality upgrade inactive` - Once for each live stream, when a check of a live stream reports no resolution, or when ffprobe cannot read the recording. The reason for an ffprobe problem is also written, as described in [Resolution](#resolution)
    - Nothing is written when the recording file is never confirmed
- A change to the setting applies from the next check or the next time the recording is read

## Quick check

- Quick check - Checks a streamer again on its own shortly after its recording ends, so a stream that ends and then starts again is picked up without waiting for the site's next check
    - On by default - New sites start with it on.
    - The delay is 45 seconds when **Quick check after (seconds)** is blank
    - Set per site with **Quick check ended streams** and **Quick check after (seconds)** in the Site card, and per streamer with **Inherit**, **On** or **Off** (see [Settings tab](#settings-tab) and [Streamer settings](#streamer-settings))
    - Inherit - A streamer uses the site's switch, and follows the site whenever it changes
    - On and Off - Apply to this streamer only, whatever the site's switch is
    - The delay is set per site, and is used by every streamer of the site that has quick check on
    - Meant for sites where a check takes a long time, because the more streamers a site has, the longer a check takes, and a streamer that starts again right after ending would otherwise wait for the whole check
    - Only applies to livestream recordings, not to Posts
    - Used by the GUI and `--no-gui`. `--engine-only` has no settings layer, so it ignores it (see [Command-line modes](#command-line-modes))
- When it runs - Once the delay has passed after a recording ends
    - Armed - A recording arms it once its file is confirmed (see [Recording file checks](#recording-file-checks)). A recording whose file is never confirmed does not arm it
    - A recording that ends on its own counts, whether the recorder failed or exited normally. Pausing or removing a streamer, a schedule or a priority switching it off, a quality upgrade and quitting jj-dlp do not, because the recorder is stopped on purpose (see [Restart warnings](#restart-warnings))
    - With split recordings, it starts when the streamer's last recorder has exited (see [Split recordings](#split-recordings))
    - The delay is counted from when the recorder exits
    - Once - One quick check is made for each recording that ends. A new recording has to be confirmed before it can arm another one, so quick checks never repeat on their own
    - A new recording that starts before the check is due, from the site's regular check or by turning **Record** on, cancels it
    - Skipped when it is due - The check is not made when the streamer is paused or removed, the site's checking or the streamer's checking is paused, quick check has been turned off for the streamer, or the streamer is already shown as live or recording
- The check - Runs the site's checker command with only that streamer's URL (see [Settings tab](#settings-tab))
    - Runs alongside the site's regular check and does not wait for it
    - A site runs one quick check at a time. When several streamers are due together, they wait in turn, and a streamer waits in the queue only once
        - The live check of a recording that stopped growing waits in the same queue, and is made while the streamer is recording (see [Recording file checks](#recording-file-checks))
    - A streamer that is seen live is recorded as normal, so the intro delay and the priority still apply (see [Intro delay](#intro-delay) and [Recording Priority](#recording-priority))
    - A streamer that is not seen live, or a check that fails, changes nothing more. It is not tried again, and the site's regular checks carry on as normal
    - It does not change the check time or the problem warning shown in the site header (see [Livestreams tab](#livestreams-tab))
    - A check that started earlier never replaces the result of a check that started later, so a slow regular check that started before a quick check does not mark the streamer offline again
- New streamers - A streamer that is added is checked once with the same one-streamer check, and the site's regular check does not run at once because of it
    - The streamer joins the site's regular checks from their next scheduled run
    - Made whether or not quick check is on for the streamer, and it does not count towards the limit below
    - Not made when the site's checking or the streamer's checking is paused. A site that is created by adding its first streamer checks that streamer in its own first check
    - A message that the check failed is written to the Log tab as `<streamer>: quick check failed: <reason>`
- Unpaused streamers - A streamer whose **Pause checking** is turned off is checked once with the same one-streamer check, and the site's regular check does not run at once because of it (see [Streamer settings](#streamer-settings))
    - The streamer joins the site's regular checks from their next scheduled run
    - Made whether or not quick check is on for the streamer, and it does not count towards the limit below
    - Not made when the site's checking or the streamer's checking is paused, or when the streamer is recording. A check frequency that no other streamer of the site uses starts that call with its first check, which checks the streamer instead
    - Pausing a streamer, and removing one, does not run any check
    - A message that the check failed is written to the Log tab as `<streamer>: quick check failed: <reason>`
- Limit - At most 20 quick checks are made for a streamer during one live time (see [Live time](#live-time))
    - A check counts when it is made, whether or not the streamer is seen live
    - Once the limit is reached, no more are made until the live time starts over, and the Log tab gets one message
    - The count is not saved, so it starts again from 0 after jj-dlp restarts
- Log tab - Messages are only written while quick check is on for the streamer (see [Log tab](#log-tab))
    - `<streamer>: running a quick check to verify stream has ended (n/20)` - Each time a quick check is made, with how many have been made in the live time out of the limit
    - A message that the limit has been reached - Once for each live time
    - A message that the check failed, with the reason - When the checker cannot be run or reports an error
- A change to the setting applies from the next recording that ends, and turning it off also cancels a quick check that is waiting

## Twitter/X livestreams

- How it works - A site whose **Stream checker** is **gallery-dl** checks each streamer in two steps
    - gallery-dl lists the newest posts of the streamer's X profile, and jj-dlp looks in the posts' text for livestream links (`x.com/i/broadcasts/...`)
    - yt-dlp checks each link found, using the site's **yt-dlp checker arguments**. A link that is live makes the streamer live, and the recording is made from that link
- The streamer must post - A livestream is only found when the streamer's post for it contains the livestream link. X has no other way to list a profile's livestreams, so a livestream started without a post is not found
- Twitter/X template - Uses the URL template `https://x.com/{username}`, and the gallery-dl arguments `--verbose --cookies-from-browser firefox -o cards=ytdl --dump-json --post-range 1-3 {url}/tweets`. Firefox must be logged in to X
    - The newest 3 posts are listed, so a livestream post is still found when the streamer posts something else after it
- While a streamer is live, only yt-dlp is run for it, which keeps the number of requests to X low. When that check finds the livestream has ended, the profile is listed again in the same check, so a new livestream the streamer started is found at once
- The **Twitter/X** template checks a streamer who is live every 900 seconds, set with **Check every, while live (seconds)**, instead of at the interval of its frequency. The end of a livestream is noticed when its recording ends, and **Quick check** looks again 45 seconds later
- X can keep reporting a livestream as live for a few minutes after its video has stopped. A recording that stalls in that time is restarted as usual, and ends on its own once X removes the livestream (see [Restart stalled recordings](#restart-stalled-recordings))
- Turning on **Quick check** for the site makes jj-dlp look again shortly after a recording ends, instead of waiting for the next **Check every** (see [Quick check](#quick-check))
- A livestream that has ended, whether X still offers its replay or reports it as no longer available, is not checked again while it is in the newest posts. This is kept in memory only, so after jj-dlp starts, each link in the newest posts is checked once more
- A live link that belongs to another account, such as a livestream the streamer shared, is ignored
- X may limit how often a profile can be listed. With many streamers on one site, use a lower check frequency or a longer **Check every**

## Intro delay

- Intro delay - Holds back recording for a set number of minutes after a streamer goes live, so the start of a stream is not recorded
    - Set per streamer in the streamer's settings (see [Streamer settings](#streamer-settings))
    - A delay of 0 minutes, or a blank minutes box, means no delay
    - Split the intro - Instead of waiting, a streamer can be recorded right away and have the intro split into its own file (see below)
    - Used by the GUI and `--no-gui`. `--engine-only` has no settings layer, so it ignores the delay and records every enabled streamer as soon as they are seen live (see [Command-line modes](#command-line-modes))
- When the delay ends - The delay is counted from the start of the streamer's live time (see [Live time](#live-time))
    - Recording starts as soon as the delay ends, without waiting for the next check
    - A streamer who goes offline and comes back sooner than **Consider a stream ended after (minutes)** keeps the same live time, so the delay is not counted again
    - A recorder that exits unexpectedly after the delay and starts again does not wait again
    - When jj-dlp starts, the delay is counted from the live time that was saved. If none was saved, it is counted from the first check that sees the streamer live
    - A stream that has already been live for longer than the delay when it is first seen starts recording right away
- While waiting
    - Livestreams tab - `LIVE` and the live time are shown, but not `RECORDING`, and no card is shown on the Processes tab. The status dot glows green while **Record** is on (see [Livestreams tab](#livestreams-tab))
    - Compact view - `LIVE` is shown without `REC` (see [Compact view](#compact-view))
    - Pausing a streamer during the delay means nothing is recorded. Turning **Record** back on while the delay is still running keeps waiting, and turning it on after the delay has ended starts recording right away
    - The stream ending before the delay is over means nothing is recorded
- Changing the delay
    - Applies as soon as the streamer's settings are saved, to a streamer that is waiting. Shortening the delay or turning it off starts recording right away if the new end has already passed
    - Never stops a recording that is already running, so turning the delay on or making it longer only affects the next time recording would start
- Split the intro - **Split the intro into its own file instead of waiting** records from the moment the streamer goes live, and splits after the delay's minutes (see [Split recordings](#split-recordings))
    - Needs **Intro Delay** on and minutes above 0. Otherwise it does nothing
    - The intro is saved as the first part and the rest of the stream as the second part. The first file is renamed to `_part1`
    - There is no waiting, so `Intro Delay` and the second went live notification are not used
    - It splits only once. After that there are no more timed splits for that live time, even when splitting is on for the streamer or the site
    - It works without splitting being turned on for the site or the streamer
    - If the recording restarts before the intro has been split, the intro is not split (see [Auto-suffix](#auto-suffix))
    - Turning it on for a streamer that is waiting starts recording right away
- Notifications - Two went live notifications can be sent for one stream (see [Notifications](#notifications))
    - Waiting - Sent when the streamer is first seen live, right away, with `Not recording` and `Reason: Intro Delay`. It is sent even when **Wait for confirmed growth** is on, because there is nothing to confirm yet
    - Recording - Sent when the delay ends and recording starts, with the status described in [Notifications](#notifications). It ignores the cooldown, and follows **Wait for confirmed growth** like any other went live notification
    - The second notification is only sent when the first one was sent, so a streamer who was already live at launch gets neither unless **Notify when already live at launch** is on, and a site or streamer with notifications turned off gets neither
    - The second notification is not sent when the stream ends, or **Record** is turned off, before the delay ends

## Schedule

- Schedule - Switches a streamer on and off at set times, so a streamer is only recorded during the times you choose
    - Set per streamer in the streamer's settings (see [Streamer settings](#streamer-settings))
    - Switching a streamer on or off is the same as turning **Record** on or off, so a streamer that is switched off is paused (see [Livestreams tab](#livestreams-tab))
    - The times are your local time
    - Used by the GUI and `--no-gui`. `--engine-only` has no settings layer, so it ignores schedules (see [Command-line modes](#command-line-modes))
- Modes
    - **One-off** - Runs once, from a **Start** date and time to an **End** date and time
    - **Recurring** - Repeats every week on the days you select, from a **From** time to a **To** time
        - A **To** time that is earlier than the **From** time makes the window run past midnight, and it ends on the day after the selected day
        - The days are shown as `Mon` to `Sun` buttons, and a selected day is highlighted. Click a day to select or clear it
- Pickers - Dates and times are chosen with pickers, so nothing is typed
    - Each date and time is a button. Click it to open the picker, then choose a value and confirm it, or cancel to close the picker without changing anything
    - Dates are chosen from a calendar, and times are chosen in 24-hour format
- When it switches - A schedule switches the streamer on once its start has passed, and off once its end has passed
    - The schedule is checked about every 10 seconds, when jj-dlp starts, and right after the streamer's settings are saved
    - Each start and each end is applied once. After that the schedule does nothing until the next start or end, so turning **Record** on or off by hand is not undone, and holds until the next start or end
    - When a start and an end have both passed without being applied, such as when the schedule is first turned on, or when jj-dlp was closed while one passed, only the latest one is applied. A schedule that is turned on while its window is open switches the streamer on, and one turned on after its window has ended switches the streamer off
    - Switching a streamer off stops its running recorder, in the same way as pausing it (see [Stopping behaviour](#stopping-behaviour))
    - Switching a streamer on starts recording right away if the stream is still live, unless the streamer's intro delay has not ended yet (see [Intro delay](#intro-delay))
    - Turning the schedule off, or changing it, never switches the streamer on or off by itself, apart from what a start or an end that has newly passed calls for
- Chip - `SCHEDULED` is shown on the streamer row, and `SCH` in Compact view, while the schedule is turned on (see [Livestreams tab](#livestreams-tab) and [Compact view](#compact-view))
    - A streamer that the schedule has switched off also shows `PAUSED`
- Saving - **Save changes** is unavailable while the schedule is turned on and it is not complete
    - One-off - A start or an end has not been chosen, or the end is not after the start
    - Recurring - No day is selected, a time has not been chosen, or the **From** and **To** times are the same
    - The buttons that need a value are shown with a red border, and a short message is shown under the schedule
    - A schedule that is turned off can be left incomplete
- Log tab - One message, `Schedule: enabled <streamer>` or `Schedule: disabled <streamer>`, is written when a schedule changes whether the streamer is switched on (see [Log tab](#log-tab))
    - Nothing is written when the streamer was already in the state the schedule calls for
- The schedule and the time it last switched the streamer on and off are saved, so they carry on after jj-dlp restarts (see [Settings](#settings))

## Recording Priority

- Priority - Decides which streamers are recorded first when a limit on how many are recorded at once is set, so the streamers you care most about are recorded
    - Set on the **Recording Priority** page of the Settings tab (see [Settings tab](#settings-tab))
    - One list for every streamer of every site
    - Used by the GUI and `--no-gui`. `--engine-only` has no settings layer, so it ignores the limit and the priority (see [Command-line modes](#command-line-modes))
- Recording limit - The most streamers that are recorded at once
    - A blank box, or 0, means no limit
    - A streamer counts while it is recording. A streamer that is waiting out an intro delay does not count until its recording starts (see [Intro delay](#intro-delay))
    - A streamer counts once, even while two of its recorders run at the same time during a split (see [Split recordings](#split-recordings))
    - A streamer that is paused, or is not live, never uses a slot
- Priority list - Every streamer of every site, one row each, with its place number, its site as a tag in its site color and its name (see [Site color](#site-color))
    - The top of the list has the highest priority, and the bottom has the lowest
    - A streamer that is added is put at the bottom. A streamer that is removed and added again is also put at the bottom
    - Click a row to select it. **Move up** and **Move down**, shown beside the **PRIORITY** title, move the selected streamer one place. They are unavailable while no row is selected, and at the top or bottom of the list
    - The selection stays on the streamer after it is moved
    - The **PRIORITY** title with **Move up** and **Move down** stays in place while the list scrolls, so only the rows move
    - The list scrolls by itself when a moved streamer would leave the visible part of the list, so the selected row stays in view
- Always record - A switch on each row of the list
    - A streamer with it on is recorded even when the limit is reached, and is never stopped to make room for another streamer
    - It still counts toward the limit, so recording it can take the number above the limit, and no other streamer starts until the number is back under it
    - It can still stop lower priority streamers to make room, when the limit is reached
    - Turning it on moves the streamer to the top of the list
- Saving - Edits are held as a draft until you click **Save changes**. Nothing is applied while you edit
    - An `⚠ Unsaved changes. Press Save changes to apply them.` message is shown in the warning color in the Recording limit card, beside the **Revert** and **Save changes** buttons, while there are edits. It goes away once they are saved or reverted
    - **Save changes** - Saves the order, the **Always record** switches and the limit. Unavailable while there are no edits. Pressing Enter in the limit box does the same
    - **Revert** - Discards your edits. Unavailable while there are no edits
    - A streamer that is added while you have unsaved edits is shown at the bottom, and a streamer that is removed disappears from the list. The rest of your edits are kept
    - Saving applies to recordings that are already running. A recording that no longer fits the order and the limit is stopped (see below)
- When a streamer goes live at the limit
    - When a streamer with a lower priority is recording, the lowest priority one is stopped and the new streamer starts recording. The went live notification of the new streamer has a `Warning` line for each streamer that was stopped (see [Notifications](#notifications))
    - When no streamer with a lower priority is recording, the new streamer is not recorded. The went live notification has `Not recording` and `Reason: Lower priority`
    - A streamer that is not recorded for its priority shows `LIVE` and the live time, but not `RECORDING`, and has no card on the Processes tab (see [Livestreams tab](#livestreams-tab))
    - It starts recording as soon as a slot is free, without waiting for the next check. When several streamers are waiting, the highest priority one starts first
    - A second went live notification is sent when it starts recording. It ignores the cooldown and follows **Wait for confirmed growth**, like the one after an intro delay (see [Intro delay](#intro-delay))
    - A streamer that was stopped to make room waits in the same way, and sends no notification of its own
    - A streamer that is stopped for its priority is stopped like a paused streamer (see [Stopping behaviour](#stopping-behaviour)). It does not count as a restart, and does not show `STALLED` (see [Restart warnings](#restart-warnings))
    - The new recording starts without waiting for the stopped one to exit, so one more than the limit can run for a short time
    - When a streamer records again during the same live time, the new file gets the next `_partN` while auto-suffix is on (see [Auto-suffix](#auto-suffix))
- When settings change - Saving a lower limit, or a new order, stops the recordings that no longer fit, and the streamers stopped wait as described above
    - Adding or removing a streamer, or turning a streamer on or off, is checked in the same way
- Log tab - One message, `Priority: stopped <streamer> (lower priority)`, is written when a recording is stopped for its priority (see [Log tab](#log-tab))
- The order, the **Always record** switches and the limit are saved, so they carry on after jj-dlp restarts (see [Settings](#settings))

## Streamer settings

- Settings popup - Opened over a dimmed page when you click **Settings** in the streamer's row, or the streamer's name in Compact view, titled `<name> Settings`. The **X** button in the top right corner of the popup, or a click outside the popup, closes it, and it is also closed when you switch tabs or the streamer is removed. An unsaved draft is kept while it is closed. The fields are arranged in compact rows, the same size as the fields in the Site card (see [Settings tab](#settings-tab))
    - Edits are held as a draft until you click **Save changes**. Nothing is applied while you edit
																												 
																				   
																																													   
    - Display Name - The name shown for the streamer, in the first row of the popup
        - Leave blank to use the username
        - A change is saved with **Save changes**, and the new name is shown everywhere the streamer's name is shown
    - Subfolders - The subfolders this streamer's recordings are saved in (see [Recording subfolders](#recording-subfolders))
        - **Inherit** - Uses the layout of the site. The entry shows the site's current layout (example: `Inherit (site\streamer\)`)
        - The other entries are the same layouts as in the Site card, and apply to this streamer only
        - Effective path - Shown under the first row, with where this streamer's recordings will be saved, with the streamer's name (example: `Effective path: C:\Users\owner\Videos\jj-dlp\Twitch\Emiru\<filename>.mp4`). It follows the draft
        - A warning is shown under the path when the site's recorder command has an absolute `--output` path, which stops subfolders from applying
    - Notifications - Whether notifications are sent for this streamer (see [Notifications](#notifications))
        - **Inherit** - Uses the site's **Enable Notifications** switch. The entry shows the site's current setting (example: `Inherit (On)`)
        - **On** and **Off** - Apply to this streamer only. **On** sends notifications even when the site's switch is off
																																						 
        - The setting applies to went live, stalled, restarted, interrupt and error notifications. The channels, the cooldown and the **Notify** switches still come from the site
        - No notification is sent while all notifications are disabled globally, whatever this setting is (see [Notifications](#notifications))
    - Split recordings - Whether this streamer's recordings are split into parts (see [Split recordings](#split-recordings))
        - **Inherit**, **On** and **Off** - **Inherit** uses the site's settings, and the entry shows the site's current setting (example: `Inherit (On)`). **On** and **Off** apply to this streamer only
        - **Split the recording after (minutes)** box - How many minutes each part runs, shown beside the **Split recordings** list. Only digits can be typed, up to 6. With **Inherit** chosen, a blank box uses the site's length
        - Typing a length chooses **On**, and clearing the box chooses **Inherit**. Choosing **Inherit** or **Off** clears the box
        - The hint in the box shows the length of the site while **Inherit** is chosen, or nothing when splitting is off for the site. There is no hint while **On** or **Off** is chosen
        - The box has a red border while **On** is chosen and the box is blank, and while it holds a value below 1. **Save changes** is unavailable until a length is entered
																										 
																																							  
																													
														  
    - Intro delay - Holds back this streamer's recording after they go live (see [Intro delay](#intro-delay))
        - **Intro Delay** - Turns the delay on or off for this streamer
																																															
        - **Split the intro into its own file instead of waiting** - Records right away and splits the intro off after the minutes (see [Intro delay](#intro-delay)). It is greyed out, shown off and cannot be changed while **Intro Delay** is off. The choice is kept, and shown again when **Intro Delay** is turned on
        - **Delay starting the recording by (minutes)** box - How many minutes to wait after the streamer goes live. Only digits can be typed, up to 6. Typing a number turns **Intro Delay** on. The box has no hint text
        - The box has a red border while **Intro Delay** is on and the box is blank or 0. **Save changes** is unavailable until a number of at least 1 is entered. With **Intro Delay** off, the box can be left blank, and a blank box is saved as 0, which means no delay
    - Schedule - Switches this streamer on and off automatically (see [Schedule](#schedule))
        - **Schedule** - Turns the schedule on or off for this streamer
        - Mode list - **One-off** or **Recurring**, shown beside the **Schedule** switch
        - One-off - **Start** and **End** rows, each with a date button and a time spin box
        - Recurring - A row of day buttons, and a row with **From** and **To** time spin boxes
        - Time spin box - Three parts: hour (1-12), minute (00-59) and AM/PM. Each part has a **-** and a **+** button. The hour and minute wrap around without changing AM/PM, and either AM/PM button switches between AM and PM. A time that is not set yet shows `--`, and the first press starts from 12:00 AM
        - A date button is shown with a red border, and a time spin box with red text, while the schedule is turned on and its value is missing or not valid, and a message under the schedule says what is wrong. **Save changes** is unavailable until it is fixed
    - Name restarted recordings _partN, Upgrade quality when available and Quick check ended streams - Three dropdowns shown on one row, below the schedule
    - Name restarted recordings _partN - Whether a recording that starts again during the same stream gets a `_partN` suffix (see [Auto-suffix](#auto-suffix))
        - **Inherit** - Uses the site's switch. The entry shows the site's current setting (example: `Inherit (On)`)
        - **On** and **Off** - Apply to this streamer only
    - Upgrade quality when available - Whether this streamer's recording is restarted when the stream offers a higher quality (see [Upgrade quality](#upgrade-quality))
        - **Inherit** - Uses the site's switch. The entry shows the site's current setting (example: `Inherit (On)`)
        - **On** and **Off** - Apply to this streamer only
    - Quick check ended streams - Whether this streamer is checked again on its own shortly after its recording ends (see [Quick check](#quick-check))
        - **Inherit** - Uses the site's switch. The entry shows the site's current setting (example: `Inherit (On)`)
        - **On** and **Off** - Apply to this streamer only. The delay always comes from the site
    - Check frequency - How often this streamer is checked, chosen from a dropdown shown to the right of **Display Name**, or with the **Check frequency** button on the streamer's row. A new streamer starts at its site's **Default Check Frequency**
        - Each entry shows the site's interval for that frequency, in minutes, or in hours from 60 minutes up, for example `Normal (every 3 minutes)` and `Lowest (every 6 hours)`. The seconds are set per frequency in the site's settings
        - Streamers of the same site with the same frequency are checked together in one yt-dlp call, and a streamer keeps being checked while it is recording
        - Changing the frequency does not check the streamer at once. It is checked with the next run of its new frequency
    - yt-dlp recorder arguments - The yt-dlp arguments or options used to record this streamer, shown above the **Pause checking** row
        - Blank by default, which uses the site's **yt-dlp recorder arguments**. The hint in the box shows the site's current value, which is the default arguments while the site's field is blank
        - **Copy** button - Shown to the right of the box. Copies the hint while the hint is shown, and otherwise the text that is in the box
        - `{url}` is the streamer's URL. The box is saved with **Save changes**, and **Defaults** clears it
        - The subfolder, part and sidecar options are added to the arguments in the same way as for the site's arguments (see [Recording subfolders](#recording-subfolders))
    - Pause checking - Stops this streamer from being checked. Off by default, and shown at the bottom left of the popup, on the same row as the **Save changes** button
        - A paused streamer is left out of its frequency's yt-dlp call. No quick check is made for it either
        - A recording that is already running carries on. A streamer that is not recording and was shown live is shown offline
        - It is separate from **Record**, which stops recording but keeps checking, and from the site's **Pause checking**, which stops the checks of every streamer on the site (see [Settings tab](#settings-tab))
    - Skip this stream button - Shown right of **Pause checking**. Pauses the streamer for the rest of the current stream and enables them again when it is over
        - Only available while the streamer is live, and not while a skip is already active. It takes effect at once and does not need **Save changes**
        - The streamer is paused in the same way as turning **Record** off, so a recording that is running stops, and the checks carry on
        - While it is active, the streamer row shows a notice right after the live time (see [Livestreams tab](#livestreams-tab))
        - The streamer is enabled again once the checker has not seen them live for the number of minutes set in **Consider a stream ended after (minutes)** on the site (see [Live time](#live-time)). This happens at the moment the `Enabling in MM:SS` countdown reaches zero.
        - Turning **Record** on yourself, or a schedule enabling the streamer, ends the skip at once
        - The skip is remembered when the app is closed. A streamer whose stream ended while the app was closed is enabled at the next launch
    - Save changes button - Saves your edits. Unavailable while there are no edits, or while the intro delay, split length or schedule is invalid
    - Revert button - Discards your edits. Unavailable while there are no edits
    - Defaults button - Fills the popup with the settings a streamer starts with, and does not change the display name. Nothing is saved until you press **Save changes**, and **Revert** brings back the saved values
    - unsaved changes - A chip shown beside the buttons while the draft is different from what is saved. **Always record** is set on the Recording Priority page and is not part of the draft, so turning it on or off does not show the chip (see [Recording Priority](#recording-priority))
																																								  
- A subfolder change applies to the next recording. A recording that is already running keeps its folder
- An intro delay change never stops a recording that is already running (see [Intro delay](#intro-delay))
- A schedule change applies as soon as the streamer's settings are saved (see [Schedule](#schedule))
- A split change applies to a recording that is already running (see [Split recordings](#split-recordings)). An auto-suffix change applies the next time a recorder starts. A **yt-dlp recorder arguments** change applies to the next recorder that starts, and a recorder that is already running is not restarted. An upgrade quality change applies from the next check (see [Upgrade quality](#upgrade-quality)). A quick check change applies from the next recording that ends, and turning it off cancels a quick check that is waiting (see [Quick check](#quick-check)). A **Check frequency** change applies as soon as it is saved. The streamer is checked at the next check of its new frequency, or at once when no check of that frequency was running for the site yet. A **Pause checking** change applies as soon as it is saved, and turning it off checks the streamer once on its own right away, without checking the site's other streamers (see [Quick check](#quick-check))
																																										   

## Posts

- Posts tab - The **Posts** tab, to the right of the **Livestreams** tab. It shows the posts of the accounts you have added, with a thumbnail for each downloaded post (see [Livestreams tab](#livestreams-tab))
    - Sidebar - Lists the library and the accounts. Click an entry to choose which posts are shown. The list scrolls when it is longer than the sidebar.
        - Library - **Unviewed**, **Viewed** and **Starred**, each with the number of posts in it, and **Failed** while at least one download has failed. The numbers follow the selected account
        - Accounts - **All accounts** and each account, with the number of unviewed posts, or the number of viewed or starred posts while **Viewed** or **Starred** is selected. The accounts are grouped under the name of their site, with the time to that site's next check beside the name (example: `<site> • 59s`). The time is replaced by `checking…` while that site's check is running, and by `paused` while checking is paused for the site. A site with no accounts is not shown, and a site whose accounts are all turned off shows only its name. An account whose last check failed is marked with `⚠`, an account on a site whose checking is paused is marked with `‖` (before its name, after the `⚠` if both apply), and an account that is turned off is marked `(off)`
        - Refresh button - The `⟳` button to the left of each account's name. It checks only that account right away, without checking the site's other accounts, and it works while the site's checking is paused. It is unavailable for an account that is turned off. Nothing happens when the account's site is already being checked or the account is already being checked, and no message is shown when the check finishes
        - Waiting outline - The border of an account's entry has a pulsing dark red outline while that account's scheduled check is waiting for another check on the same website (see [Monitoring](#monitoring))
        - Checking pulse - The border of an account's entry pulses, unless **Outline the account being checked on Posts** is off (see [Settings tab](#settings-tab)), while that account's checker or lister is running, whether it was started by the refresh button, by adding the account or by the site's regular check. During a site's regular check only the account being checked pulses, and the pulse stops when its check ends. The pulse is paused while another tab is showing
        - Settings button - Shown above the **Remove** button while an account is selected, as `<username> Settings`. Opens a popup with the account's settings, and the **X** button in the top right corner of the popup, or a click outside the popup, closes it
            - Check frequency - A dropdown with **Highest**, **High**, **Normal**, **Low** and **Lowest**, each with the site's interval for it, for example `Normal (every 15 minutes)`. A new account starts at its site's **Default Check Frequency**. It is saved with **Save changes**, and when the new interval is shorter the account's next check is brought forward to fit it. While the account's check is waiting for another check on the same website, `warning: waiting on <group name>` is shown under the dropdown
            - Resolve TikTok videos with tikwm (HQ) - A dropdown with `Inherit (On)` or `Inherit (Off)`, which follows the site's switch, **On** and **Off**. **Inherit** is the default (see [tikwm HQ downloads](#tikwm-hq-downloads))
            - Save changes, Revert and Defaults - **Save changes** saves the popup's settings and is unavailable while nothing was changed. **Revert** brings back the saved settings. **Defaults** fills the popup with **Normal** and **Inherit**. Nothing is saved until you press **Save changes**. The unsaved changes stay when the popup is closed, and the chip `unsaved changes` is shown beside the buttons while they differ from what is saved
        - Remove button - Shown at the bottom of the sidebar while an account is selected, as `Remove <username>`. Pressing it stops watching that account right away, without asking, writes one message `Removed account @<username>` to the Log tab, and the sidebar goes back to **All accounts**. The posts that were already found are removed from the list too, along with their thumbnails. Downloaded files stay where they were saved
        - Expanding and collapsing - Click anywhere on a site's name row to hide or show that site's accounts. A `−` before the name marks an expanded site and a `+` a collapsed one. Every site is expanded when jj-dlp starts, and the choice is kept until it is closed. A collapsed site shows `⚠` before its name while the last check of one of its accounts has failed
        - **Expand all** and **Collapse all** - Show or hide the accounts of every site at once. Each button is unavailable when there is nothing for it to do
        - **Pause all** and **Resume all** - Pause or resume checking on every site at once. The button shows **Resume all** while every site is paused. The setting is saved per site, so it matches the **Pause checking** switch of each site (see [Posts site settings](#posts-site-settings))
																																																		 
    - Toolbar - Shown above the posts
        - Title - The name of the selected list and the number of posts in it
        - Search - Shows only the posts whose caption or account contains the text. The sidebar is narrowed too: it lists the accounts whose name contains the text, the accounts with a matching post in the chosen list, and the selected account. Sites with none of these are hidden, collapsed sites are shown open, and **Expand all** and **Collapse all** are greyed out until the box is emptied. The counts are not affected
        - **Newest first** - Switches between the newest and the oldest posts first. It is saved
        - Size slider - Sets how wide the post cards are. It is saved when you release the slider
        - **Mark all viewed** - Shown on the **Unviewed** list while it has posts. Marks every post that is shown as viewed, after the account and the search have been applied
        - Status message - A short message is shown beside the title after an action, and goes away after a few seconds
    - Posts list - Post cards in rows that fill the width of the window, a page at a time
        - **Show more** - Shown at the end of the list, with how many posts remain. Changing the list, the account or the search starts again from the first page
        - Account errors - A warning line is shown above the posts for each account whose last check failed. It clears on the next check that succeeds. The Log tab gets one message when a problem appears or changes (see [Log tab](#log-tab))
    - Add bar - Shown at the bottom of the page
        - Site list - Chooses the site the account is added to. It lists every site template and every site you have set up on the Settings tab. A template that has no site yet gets its site, with the template's settings, when the first account is added to it
        - Username - The account's username, or its profile URL. The hint text is `Username`. A typed username is added in lowercase letters. The profile URL is built from the site's **Profile URL template** (see [Posts site settings](#posts-site-settings))
            - A profile URL that ends in `/videos` is named after the part before it
            - Video URL - For a site that supports it, the URL of any video the account posted can be entered instead. The account is named after the user in the URL, not after the video (see [Account ID lookup](#account-id-lookup))
        - **Add** button - Adds the account and checks only that account right away, and one message `Added account @<username>` is written to the Log tab (see [Log tab](#log-tab)). Unavailable while the box is blank. Pressing Enter in the box does the same
            - The site's other accounts are not checked, and the time to the site's next check does not change
            - Accounts added one after another are checked one at a time
            - Not made while the site's checking is paused. The account is then checked with the site's next check
            - A site that had no accounts to check has its next regular check a full interval of its frequency later
        - Accounts can no longer be added on the Settings tab
        - Pulse - While no account has been added yet, the **Username** box pulses so it is easier to find. It stops pulsing once the box is clicked or an account has been added
    - Empty page
																																					
        - `No accounts yet. Pick a site and add a username below.` is shown when there is no account
    - Post card - The thumbnail, the state of the post, and buttons
        - Thumbnail - A preview of the post. Clicking it does the same as **Open**, except while the post is `Downloading…`, when clicking it does nothing. `No preview` is shown until the post's file has been downloaded, and when no preview could be made. The state of the post is shown in the top left corner, and the length of the video in the bottom right corner
            - A picture icon is shown in the bottom left corner of the card of a photo, and no length is shown. A video file from a post that has several files gets no icon (see [TikTok photos scraper](#tiktok-photos-scraper))
        - Under the thumbnail - The account and how long ago the post was made, then the caption. A small icon of the site (TikTok, YouTube, Twitch, X, Instagram or Snapchat) is shown to the left of the account name; a site you added yourself has a small `↗` there instead. Clicking the icon or the `↗` opens the account's profile page in the browser. Clicking the account name adds that account to the current filter: the list shows only that account's posts, and the chosen section and the search stay as they are, as when the account is chosen under **ACCOUNTS**. The list also scrolls to the top. A name too long for the card is cut with `…`, and the full name shows while the mouse is over it. `(no caption)` is shown when the post has none
            - When a site's list of posts does not include the time a post was made or the length of its video, the time the post was found is used and no length is shown, until the post has been downloaded. Then the real time and length are shown
        - Viewed posts, and posts that were opened and are waiting to be marked viewed, are shown dimmed
        - `Queued`, `Downloading…`, `Failed` and `Not saved` - The state of a post that has not been downloaded. The reason is shown under a `Failed` post, cut with `…` to one line when it is long, and in full while the mouse is over it
        - The next `Queued` post of a site shows `Waiting mm:ss before downloading` over its thumbnail (see [Paced downloads](#paced-downloads))
        - X button - Shown in the top right corner of the thumbnail of a post that is `Not saved` or `Failed`. Turns red when the mouse is over it. Removes the post from the library, and it is not found again by later checks. Downloaded posts do not have it
        - **Save** - Downloads a post that is `Not saved`. The limits for auto-downloads do not apply to it (see [Auto-download limits](#auto-download-limits))
        - **Retry** - Downloads a `Failed` post again, also without the limits for auto-downloads
        - **HQ** - Shown at the right end of the line with the account and the time, on the card of a TikTok video. Downloads the video in high quality from tikwm, without the limits for auto-downloads, whatever the site and account settings are. On a post that is already downloaded, the file is replaced once the new one is saved. It is grey, and white while the mouse is over it. While a high-quality download is waiting and when the saved file is high quality, it is shown in the theme's live color (green in most themes), as on the web page, and is not clickable. It is not shown on photo posts or posts of other sites. When the download fails, it goes back to grey, a downloaded post keeps its file and a post that was not saved is `Failed` (see [tikwm HQ downloads](#tikwm-hq-downloads))
        - **Cancel** - Shown in place of **Save** and **Retry** while a post is `Queued` or `Downloading…`. Stops the download, deletes the unfinished files of the post and puts the post back to `Not saved`, without an error
        - Error - Any error text shown on a post goes away 10 seconds after it appears, whatever caused it. A post that failed stays `Failed`, and **Retry** is still available
        - **Open** - Opens the downloaded post in the site's video player, else the global one, else your default app. A photo is opened in the site's image player, else the global one, else your default image viewer (see [Player commands](#player-commands)). When the post has not been downloaded, it plays the post's stream link while **Open m3u8 instead of site** is on for the site, and otherwise opens the post's page (see [Open m3u8 instead of site](#open-m3u8-instead-of-site))
        - **Viewed** and **Unview**, the star, **Page**, **Folder** and **Delete** - Mark the post, keep it, open its page, show it in your file manager, or send its file to the recycle bin. The button reads **Unview** while the post is viewed or dimmed after being opened
            - Starring a post adds it to the **Starred** list and keeps it from [Auto-delete](#auto-delete)
            - **Delete** also dismisses the post, so its card leaves the list, and a video is marked as viewed. **Restore and star** brings it back (see [Dismissed posts](#dismissed-posts))
            - **Delete** also removes the folder the file was in when it is left empty. The download folder itself is never removed
            - **Delete** on one photo of a post does not affect the other photos of the post
            - The status message names the file that was sent to the recycle bin. When the saved file cannot be found, the post's id is looked for in the download folder. When there is no file, the message says so, and the post is still put back to `Not saved`
    - Leaving the tab - Switching to another tab sets the list back to **Unviewed** and the account back to **All accounts**, so the tab is in that state the next time it is opened. The search box is emptied, and the sort is not changed. Posts that were opened are moved to the viewed posts at that moment
- Opening a post - A post that is opened is dimmed at once and stays in the **Unviewed** list until the list is switched, either to **Viewed**, **Starred** or **Failed** in the sidebar or to another tab. Then every opened post is moved to the viewed posts
    - Only applies while **Mark a post viewed when it is opened** is on for the site
    - A post that is played from its stream link is dimmed once the player has started
    - A dimmed post is kept dimmed when jj-dlp is closed, and is moved the next time the list or the tab is switched. Clicking **Unview** on a dimmed post removes the dimming and changes the button back to **Viewed**
- First check of an account - The posts found on an account's first check are shown as unviewed, whether or not they are downloaded
    - While **Download existing posts when an account is first checked** is off, they are listed as `Not saved` and are not downloaded. They can be downloaded with **Save**
    - No notification is sent for the first check of an account
- Background checking - The Posts checks and downloads are run by jj-dlp itself, not by the window, so they carry on whichever tab or page is showing
    - With `--no-gui` they run too, and their messages are printed to the terminal (see [Command-line modes](#command-line-modes))
    - A window that is opened later shows everything that was found in the meantime
    - Each account is checked on the interval of its check frequency, and only one check runs at a time for each website, so a check that takes a long time on one site does not delay the others.
        - The interval is counted from when the account's check has finished
        - A site's accounts are checked one after another, with one yt-dlp command for each account, and the sidebar shows which account is being checked (see [Posts](#posts))
- Reading the listing - jj-dlp reads each JSON line that `--dump-json` prints. With `--print-traffic`, yt-dlp can print that line on the same line as a traffic line, and jj-dlp still finds it
- Post lister - For a site whose **Post lister** is not **yt-dlp**, an account's posts are found by the lister instead of by the checker command, and each file is downloaded by what the **Photo Downloader** and **Video Downloader** dropdowns choose, one at a time (see [Post lister](#post-lister))
- TikTok Photos scraper - For a site with the **Use TikTok Photos scraper** switch turned on, a TikTok post that is a photo post is downloaded from its page instead of by yt-dlp (see [TikTok photos scraper](#tiktok-photos-scraper))
- tikwm HQ downloads - TikTok videos can be downloaded in high quality from tikwm.com instead of by yt-dlp, per site, per account or with the **HQ** button of a card (see [tikwm HQ downloads](#tikwm-hq-downloads))
- Downloads - Posts are downloaded in the background, a couple at a time, while **Download new posts automatically** is on for the site
    - A download that fails is shown as `Failed`, and is tried again automatically after later checks, until it has failed a few times. **Retry** tries again at once and starts the count over
        - A download without a time limit (**Save**, **Retry**, and automatic downloads of a site whose time limit is blank) may run for any length of time. yt-dlp and gallery-dl are stopped only after 5 minutes with no output and no growth of the post's files
        - When such a yt-dlp download fails or stalls, its unfinished files are kept so that **Retry** can resume. jj-dlp adds `--part` to the command, so an unfinished file ends in `.part` and is not taken for a finished video. **Cancel** and **Dismiss** delete them
        - Otherwise the unfinished files of the post, including a partly written video, are deleted from the download folder
        - Stopping a download also stops the processes that yt-dlp or gallery-dl started
    - A download that was interrupted when jj-dlp closed is queued again at the next launch
    - A download that is over the site's size limit or time limit is stopped, and the post stays `Not saved` (see [Auto-download limits](#auto-download-limits))
    - Finding the file - yt-dlp writes the path of the finished file to a small file in the `post_sidecars` folder inside the settings folder, so a file name can hold any character, such as an emoji (see [Settings](#settings))
        - The same small file holds the time the post was made and the length of the video, which are used when the list of posts did not include them
        - The small file is deleted after each download. If it is not there and yt-dlp finished without an error, the file is found by the post's id in the download folder. A file left over from a failed merge of video and audio (such as `name.f137.mp4` or `name.f140.m4a`) is never taken as the finished file
        - When yt-dlp ends with an error and has not reported a finished file, no file is looked for, and the post is `Failed`
        - When no finished file is found, the post is `Failed` and its unfinished files, including leftovers of a failed merge, are deleted from the download folder, so **Save** starts clean
    - The Log tab gets one message for each download that fails (see [Log tab](#log-tab))
- Thumbnails - Made when a post's file has been downloaded, so jj-dlp makes no request for a preview image when a post is found. A post that is not downloaded shows `No preview`
    - The thumbnail of a video is a frame of the video, saved with ffmpeg once it has been downloaded (see [Requirements](#requirements))
    - The thumbnail of a photo is made from the photo itself once it has been downloaded
    - A thumbnail is removed when its account is removed. Deleting a post's file keeps it, except for a photo, whose card is removed
- Notifications - One notification is sent for each account that has new posts after a check, with the number of new posts, the first caption and the site (see [Settings tab](#settings-tab))
    - Needs the site's **Enable Notifications** switch, and at least one of **Desktop Notifications** and **Mobile Notifications (ntfy)**, set on the **Posts** sub-page of the Notifications page
    - None are sent while all notifications are disabled globally. A site with a blank ntfy topic uses the global topic (see [Notifications](#notifications))
    - Tapping an ntfy notification opens the first new post
    - Each notification ends with the free space left on the drive of the site's download folder (see [Disk space](#disk-space))
    - The first check of an account sends none
    - The Log tab gets one message when new posts are found on an account (see [Log tab](#log-tab))
												

### Posts site settings

- Posts site settings - Shown on the **Posts** page of the Settings tab, with the card of the site chosen in the site list (see [Settings tab](#settings-tab))
    - Site list - Shown at the top of the page, in the same way as on the **Livestreams** page. Chooses the site whose card is shown. It lists every site you have set up and every site template that has no site yet, followed by **New site** (see [Settings tab](#settings-tab))
        - Choosing a template that has no site yet adds the site and shows its card. Choosing a template for a site that already exists does not add a second site. The card of the existing site is shown instead
        - **New site** opens an empty card that is not saved until you press **Add site**. **Discard** closes it
																																												  
        - A template for a site's recorded streams (VODs) is offered with the others. It fills in a profile URL template that points to the account's recorded streams, and uses their stream link instead of the post's page (see [Open m3u8 instead of site](#open-m3u8-instead-of-site))
																																											  
        - A template for a site that needs your login adds `--cookies-from-browser firefox` to its **yt-dlp listing arguments** and **yt-dlp download arguments**, so Firefox must have a profile (see [Requirements](#requirements))
        - The **TikTok** template lists an account with the TikTok feed plugin (`--plugin-dirs "{yt_dlp_dir}/yt-dlp-custom"` and `jjtiktokfeed:{secUid}` in its **yt-dlp listing arguments**), has `--extractor-args "tiktok:device_id={deviceID}"` in its listing and download arguments (see [TikTok feed plugin](#tiktok-feed-plugin)), and starts with a size limit of 30 MB and a time limit of 120 seconds for auto-downloads
        - The **Twitter/X** template uses the **gallery-dl** post lister, checks every 900 seconds, and has `--cookies-from-browser firefox` in its checker and downloader arguments. **Photo Downloader** and **Video Downloader** are **Direct**, with a wait of 15 seconds plus up to 10 seconds between downloads (see [Post lister](#post-lister))
        - The **Instagram Posts** template, which is not offered while Instagram is disabled, uses the profile URL template `https://www.instagram.com/{username}/`, uses **Check every** values of 3600, 21600, 43200, 86400 and 172800 seconds (**Highest** to **Lowest**), and uses gallery-dl to list posts, with `--cookies-from-browser firefox` in its arguments. Its listing arguments list the newest 12 posts of the profile (`--post-range 1-12`, which is one feed page) and leave out pinned posts, and **Fast check latest post** is off. **Photo Downloader** and **Video Downloader** are both **Direct**, with a wait of 45 seconds plus up to 30 seconds between downloads (see [Post lister](#post-lister))
        - The **Snapchat** template, shown below **Twitter/X**, uses the profile URL template `https://www.snapchat.com/@{username}`, checks every 900 seconds, and uses gallery-dl to list the account's live story with `--verbose --cookies-from-browser firefox --dump-json --extractors "{gallery_dl_dir}/gallery-dl-custom" --filter "highlight is False" {url}`. **Photo Downloader** and **Video Downloader** are both **Direct**, so each snap is saved straight from its link, with a wait of 15 seconds plus up to 10 seconds between downloads (see [Post lister](#post-lister))
        - The **Youtube Shorts** template uses the profile URL template `https://www.youtube.com/@{username}` and lists the newest 5 posts of the channel's Shorts tab (`--playlist-end 5 {url}/shorts` in its **yt-dlp listing arguments**), and saves each video as an H.264/AAC MP4 when YouTube offers one (`-S "vcodec:h264,res,acodec:m4a" --merge-output-format mp4` in its **yt-dlp download arguments**), because iPhones cannot play YouTube's AV1 and VP9 WebM files. A new version of the app resets this site's download arguments to the template value once, which also replaces any change you made to them (see [Settings](#settings)). Files already saved as WebM are not converted
        - The **Youtube Videos** template, shown below **Youtube Shorts**, uses the profile URL template `https://www.youtube.com/@{username}`, lists only the newest post of the channel's Videos tab (`--playlist-end 1 {url}/videos` in its **yt-dlp listing arguments**), and starts with a size limit of 1000 MB and a time limit of 120 seconds for auto-downloads
        - A template does not need to be chosen before accounts can be added. Its site is created when the first account is added to it from the Posts tab, in the same way as on the **Livestreams** page (see [Posts](#posts))
        - Posts settings are no longer shown in a General section. Every one of them is set per site
    - Site card
        - Site name - The display name for the site. Required. The field has a red border while it is blank
        - Check every (seconds) - Five fields, one for each check frequency from **Highest** to **Lowest**: how often the accounts with that frequency are checked, from 15 up, counted from when the account's check has finished. A blank field uses the default shown as hint text: 60, 300, 900, 3600 and 21600. Save changes is unavailable until every field is blank or a valid number
        - Path to yt-dlp executable - The full path to yt-dlp. Shown to the right of **Post lister:** and to the left of **Path to gallery-dl executable**. Leave blank to use the fallback shown as hint text
        - Profile URL template - The profile address for the site, with `{username}` where the account's name goes. Required, and it has no hint text. Saving a changed template rewrites the saved URL of every account whose URL was built from the old template; an account added from a pasted URL that does not match the old template is left as it is. The field has a red border while it is blank, and Save changes and Add site are unavailable until it has a value
        - Download folder (blank = global/posts) - Where the site's posts are saved. **Browse** chooses a folder and **Open** opens it
        - Delete/dismiss files of unstarred posts after (days, blank = never) - Turns on [Auto-delete](#auto-delete). Shown to the right of **Site name**. Save changes is unavailable until it is blank or a whole number of at least 1
        - Default Check Frequency - A dropdown with **Highest**, **High**, **Normal**, **Low** and **Lowest**, shown at the right of the first row, each with the interval typed for it, for example `Normal (every 3 minutes)`. It is the check frequency an account added to the site starts with, and changing it does not change accounts that are already added. **Lowest** by default, in every template
        - Post lister: - A dropdown with **yt-dlp**, **Basic HTML scraper (X only)** and **gallery-dl**. It chooses what finds the posts of the site's accounts, and the default is **yt-dlp**, which uses the checker command (see [Post lister](#post-lister))
        - Path to gallery-dl executable - The full path to gallery-dl. Shown to the right of **Path to yt-dlp executable**, and greyed out, blank and without hint text unless **gallery-dl** is chosen. Leave blank to use the fallback shown as hint text (see [gallery-dl path](#gallery-dl-path))
        - gallery-dl listing arguments - The gallery-dl arguments or options to pass when listing an account. Greyed out, blank and without hint text unless **gallery-dl** is chosen. Leave blank to use the fallback shown as hint text. `{url}` is replaced by the account's profile URL, without a trailing `/` and, for Instagram, without `/posts`. `{gallery_dl_dir}` is replaced by the folder of the gallery-dl executable bundled with the app, even when **Path to gallery-dl executable** points elsewhere (`bin/gallery-dl/windows`, `bin/gallery-dl/linux` or `bin/gallery-dl/macos`, found beside the app). Nothing is added to it, so write the tab in the arguments when one is needed, such as `{url}/tweets` for X. The field has a red border, and Save changes is unavailable, while it has text without `{url}`
        - gallery-dl fast check arguments - The gallery-dl arguments or options of the fast check, which lists only the newest post. Greyed out, blank and without hint text unless **gallery-dl** is chosen and **Fast check latest post** is on. There is no fallback, so it must be filled in while the switch is on: the field has a red border, and Save changes is unavailable, while it is blank or has no `{url}`. `{url}` is replaced as in the listing arguments (see [Post lister](#post-lister))
        - gallery-dl download arguments - The gallery-dl arguments or options to pass when downloading a post. Greyed out, blank and without hint text unless **gallery-dl** is chosen and **Photo Downloader** or **Video Downloader** is **gallery-dl**. Leave blank to use the fallback shown as hint text. `{url}` is replaced by the post's URL. The field has a red border, and Save changes is unavailable, while it has text without `{url}` (see [Post lister](#post-lister))
        - Fast check latest post - Checks only the newest post of each account first, and runs the full listing only when it has changed. Greyed out unless **gallery-dl** is chosen, at the top of the switches. It is off by default, including in the Instagram template. Turning it off clears **gallery-dl fast check arguments** (see [Post lister](#post-lister))
        - Photo Downloader: - A dropdown with **Direct** and **gallery-dl**. It chooses what downloads the photos of the site. **Direct** saves each picture from the link in the listing, and **gallery-dl** runs gallery-dl for each picture. Shown below the gallery-dl arguments. It is **Direct** by default. With another post lister the dropdown is still shown, but blank and unavailable (see [Post lister](#post-lister))
        - Video Downloader: - A dropdown with **Direct**, **gallery-dl** and **yt-dlp**. It chooses what downloads the videos of the site. **Direct** saves the pre-merged video file from the link in the listing, which can be of lower quality than the separate video and audio that gallery-dl merges. **gallery-dl** runs gallery-dl for each video, with its own default format. **yt-dlp** runs yt-dlp on the post's page. Shown to the right of **Photo Downloader:**. It is **yt-dlp** by default (see [Post lister](#post-lister))
        - Seconds to wait between downloads - The seconds a site waits after a download ends before the next one starts. Shown to the right of **Video Downloader:**. It is 30 by default, and a number up to 86400. Available on every site. See [Paced downloads](#paced-downloads)
        - Up to this many random extra seconds - A random number of seconds from 0 up to this number is added to each wait. Shown to the right of the wait. It is 15 by default, and 0 adds nothing. Available on every site
        - While **gallery-dl** is the post lister and **Video Downloader** is not **yt-dlp**, **Path to yt-dlp executable**, **yt-dlp listing arguments** and **yt-dlp download arguments** are greyed out and shown blank, with no hint text, because yt-dlp is not used. **Path to yt-dlp executable** stays available while **Open m3u8 instead of site** is on
        - Notifications - The notification settings of the site are not on the card. They are set on the **Posts** sub-page of the Notifications page (see [Settings tab](#settings-tab))
																																												  
																																											
																																																																																			
        - Pause checking - Stops the site from being checked. Shown at the bottom left of the card, on the same row as the **Save changes** button
        - Download new posts automatically - Downloads new posts as soon as they are found
        - Download existing posts when an account is first checked - Also downloads the posts an account already has when it is first checked
        - Mark a post viewed when it is opened - Dims a post when it is opened and moves it to the viewed posts when the list or the tab is switched (see [Posts](#posts))
        - Open m3u8 instead of site - Plays a post that is not downloaded from its stream link, instead of opening its page (see [Open m3u8 instead of site](#open-m3u8-instead-of-site))
        - TikTok row - The row below the switches above, with the TikTok settings: **Use TikTok Photos scraper**, **TikTok device_id**, **Randomize**, **Resolve TikTok videos with tikwm (HQ)**, **Fall back to yt-dlp if tikwm fails**, and **tikwm check times (seconds)**
        - Use TikTok Photos scraper - Saves the pictures of TikTok photo posts from the post's page, with one card for each picture. The TikTok template has it on. First in the TikTok row (see [TikTok photos scraper](#tiktok-photos-scraper))
        - TikTok device_id - The device ID that `{deviceID}` stands for in the site's arguments. Shown right of **Use TikTok Photos scraper** in the TikTok row. Every TikTok check and download of the site presents this ID, so TikTok sees one device. It is editable on the TikTok site only, and is shown blank and greyed out on every other site. Save changes is unavailable while it is blank or has anything but digits (see [TikTok feed plugin](#tiktok-feed-plugin))
        - Randomize button - Shown right of **TikTok device_id**. Puts a new random ID in the box, which is used once the site is saved. It is greyed out on every other site. Use it when yt-dlp reports `Try again with a different device_id`. **Defaults** keeps the current ID
        - Resolve TikTok videos with tikwm (HQ) - Downloads the TikTok videos of the site in high quality from tikwm.com instead of by yt-dlp. Off by default. An account can follow it, or override it (see [tikwm HQ downloads](#tikwm-hq-downloads))
        - Fall back to yt-dlp if tikwm fails - Downloads a post with yt-dlp when tikwm cannot make its video, instead of failing the attempt. Off by default. It does not apply to the **HQ** button of a card
        - tikwm check times (seconds) - When tikwm is asked whether a video is ready, as seconds after the video was submitted, separated by commas. Blank uses the hint, `10, 60`: it is asked after 10 seconds and again after 60 seconds. The numbers must increase, be from 1 to 600, and there can be at most 10. The last one is how long jj-dlp waits. Save changes is unavailable until it is blank or valid
        - Size limit for auto-downloads (MB, blank = none) - Skips an automatic download that is larger than this many megabytes. Shown to the left of **Time limit for auto-downloads**. Save changes is unavailable until it is blank or a whole number of at least 1 (see [Auto-download limits](#auto-download-limits))
        - Time limit for auto-downloads (seconds, blank = none) - Cancels an automatic download that takes longer than this many seconds. Shown to the right of **Size limit for auto-downloads**. Save changes is unavailable until it is blank or a whole number of at least 1
        - The two limits are shown in one row with **m3u8 arguments**, and the three fields are the same width
        - m3u8 arguments - The yt-dlp arguments or options to pass when getting the stream link of a post. Leave blank to use the fallback shown as hint text. `{url}` is replaced by the post's URL, and the first line that is printed as a web address is used as the stream link
        - Video player - The command that opens this site's downloaded videos and plays its stream links, as a full path or a name on your `PATH`, followed by any arguments. Leave blank to use the global **Video player**, and the hint shows it (or `System Default Player` while that is blank). Shown in a row of its own, with **Image viewer** beside it. The label of the box is `Video player (example: C:\Program Files\mpv\mpv.exe --screen=1 {file})` (see [Player commands](#player-commands))
        - Image viewer - The command that opens this site's downloaded photos. Leave blank to use the global **Image viewer**, and the hint shows it (or `System Default Player` while that is blank). The label of the box is `Image viewer (example: C:\Program Files\IrfanView\i_view64.exe {file})`
        - yt-dlp listing arguments - The yt-dlp arguments or options to pass when checking an account for new posts. Leave blank to use the fallback shown as hint text. The box is 1 row tall
            - `{url}` is the account's profile URL, or a post's URL when a post is looked up. The URL is added at the end when the arguments have neither `{url}` nor `{secUid}`
            - `{secUid}` is the account's TikTok ID, or `@username` while the ID is not known yet. `{deviceID}` is the site's **TikTok device_id**. `{yt_dlp_dir}` is the folder of the yt-dlp executable bundled with the app, even when **Path to yt-dlp executable** points elsewhere (`bin/yt-dlp/windows`, `bin/yt-dlp/linux` or `bin/yt-dlp/macos`, found beside the app), which holds the `yt-dlp-custom` folder with the TikTok feed plugin (see [TikTok feed plugin](#tiktok-feed-plugin))
            - **Copy** button - Shown to the right of the box. Copies the hint while the box is blank, and otherwise the text that is in the box. It stays available while the box is greyed out
            - With the **gallery-dl** post lister on an X site, the arguments are used on the address of each X post with a video that gallery-dl finds (see [Post lister](#post-lister))
            - Greyed out while **gallery-dl** is the post lister and **Video Downloader** is not **yt-dlp**
        - yt-dlp download arguments - The yt-dlp arguments or options to pass when downloading a post. Leave blank to use the fallback shown as hint text. The box is 1 row tall
            - `{url}` is the post's URL, `{dir}` is the download folder, and `{deviceID}` is the site's **TikTok device_id**
            - **Copy** button - Shown to the right of the box. Copies the hint while the box is blank, and otherwise the text that is in the box. It stays available while the box is greyed out
            - jj-dlp adds its own `--print-to-file` options to the end of the command, so it can find the file that was saved and read the time and length of the post (see [Posts](#posts))
            - A TikTok photo post is not downloaded with these arguments while the **Use TikTok Photos scraper** switch is on (see [TikTok photos scraper](#tiktok-photos-scraper))
            - For an automatic download that has a size limit, jj-dlp also adds a `--max-filesize` option
            - Greyed out while **gallery-dl** is the post lister and **Video Downloader** is not **yt-dlp**
        - The **SITE** heading is no longer shown, and the explanation lines on the page are gone
    - Buttons - Shown at the bottom of each card, in the same way as on the **Livestreams** page
        - Save changes button - Saves your edits. Unavailable while there are no edits, or while the site name or profile URL template is blank or any field is invalid. The number of accounts of the site is shown to its left as `N account(s)`, in the same way as `N streamer(s)` on the **Livestreams** page
        - Revert button - Discards your edits. Unavailable while there are no edits
        - Defaults button - Fills the card with the settings of the site template with the same name as the site, or the **New Site** settings for any other name. The site name is kept. Nothing is saved until you press **Save changes**, and **Revert** brings back the saved values
																																										 
        - unsaved changes - A chip shown beside the buttons while the card is different from what is saved
        - Remove site button - Shown at the bottom right of the card of a custom site, below the other buttons. Built-in sites (the site templates) do not have it
            - Pressing it shows `Really delete this site and N accounts?` beside it, with **Yes, delete** and **Cancel** buttons. **Yes, delete** removes the site, all N of its accounts and their posts and thumbnails. Downloaded files stay where they were saved
            - Choosing another site in the site list cancels the question
        - Edits are held as a draft until you click **Save changes**. Nothing is applied while you edit

### Auto-delete

- Auto-delete - Dismisses unstarred posts a set number of days after they were found, and deletes the files of the ones that are saved, so old posts and their files do not pile up
    - Set per site with **Delete/dismiss files of unstarred posts after (days, blank = never)**. A blank field never deletes or dismisses anything. Every template except Twitch Vods starts at 30 days, including New Site
    - Starred posts are never deleted or dismissed. A post that is `Queued` or `Downloading…` is left until the download has finished
    - The age is counted from when the post was found, not from when it was posted, so older posts that are found on an account's first check are not dismissed at once
    - A saved post has its file sent to the recycle bin and is dismissed. The folder the file was in is removed when it is left empty
    - A post that is `Not saved` or `Failed` is dismissed
    - A dismissed post is removed from the list and is not downloaded again. See [Dismissed posts](#dismissed-posts)
    - Checked when jj-dlp starts, about once an hour after that, and right after the site's settings are saved
- Log tab - One message is written for each post, `auto-deleted` for a saved one and `auto-dismissed` for one without a saved file, with the file name (example: `Posts: auto-deleted clip.mp4 (unstarred post)`). A post with no recorded file is shown as `@<username> (<post id>)` instead of a file name (see [Log tab](#log-tab))

### Dismissed posts

- A post is dismissed by **Dismiss**, by auto-delete, or by **Delete**
- Viewing them - A **View dismissed posts** link below the post list on every filter except **Unviewed**, in the app (to the right of **Show more** when it is there) and the web page (below **Show more**). It adds a **Dismissed** filter after **Starred**, newest dismissal first, which goes away when another filter or page is chosen. The account and search filters apply
- **Restore and star** brings a post back as starred and `Not saved`. An extra photo of a photo post that has no saved link of its own cannot be restored
- Removal - A dismissed post and its thumbnail are removed for good (not to the recycle bin) once it was dismissed more than 30 days ago and a full listing of its account no longer holds it. This applies to every site, whatever its auto-delete setting. Disabled accounts, and fast checks that find nothing new, run no full listing, so their posts wait
- Posts dismissed by an earlier version count their 30 days from when they were found

### Auto-download limits

- Auto-download limits - Stop an automatic download that is too large or takes too long, so a big post does not fill the disk or keep a download running
    - Set per site with **Size limit for auto-downloads (MB, blank = none)** and **Time limit for auto-downloads (seconds, blank = none)** (see [Posts site settings](#posts-site-settings))
    - Every template, including New Site, starts with a size limit of 30 MB and a time limit of 120 seconds, except that the size limit of Youtube Videos is 1000 MB. (see [Settings](#settings))
    - A blank field turns that limit off, and the hint text shows `None`. The two limits work separately
    - Only apply to automatic downloads, which are the downloads made by **Download new posts automatically** and the automatic tries of a `Failed` post (see [Posts](#posts))
    - **Save** and **Retry** are never held back by the limits, so a post that was skipped can be downloaded by hand
- Size limit - jj-dlp gives yt-dlp a `--max-filesize` option, and yt-dlp stops the download when the file is larger than that many megabytes
    - It only works when yt-dlp knows the size before it downloads. A post whose size is not known is not stopped by it, and the time limit still applies
- Time limit - The download is cancelled when yt-dlp has run for longer than that many seconds
    - The time counts the whole of the yt-dlp run, which includes finding the video and joining its parts, not only the transfer
    - The unfinished files of the post, including a partly written video, are deleted from the download folder
																						
- A skipped post - Stays in the list as `Not saved`, is not shown as `Failed` and is not tried again by later checks
    - **Save** downloads it, without the limits
- Log tab - One message is written for each post that is skipped, with the reason (see [Log tab](#log-tab))

### Post lister

- Post lister - Chooses what finds the newest posts of an account, per site, with the **Post lister:** dropdown on the site's card (see [Posts site settings](#posts-site-settings))
    - **yt-dlp** - The site's **yt-dlp listing arguments** list the profile with yt-dlp, like any other site. This is the default
    - **Basic HTML scraper (X only)** - Reads an X profile page as a visitor who is not logged in sees it, using the user agent from the site's arguments when one is set. An account that is not an X profile is checked with yt-dlp
    - **gallery-dl** - Runs gallery-dl on the profile with your Firefox cookies, so it can see accounts and posts that need a login. It works for X, Instagram and Snapchat profiles. An account on another site shows an account error
    - jj-dlp never switches from one lister to another by itself, so a gallery-dl problem is shown as an account error and the basic scraper is not tried
    - The Twitter/X, Instagram and Snapchat templates use **gallery-dl**. A Twitter/X site that existed before this setting was added is switched to **gallery-dl** once. (see [Settings resets](#settings-resets))
    - The dropdown used to be called **Twitter/X Helper**. Its saved value is read from older settings files and saved again under the new name `post_lister`. The switches **Download posts with gallery-dl**, **Download photos directly** and **Download videos directly** were replaced by the **Photo Downloader** and **Video Downloader** dropdowns. Their old values are not read, and a settings reset sets the dropdowns of the Twitter/X, Instagram and Snapchat sites to the template values (see [Settings resets](#settings-resets))
- Finding posts - The newest posts are looked at, newest first, and only the posts of the account are kept
    - Posts of other accounts, such as reposts, are left out
    - With **Basic HTML scraper (X only)**, the posts are the ones linked on the profile page. A pinned post is looked at like any other post, so an older pinned post can be found on the first check
    - With **gallery-dl**, the default arguments list the newest five posts with `--post-range 1-5`, which counts posts and not files, so a post with several pictures is always listed in full. The Instagram template lists the newest 12 posts with `--post-range 1-12`, because the profile feed holds 12 posts per request, so 12 posts cost the same single request as 5. With the default arguments a pinned post is placed by its age like any other post, but the Instagram template's arguments leave pinned posts out with `--option pinned=false`, so they do not use up the 12 posts. A post with no picture or video, such as an X post that is only text, is never added
    - A post that is not known yet is checked once, and a post that was skipped is not checked again until jj-dlp restarts
    - With **gallery-dl**, posts that are already known are left out first, and at most 12 of the rest are added per check, newest first (Snapchat snaps oldest first, and at most 12 as well). Any others are added at the next check
- Videos - On an X site where yt-dlp downloads, each post with a video that is not known yet is checked with yt-dlp, using the site's **yt-dlp listing arguments** on the post's own address
    - A post that has a video is added to the list. A post that only has pictures is added too, one card for each picture, with the **gallery-dl** lister
    - A post that fails for another reason, such as a network problem, is checked again at the next check
    - A post with more than one video is one post, and uses the first video
    - The post's page is the post's link
    - With **Video Downloader** set to **yt-dlp** on a site that is not X, a video is added from gallery-dl's listing without a yt-dlp check, and yt-dlp downloads it from the post's page. A post with several videos downloads the first one for each of them
- One card for each file - With the **gallery-dl** lister, every picture and every video of an X or Instagram post is its own card as soon as the post is listed, and every snap of a Snapchat story is too. The cards are numbered like `(2/4)` in the caption, and the first file keeps the post's own id, so a post that was saved before this was added is not added again
    - The caption is the first line of the post's text, or `Photo post` or `Video post` when it has none, and the time is the time of the post
    - Cards have no thumbnail until the file is downloaded, so the CDN is only asked for each file once. The thumbnail of a picture is made from the picture, and the thumbnail of a video is made from a frame of the file, which needs ffmpeg
    - The link of each file comes from the listing. For a picture it is the picture, and for an Instagram video it is the pre-merged video file that gallery-dl lists next to the `ytdl:` link, so **Video Downloader** **Direct** needs no extra request
- Photo Downloader - **Direct** saves each picture from its link, named `account_date_postid_N.ext`, with the size and time limits of auto-downloads (see [TikTok photos scraper](#tiktok-photos-scraper)). **gallery-dl** runs gallery-dl on the post's page with the **gallery-dl download arguments** and `--range N-N`, where N is the file's position, so each picture costs a post request
- Video Downloader - **Direct** saves the video from its link to a `.part` file that is renamed when it is complete. **gallery-dl** runs gallery-dl like for pictures, using its own default format. **yt-dlp** runs yt-dlp on the post's page with the **yt-dlp download arguments**
    - A download that is stopped by the time limit, or that has a file larger than the size limit, is skipped in the same way as other automatic downloads (see [Auto-download limits](#auto-download-limits)). Other failures show the last `[error]` line of gallery-dl's output, and the files already saved for that card are removed so that a retry starts again. Files of other cards of the same post are not touched
    - The stdout and stderr logs of the site's downloader also hold gallery-dl's output (see [Posts](#posts))

### Paced downloads

- Site-wide queue - The files of each site are downloaded one at a time for the whole site, whichever downloader is used and however many accounts post at once. Sites do not wait for each other, so each site can have one download running at the same time
    - After a download ends, the site waits **Seconds to wait between downloads** plus a random 0 to **Up to this many random extra seconds** before it starts the next one. The wait counts from the end of the download
    - The first download starts at once when nothing of the site is downloading and no wait is running. This applies to **Save**, **HQ**, posts downloaded by **Download new posts automatically** and posts downloaded by **Download existing posts when an account is first checked**, and also after jj-dlp starts with files waiting
    - The next card of the site shows `Waiting mm:ss before downloading` over its thumbnail, and the other waiting cards show `Queued`. The later times depend on random waits, so they are not shown
    - A download that you start by hand joins the queue ahead of the others, and starts at once unless a download or a wait of the site is running
    - Order - Requested downloads first, then Snapchat snaps oldest first, then the newest post's files in order
    - The queue and the waits are kept in memory only. After a restart the first waiting card of a site starts at once
- Expired links - Instagram's links stop working after a few days. A card whose link has expired fails with the downloader's error, such as a `403` or `410` answer, and the account is not listed again for a fresh link
- Snapchat - With **gallery-dl** and the Snapchat template, each snap of an account's live story (the story that disappears after 24 hours) is its own card
    - The listing arguments are `--verbose --cookies-from-browser firefox --dump-json --extractors "{gallery_dl_dir}/gallery-dl-custom" --filter "highlight is False" {url}`. The profile page is requested once, and every snap of the live story is one file in gallery-dl's output. Keep `--dump-json` and `--filter "highlight is False"`, which leave out highlights, spotlights and the profile picture, and do not add `--range`, which would cut the story short. `--post-range` has no effect for Snapchat
    - The module `snapchat_rsc.py` writes one line starting with `[jj-snapchat]` to gallery-dl's output once for each process, at the info log level. jj-dlp logs `Posts: <site>: plugin snapchat_rsc: loaded (v1)` the first time it sees it, and `plugin snapchat_rsc: found at <path>` at launch. When a listing has no such line and no error and finds no posts, the account shows `The Snapchat gallery-dl module was not loaded. Make sure the file gallery-dl-custom/snapchat_rsc.py is next to the bundled gallery-dl executable.` A listing that finds posts without the line only logs `plugin snapchat_rsc was not loaded, so gallery-dl's own Snapchat extractor is used`. Quiet logging (`--quiet`) hides the line
    - `--extractors` makes gallery-dl load the Snapchat extractor from the `gallery-dl-custom` folder next to the bundled gallery-dl executable, whichever gallery-dl executable path is set, so `gallery-dl.conf` does not need `module-sources`. The folder must hold only that extractor. When gallery-dl cannot load it and lists nothing, the check fails with gallery-dl's `Unable to load modules` warning
    - The caption is `Photo post` or `Video post`, the time is the time of the story's newest snap, which every snap of the story shares, and the thumbnail is made from the snap once it has been downloaded
    - At most 12 snaps are added per check, oldest first (earlier time first, and for snaps with the same time the earlier one in the story, which is all snaps of one story), because the oldest snaps disappear first. The rest wait for the next check and a line is added to the Log tab
    - While snaps are waiting, the account is treated as on its first check: no notifications are sent, and the snaps are downloaded automatically only when **Download existing posts when an account is first checked** is on
    - Queued snaps are downloaded oldest first, one at a time with the site's wait between them (see [Paced downloads](#paced-downloads))
    - An account with no live story is not an error, and nothing is added
    - With **Photo Downloader** or **Video Downloader** set to **Direct**, a snap of that kind is saved straight from its link, without running gallery-dl. Pictures are named `account_date_snapid_1.ext` and videos `account_date_snapid.mp4`. The size limit and the time limit of auto-downloads apply (see [Auto-download limits](#auto-download-limits)). A video without a preview picture gets its thumbnail from a frame of the video, which needs ffmpeg
    - A snap whose downloader is **gallery-dl** is downloaded by gallery-dl on the snap's page with the **gallery-dl download arguments** and `--range N-N`, where N is the snap's position in the story. This loads the story page again for each snap. A snap with no direct link is downloaded this way too
- gallery-dl run - One gallery-dl command is run for each account at each check, using **gallery-dl listing arguments**, with `{url}` replaced by the account's profile address and `{gallery_dl_dir}` by the folder of the bundled gallery-dl executable
    - The profile address has no trailing `/` and, for Instagram, no `/posts`. jj-dlp adds nothing to it and does not add the address when the arguments have no `{url}`, so the arguments must name the tab they list
    - The default arguments are `--verbose --cookies-from-browser firefox --dump-json --post-range 1-5 {url}`. jj-dlp reads the JSON that `--dump-json` prints, so keep `--dump-json` (or `-j`) in the arguments
    - The Twitter/X template uses the same arguments with `--post-range 1-3` and `{url}/tweets`, so the command lists the account's newest 3 own posts
    - The Instagram template uses `--resolve-json --option include=posts --option pinned=false --post-range 1-5 {url}`, so only posts are listed. Keep `--resolve-json` (or `--dump-json`) in the arguments
    - The command is stopped after 180 seconds. A rate limit can make gallery-dl wait, so it can run into that limit
    - The stdout and stderr logs of the account's checker also hold gallery-dl's output (see [Posts](#posts))
- Fast check - With **gallery-dl** and **Fast check latest post** on, a check lists only the newest post first, with the **gallery-dl fast check arguments**, and runs the full listing only when it has changed. This saves time, because the full listing of an Instagram account can take about two minutes. The Instagram template has it off
    - The newest post is the one with the highest post ID among what the fast check lists. The Instagram template's arguments list the newest post and the newest reel, so a new reel is noticed too
    - jj-dlp stores the ID of the newest post with the account, after each full listing that finishes. The fast check compares the newest post with it, and any difference, even a deleted newest post, runs the full listing in the same check
    - An account with no stored ID, such as a new account, is checked with the full listing, which is also how its first posts are found. The ID is then stored, and later checks use the fast check
    - If the fast check lists no post of the account, the full listing is run instead and a line is added to the Log tab. This can repeat at every check until the account posts again
    - If the fast check prints an error, takes too long or cannot be started, the check shows an account error in the same way as the full listing, and the stored ID is kept so that the next check tries again
    - The stored ID is not updated when the full listing could not finish, so the next check runs the full listing again
    - If more posts than the full listing's range are made between two checks, the oldest of them are not found, as before
    - A post that the account pins as soon as it is made is not listed when the arguments have `--option pinned=false`
- Problems - Shown as an account error, in the same way as other check problems (see [Posts](#posts))
    - The profile page cannot be loaded (**Basic HTML scraper (X only)**)
    - gallery-dl cannot be started, takes too long, or prints an error such as a missing login. The last `[error]` line of its output is shown
    - The account is not an X, Instagram or Snapchat profile, which gallery-dl listing does not support
    - No posts are found, which can mean the account is private, has no pictures or videos, or Firefox is not logged in to the site
    - Every post that was checked failed for a reason other than having no video
    - The Log tab gets one message when a problem appears or changes (see [Log tab](#log-tab))

### TikTok feed plugin

- TikTok feed plugin - The yt-dlp plugin in `yt-dlp-custom/jj-tiktok-feed` that the TikTok template uses to list an account's newest posts
    - It makes one request to TikTok for each check, instead of a profile page request followed by a feed request, and never pages back. It prints the newest posts, limited by `--playlist-end`, in the same form as yt-dlp's own TikTok listing
    - It is loaded with `--plugin-dirs "{yt_dlp_dir}/yt-dlp-custom"`. The `yt-dlp-custom` folder is the one next to the bundled yt-dlp executable, so the plugin loads with any yt-dlp executable path. The app ships it in `bin/yt-dlp/windows`, `bin/yt-dlp/linux` and `bin/yt-dlp/macos`
    - It is listed with `jjtiktokfeed:{secUid}`. The account's ID is used, so no profile page is read. While the ID is not known yet, `@username` is used, and the plugin first finds the ID with yt-dlp's own TikTok user lookup (see [TikTok Account ID lookup](#tiktok-account-id-lookup))
- Device ID - Every check and download of the site presents the site's **TikTok device_id**, so TikTok sees one device instead of a new one for each command. Each site has its own ID. A site that has none when it is loaded gets a random one, which is saved with the site
- Problems - Shown as an account error, in the same way as other check problems (see [Posts](#posts))
    - `The TikTok feed plugin was not loaded. Make sure the folder yt-dlp-custom/jj-tiktok-feed is next to the bundled yt-dlp executable.` - yt-dlp did not know the plugin, because its folder is missing. Put the folder back
    - A message that starts with `JJFEED_` comes from the plugin itself, for example `JJFEED_HTTP_403` when TikTok refused the request, `JJFEED_EMPTY_BODY` or `JJFEED_BAD_JSON` when TikTok sent no feed, and `JJFEED_API_<code>` when TikTok's feed answered with an error code
    - jj-dlp logs `Posts: <site>: plugin jj-tiktok-feed: loaded (v2)` the first time a check gets that line, and `plugin jj-tiktok-feed: found at <path>` at launch
    - The plugin writes one line starting with `[jj-tiktokfeed]` to yt-dlp's error output after every check, with the HTTP status, the size of the answer, the number of posts and how long the request took. It is in the account's log while its stderr log is on
- Updating - A new version of the app resets the TikTok site's listing and download arguments to the template values once, which also replaces any change you made to them (see [Settings](#settings))
- A custom site can use `{secUid}`, `{deviceID}` and `{yt_dlp_dir}` in its arguments, but its device ID cannot be edited, because the field is for the TikTok site only

### TikTok live plugin

- TikTok live plugin - The yt-dlp plugin in `yt-dlp-custom/jj-tiktok-live` that the **Tiktok** Livestreams template uses to check and record TikTok livestreams
    - It replaces yt-dlp's own TikTok live extractor. It reads TikTok's `api-live/user/room` address only, and takes the stream links from the normal and the HEVC stream data. Without a room ID in the URL, it gets the ID from the profile page
    - It prefers FLV streams over HLS streams
    - It is loaded with `--plugin-dirs \"{yt_dlp_dir}/yt-dlp-custom\"` in the template's checker and recorder arguments. The `yt-dlp-custom` folder is the one next to the bundled yt-dlp executable, shared with the TikTok feed plugin (see [TikTok feed plugin](#tiktok-feed-plugin)). The app ships it in `bin/yt-dlp/windows`, `bin/yt-dlp/linux` and `bin/yt-dlp/macos`
    - Without the plugin folder, or without the argument, yt-dlp's own TikTok live extractor is used
    - The plugin writes one line starting with `[jj-tiktoklive]` to yt-dlp's error output, once for each yt-dlp process, with the plugin version and the yt-dlp version. jj-dlp reads it to know the plugin is loaded
- Log lines - Written to the Log tab
    - `plugin jj-tiktok-live: found at <path>` - At launch and on **Re-check**, when the file is in place
    - `[<site>] plugin jj-tiktok-live: loaded (v1)` - The first time a check of the site gets the plugin's line, and again if that changes
    - `[<site>] plugin jj-tiktok-live was not loaded, so yt-dlp's own TikTok live extractor is used. It should be at <path>` - A finished check without errors or a stall did not get the plugin's line, which is only expected when the checker arguments contain `yt-dlp-custom`. Checks and recordings keep running with yt-dlp's own extractor

### TikTok photos scraper

- TikTok photos scraper - Saves the pictures of a TikTok photo post, which yt-dlp does not download (yt-dlp only saves the post's sound)
    - Turned on per site with **Use TikTok Photos scraper** on the site's card (see [Posts site settings](#posts-site-settings))
    - Applies to posts whose address is on tiktok.com. Every other post is downloaded as usual
    - Needs no login. The post's page is loaded as a visitor who is not logged in sees it, using the user agent from the site's arguments when one is set
- Finding photo posts - When a TikTok post is downloaded, its page is read first
    - A post that has pictures is saved by jj-dlp. A post that is a video is downloaded by yt-dlp as usual
    - When the page cannot be read, for example because TikTok asks for a check, the post is downloaded by yt-dlp as usual, which saves its sound only. The reason is written to the site's downloader log while that log is on (see [Posts site settings](#posts-site-settings))
- Cards - A photo post with several pictures gets one card for each picture
    - The first picture keeps the post's card and the others are added when the download finishes. The caption of each card ends with its place, such as `(2/5)`
    - Each card has the picture icon in its bottom left corner, shows the picture as its thumbnail, and has its own **Open**, **Viewed**, star, **Folder** and **Delete** buttons
    - A post that is not downloaded yet looks like any other post, because its page is only read when it is downloaded
- Files - The pictures are saved in the site's download folder next to the other posts, named `account_date_postid_N.ext`, where `N` is the picture's place in the post
    - The pictures are saved as TikTok sent them, as JPEG, PNG or WebP files, without being changed
    - **Open** opens the picture in the site's **Image viewer**, else the global one, else your default image viewer (see [Player commands](#player-commands))
- Limits - The limits for auto-downloads count the pictures of a post together (see [Auto-download limits](#auto-download-limits))
    - A post over the size limit or the time limit stays `Not saved`, and **Save** downloads it without the limits
    - A download that is not limited, such as **Save**, stops at 500 MB for all the pictures of a post
- Failures - A post whose pictures cannot all be downloaded is `Failed`, and no pictures of it are kept. It is tried again in the same way as other failed downloads (see [Posts](#posts))
- Not covered - The sound of a photo post is not saved, and posts that were downloaded before the switch was turned on are not downloaded again

### tikwm HQ downloads

- tikwm HQ downloads - Downloads a TikTok video in high quality from tikwm.com, a third-party website, instead of by yt-dlp
    - Only the post's ID is sent to tikwm, with no cookies or login. tikwm can still see which videos are downloaded
    - Applies to TikTok video posts only. Photo posts are saved by the TikTok photos scraper, and posts of other sites are downloaded as usual
- When it is used - For each post, the first that applies
    - The **HQ** button of the card was pressed
    - The account's **Resolve TikTok videos with tikwm (HQ)** is **On** or **Off**
    - The site's **Resolve TikTok videos with tikwm (HQ)** switch (see [Posts site settings](#posts-site-settings))
- Steps - The post is submitted to tikwm, which makes the video. jj-dlp asks if it is ready at each of the site's **tikwm check times**, by default 10 and 60 seconds after the submit, and downloads it when it is. It stops waiting after the last check
    - The wait does not count against the time limit for auto-downloads. The download of the file does, and so does the size limit (see [Auto-download limits](#auto-download-limits))
    - Each check after the first writes `Posts: tikwm was not ready for <post id>, checking again at <N>s` to the Log tab (see [Log tab](#log-tab))
- Files - The video is saved in the site's download folder as `account_date_postid.mp4`, which is not the name yt-dlp gives. A post that is replaced by its high-quality file loses the old file, which is deleted for good and not sent to the recycle bin
- Failures - When tikwm cannot make the video, or does not finish by the last check time, the attempt fails and is tried again like other failed downloads. With **Fall back to yt-dlp if tikwm fails** on, the post is downloaded by yt-dlp instead, the reason is written to the Log tab and the **HQ** button stays grey. A download started with the **HQ** button never falls back
- Cancel - Cancelling a high-quality download of a downloaded post puts it back to downloaded, with its file. A transfer that has already started can still finish in the background and leave its file in the folder
- Logging - Only failures are logged, because tikwm is called over the internet and not run as a command
    - Log tab - A failed **HQ** replacement of a downloaded post writes `Posts: high-quality download of <id> failed: <reason>`, and a post that was not saved writes `Posts: download of <id> failed: <reason>`. When the download is over a limit for auto-downloads, `Posts: <id> skipped: <reason>` is written instead. With **Fall back to yt-dlp if tikwm fails** on, `Posts: <reason>; downloading <id> with yt-dlp instead` is written (see [Log tab](#log-tab))
    - Notice - A failed **HQ** replacement of a downloaded post also shows the notice `High-quality download failed: <reason>`
    - Log files - When tikwm cannot make the video or does not finish by the last check time, the timestamp, `tikwm`, the post's URL and the reason are added to the site's downloader log, to the file of each stream you enabled (see [Log files](#log-files)). A failure while downloading the file from the link tikwm gave is not added
    - Not logged - The press of the **HQ** button, the submit and its task ID, each check, the saved file, the replaced file, a download that succeeds and an **HQ** press that is ignored

### TikTok Account ID lookup

- TikTok Account ID lookup - Adds an account from the URL of one of its videos, and keeps the account's ID
    - Used when the **Username** box of the add bar holds a video URL of a tiktok post (see [Posts](#posts))
    - Needs no setting
- Adding - The ID is looked up with yt-dlp from the video before the account is added
    - A status message is shown while the lookup works
    - When the lookup works, the account is added with its ID stored, and starts being checked right away
    - When the account already exists, the ID is stored on it, it is turned on again and its error is cleared, and no second account is added
    - When the lookup fails, nothing is added, the status message says `Account ID resolution failed. Check that the video URL is public and try again.` and the reason is written to the Log tab (see [Log tab](#log-tab))
    - The lookup uses the user agent from the site's **yt-dlp listing arguments** when one is set, and none otherwise, and presents the site's **TikTok device_id**
- Checking - The TikTok template lists an account with its stored ID, so the profile page is not read (see [TikTok feed plugin](#tiktok-feed-plugin))
    - Without an ID, the check looks the account up by its username first. When TikTok will not give the ID out, the account shows an error that asks for the URL of any video from the account. Enter that URL in the add bar to fix it. The account is kept, and its posts are not removed
    - A site with its own arguments that list a profile URL still handles a failed lookup the old way: with an ID stored, the check is run again as `tiktokuser:ID`
- Automatic ID - Every successful check stores the ID found in the results, so a later failure is handled without any action
- The ID is saved with the account in `posts.json` (see [Settings](#settings))

### Open m3u8 instead of site

- Open m3u8 instead of site - Plays a post that is not downloaded from its stream link, so a long video can be watched without downloading it first
    - Set per site with **Open m3u8 instead of site** (see [Posts site settings](#posts-site-settings))
    - Only changes **Open** on a post that is not downloaded. A downloaded post still opens its file, and the **Page** button still opens the post's page
- Getting the link - Pressing **Open** runs the site's yt-dlp with the **m3u8 arguments** on the post's URL, and the status line shows `Getting the stream link…` while it works
    - The link is not saved, so it is found again each time **Open** is pressed
- Playing - The link opens in the site's **Video player**, else the global one, with `{file}` standing for the link (see [Player commands](#player-commands))
    - With both blank, jj-dlp saves a small `.m3u8` file in your system's temporary folder and opens it with the system's default app for that file type. If that app is not a media player, set a **Video player**
    - The post is dimmed once the player has started, then moved to the viewed posts when the list or the tab is switched, following **Mark a post viewed when it is opened**
- Problems - A message is shown in the status line, and written to the Log tab, when the link cannot be found or the player cannot be started (see [Log tab](#log-tab))

## Player commands

- Player commands - Open videos and images with the player or viewer you choose, with its arguments, instead of your system's default app
    - Example - `C:\Program Files\mpv\mpv.exe --screen=1 {file}` opens a video in mpv on the second screen
    - Set globally on the General page of the Settings tab, and per site on the Site card of a livestream site and of a Posts site (see [Settings tab](#settings-tab) and [Posts site settings](#posts-site-settings))
- Two commands - **Video player** opens videos and **Image viewer** opens images, so a video player is never asked to open a picture
    - A file is an image when it ends in `.jpg`, `.jpeg`, `.png`, `.gif`, `.webp`, `.bmp`, `.avif`, `.heic`, `.heif`, `.tif` or `.tiff`. A photo post is always an image
    - On the Files tab, a file that is neither a known video nor a known image, such as a log, is opened in your default app
- Which command is used - The site's command when it is not blank, else the global command, else your system's default app
    - A site's box is blank by default, and its hint shows the global command. The global box is blank by default, and its hint shows `System Default Player`
    - Posts and Posts files - Use the Posts site the post came from. This includes a post's file shown on the Files tab
    - Livestreams, the Processes tab and recordings on the Files tab - Use the livestream site the recording was made for (see [Files tab](#files-tab))
    - A file whose site is not known, or whose site was renamed or removed, uses the global command
- Writing a command - The program, then its arguments
    - The program is a full path or a name on your `PATH`. A path with spaces can be typed as it is when it ends in `.exe`, or put in quotes. A relative path is searched for next to jj-dlp and in the folders above it
    - Arguments are separated by spaces. Put an argument that has spaces in double quotes (example: `--title="my video"`)
    - `{file}` is replaced by the file's path, or by the stream link of a post played from its stream link. It can be inside an argument. When there is no `{file}`, the path is added as the last argument
- Starting the player - The player is started on its own, so jj-dlp does not wait for it and no console window is shown
    - A command that cannot be started is written to the Log tab, and nothing else is opened in its place (see [Log tab](#log-tab))
    - The post is dimmed once the player has been started, following **Mark a post viewed when it is opened**

## Processes tab

- Header - Shows how many are recording, and, with **Show all** on, how many other processes are listed. The CPU and memory totals cover the processes that are listed
    - A streamer has two recorder cards for a short time while a split starts the next part (see [Split recordings](#split-recordings))
- Recorder card - One per running recorder, with the site shown as a rounded tag in its site color (see [Site color](#site-color) and [Process panel](#process-panel-1))
    - State - A red `STALLED N×` chip is shown next to the state when the recording file is missing or has stopped growing, and the status dot turns red too (see [Recording file checks](#recording-file-checks))
        - Clicking the `STALLED N×` chip clears it for that streamer, in the same way as on the Livestreams tab (see [Livestreams tab](#livestreams-tab))
    - Open button - Opens the file the recorder is writing, in the site's **Video player**, else the global one, else your default app (see [Player commands](#player-commands)). Disabled until the file is verified and exists
    - Expanded card - Shows the recorder's full output in an **Output** panel above the **Last line** panel (see [Process panel](#process-panel-1))
- Columns - **Streamer/Account**, **Site**, **State**, **Uptime**, **yt-dlp CPU · MEM**, **ffmpeg CPU · MEM**, **Other CPU · MEM** and **Last output**. A dash stands for anything that does not apply or is not known
- **Show all** - A switch at the top right, off at every launch. Also lists every other process jj-dlp has started, below the recordings, with the oldest first
    - Listed - Livestream and post account checks, post downloads, thumbnails, file conversions, web playback, ffprobe runs, the ffmpeg check at startup, your video or image player, the file manager, `notify-send` on Linux, and the helpers that stop a recorder on Windows
    - Not listed - Files, folders and links opened in your default app, the relaunch after an update, and the [Watcher](#watcher). Post downloads that jj-dlp fetches itself, without yt-dlp or gallery-dl, start no process
    - State - What the process is doing, such as `CHECKING`, `DOWNLOADING` or `CONVERTING`. An ended process stays for about 15 seconds as `EXITED` with its exit code, or `?` when there is none
    - Streamer/Account and Site - A check of several streamers at once shows how many. A file is matched in the same way as on the Files tab, and a post's file also by the post library. A file name is shown when no streamer or account is known
    - CPU and memory - Measured once a second, only while this switch is on and the tab is shown. CPU needs two measurements, and a process that ends before being measured shows dashes
    - Expanded card - Shows the PIDs and the command line. There is no output panel
- Leaving the tab - Every expanded card is collapsed when you switch to another tab, so the output of the recorders is not drawn while the tab is not shown

## Files tab

- Header - The **FILES** title, followed by the status line, with switches on the right
														
    - Delete empty folders - Also deletes the subfolder a file was in when a delete or a move leaves it empty. The output folder itself, and any folder outside it, is never deleted
    - Hide posts - Hides the files of downloaded posts, so they are not listed when a posts folder is also used for recordings. Recordings in the same folder stay in the list
        - A file that is still being downloaded for a post is hidden as well
        - It applies within about a second of turning it on or off
    - The switches are saved
    - **Sync Posts** - A button to the right of **Hide posts**. Looks through the download folders of the Posts sites, including their subfolders, for files whose name holds the id of a post, and links each post that is `Not saved` or `Failed`, or whose saved file is missing, to the file it found
        - Use it after moving or renaming downloaded files, or after moving the posts folder and changing the output folder. Files can have any name and sit in any subfolder, as long as the post's id is in the name
        - When several files have the same post id, the oldest one is used
        - Photo posts are matched to image files, and other posts to video files. Thumbnails, subtitles and unfinished downloads are ignored
        - Posts that are already saved with a file that exists, `Queued`, `Downloading…` or removed are left as they are
        - A message is shown when the scan starts and when it finishes, with the number of posts that were linked
- Buttons - Shown in a row under the title
    - **Expand all** and **Collapse all** - Open or close every group at once. **Expand all** is only available while a group is collapsed, **Collapse all** is only available while a group is open, and both need **Group by** to be something other than **None**
    - **Group by** - A list shown to the right of **Collapse all**. Chooses how the files are grouped, with groups that collapse and expand (see below). It is saved
    - **Open** - Opens the selected file in the player that fits it (see [Player commands](#player-commands)), or in your default app when no player is set
    - **Show in folder** - Shows the selected file or folder in your file manager. On Windows and macOS the item is selected, and on Linux the folder that holds it is opened. A streamer or site group is not a folder on disk, so the status line says so and nothing is opened
    - **Fixup**, **Trim** and **Move** - Open a panel for the selected file (see below). The button of the open panel is highlighted, and pressing it again closes the panel, the same as **Cancel**. Pressing another one of the three switches to that panel
    - **Delete** - Sends the selected file to the recycle bin
    - **Open**, **Fixup**, **Trim**, **Move** and **Delete** need a file to be selected
- Status line - Shown on the title row, beside the **FILES** title. It shows the result of the last action, and goes blank after a few seconds. A message never moves the table, and no blank line is left between the buttons and the table
    - Running jobs are shown after the message, each with a **Cancel** button (see [Jobs](#jobs))
    - An open panel is shown between the buttons and the table
- Table - Lists every file in the output folders, including the files in their subfolders
    - Output folders - The output folder of every site, which is the site's own folder or the global one when it has none (see [Settings tab](#settings-tab)). A folder used by more than one site is listed once
        - With more than one output folder, each one has a header row with the site name and the path, and the number of files in it. Click a header row to collapse or expand it
        - With no sites, a message asks you to add a streamer on the Livestreams tab
        - A folder with no files shows `No files yet`
    - Columns - **Name**, **Status**, **Modified**, **Size** and **Rate**
        - Name - The header starts at the left edge of the table, and its label starts at the left edge of the header, not at the indented names below it
        - Status - `WRITING` while the file's size is still changing (a collapsed folder row also shows `WRITING` while any file inside it is writing), and `IDLE` once it has stayed the same for 3 seconds. While a job is running on the file, the job is shown instead: `Fixing…`, `Trimming…` or `Moving…`
        - Modified - The time the file was last changed, in your local time
        - Rate - How fast the file is growing, shown only while it is `WRITING`
    - Sorting - Click a column header to sort by it. The first click sorts ascending, and clicking the same header again flips the direction. An arrow shows the column and the direction
        - **Name** puts numbers in order by value, and ignores upper and lower case, so `part2` comes before `part10`
        - **Status** puts `IDLE` files first when ascending
        - **Modified** compares the time to the minute, and files in the same minute are put in name order
        - **Rate** sorts by the rate that is shown, so files that show `—` count as zero and are put together, in name order, ahead of the files that are writing when ascending. The fastest growing files come last when ascending
        - The column and the direction are saved
    - Group by - Chooses how the rows are grouped
        - **None** - One list, with the subfolder path shown in front of the file name
        - **Folder** - Each subfolder is a row, and the files of a subfolder are shown under it, indented
        - **Streamer** - Each streamer is a row, with the files of that streamer under it
        - **Site** - Each site is a row, with the files of that site under it
        - **Site\Streamer** - Each site is a row, with a row for each of its streamers under it, and the files under those
        - **Streamer\Site** - Each streamer is a row, with a row for each of its sites under it, and the files under those
        - With any grouping other than **None**, the subfolder path is not shown in front of the file name
    - Groups - Each group is a row with a ► when it is collapsed and a ▼ when it is open, and the number of files inside it. The files of a group are shown under it, indented
        - A collapsed group row shows `WRITING` in the Status column while any file inside it is `WRITING`, so a file that is being written is not hidden by the group. It is not shown while the group is open, because the file's own row shows it
        - A single click on a group row selects it and collapses or expands it
        - Groups are ordered by the sort, using the first file in each group. When sorted by **Name**, the streamer and site groups are in alphabetical order of their names instead, and descending reverses it
        - A group inside a collapsed group is not shown
        - Which groups are collapsed is not saved, so every group is open again after jj-dlp restarts
        - Other - Files whose streamer or site is not known are shown in a group named **Other**, which is always the last group. With **Site\Streamer** and **Streamer\Site**, a file needs both to be known, and is shown in **Other** when one is missing
    - Streamer and site of a file - Streamer and site groups need to know which streamer and site each file came from. They do not depend on the subfolders the files are saved in
        - Recorded files - When a recording's file is confirmed, jj-dlp remembers the streamer and the site it was recorded for, so the file is grouped under them even when it is renamed by a recording suffix, or saved with no subfolder (see [Recording file checks](#recording-file-checks))
        - Fixup, Trim and Move give the new file the streamer and site of the original, and so does the `_part1` rename of a recording's first file (see [Jobs](#jobs) and [Split recordings](#split-recordings))
        - A file that is renamed or moved outside of jj-dlp is no longer remembered, and is grouped in the same way as a file that was saved before jj-dlp remembered them
        - Files that are not remembered - The streamer is found from the file's path under the output folder, and then from its file name. Only a streamer that is in the Livestreams tab now is matched, and any other name leaves the file in **Other**
            - A subfolder with the same name as a streamer is checked first, in any upper or lower case
            - The file name must contain the whole streamer name, in any upper or lower case, so a name inside a longer word is not matched. When several streamers match, the one with the longest name is used
            - The site is the site of the matched streamer. When streamers with the same name are on more than one site, the file is grouped under the streamer, and is shown in **Other** when it is grouped by site
        - A remembered streamer keeps the name it had when the file was recorded, so renaming or removing the streamer does not move the file
        - What is remembered is kept in `file_owners.json` in the settings folder, and a file that is gone from a folder that still exists is dropped from it when jj-dlp starts (see [Settings](#settings))
    - Refresh - The list is refreshed every second while the tab is open and something is recording, being written or being moved, and less often while nothing is
        - The selection stays on the same item. When the selected file is gone, the selection moves to the next one in the list
        - With **Group by** set to anything other than **None**, the selection moves to the next file in the same group (folder, streamer or site), or to the previous file when it was the last one in the group. It only leaves the group when no file is left in it
        - After a file is deleted, or is gone because a move finished, the list scrolls only when the new selection would be outside the visible part of the list, and puts it in the middle. It stops at the top or bottom of the list when there are not enough rows to centre it. A selection that is already visible does not move the list
    - Moving - While a move is writing its new file, a `MOVING` row shows the new file's name, `WRITING`, its size and its rate. It cannot be selected
    - Footer - The number of files, their total size, and a reminder of the keys, including the keys that move the selection
- Selecting - Click a row to select it, and double-click a file to open it. A file is opened with the player commands (see [Player commands](#player-commands))
    - **↑**, **↓**, **PgUp**, **PgDn**, **Home** and **End** move the selection, and the list scrolls to keep it in view
    - **Enter** opens the selected file, or collapses or expands the selected folder
    - **Space** shows the selected item in your file manager, the same as **Show in folder**
    - **Del** sends the selected file to the recycle bin
    - **Shift+Del** deletes the selected file permanently, without asking
    - **Esc** closes the open panel
    - The keys only work while no panel is open, so typing in a panel never deletes a file
- Delete - **Del**, **Shift+Del** and the **Delete** button
    - The result is shown in the status line, and a failure shows the reason
    - A file that a job is running on cannot be deleted. Cancel the job first (see [Jobs](#jobs))
    - With **Delete empty folders** on, the subfolder is deleted too when it is left empty, in the same way as the file: to the recycle bin after **Del**, and permanently after **Shift+Del**
- Fixup panel - Rewrites the selected recording with ffmpeg, without re-encoding, which repairs a recording whose file has problems
    - **Delete original when finished** - Sends the original file to the recycle bin once the new file is complete. When the new file has the same format, it takes the original's name
    - **Convert to MP4 (no re-encode)** - Saves the new file as an MP4
    - **Run fixup** starts the job. **Cancel** closes the panel
    - Without **Delete original when finished**, the new file is saved next to the original with `_fixed` added to its name. When converting to MP4 the new file has the `.mp4` extension instead. A name that is already used gets ` (2)`, ` (3)` and so on
    - The new file gets the modified time of the original
- Trim panel - Cuts a section out of the selected recording with ffmpeg, without re-encoding
    - **Start** and **End** - Each is three boxes for hours, minutes and seconds, with the `:` already in place, so nothing but digits is typed. A box holds up to 2 digits, and the cursor moves to the next box after the second digit. A blank box counts as 0
    - Minutes and seconds must be 59 or less, and **End** must be later than **Start**. A message in the status line says what is wrong, and the panel stays open
    - **Delete original when finished** and **Convert to MP4 (no re-encode)** - The same as in the Fixup panel
    - **Run trim** starts the job. **Cancel** closes the panel
    - The new file is saved next to the original with `_trimmed` added to its name, and a name that is already used gets ` (2)`, ` (3)` and so on
- Move panel - Moves the selected recording to any folder you choose
    - **Fixup the file during the move** - Rewrites the file with ffmpeg while moving it, in the same way as the Fixup panel
    - **Choose destination…** - Opens your system's save dialog, with the name of the file filled in. The dialog starts in the folder used for the last move. Choose a folder, and change the name if you like, then confirm to start the move right away. Closing the dialog without confirming does nothing
    - A file with the same name in the destination is replaced when you confirm the dialog's question about replacing it
    - The folder is saved, and the dialog starts there the next time
    - The destination folder is created if it does not exist
    - While the move runs, the new file is written under a temporary name, `<name>.moving.<extension>`, and renamed when it is complete. The original is deleted permanently once the new file is complete
    - Without the fixup, a move to the same drive just renames the file, which is instant. A move to another drive copies the file in pieces, and then deletes the original
    - With **Delete empty folders** on, the folder the file was in is sent to the recycle bin when the move leaves it empty
- Jobs - Fixup, Trim and Move each run in the background, so the tab and the rest of jj-dlp stay usable, even when you switch to another tab
    - Only one of each kind can run at a time. Starting a second one shows `A Fixup is already running - please wait`, and a file can only have one job at a time
    - **Cancel** - Shown on the status line for each running job. It stops ffmpeg, or the copy, and deletes the partly written file. The original is never changed by a job that is cancelled
        - Once the new file is complete and the job is deleting the original or renaming the new file, the button shows `Finishing…` and cannot be used
    - A job that fails shows the last error line of ffmpeg, and removes the partly written file
    - When the new file is complete but the original cannot be deleted, the original and the new file are both kept, and the message says so
    - A job that finishes, fails or is cancelled is shown in the status line, and written to the Log tab (see [Log tab](#log-tab))
- ffmpeg - Fixup, Trim and Move with the fixup option run ffmpeg from your `PATH`
    - If ffmpeg is not found, the status line shows `ffmpeg not found in PATH`
    - Unlike recording, the Files tab does not use `--ffmpeg-location` from a site's command, or an ffmpeg in the yt-dlp folder (see [Setup notices](#setup-notices))
    - Moving a file without the fixup does not need ffmpeg
- Settings - The sort column and direction, **Group by**, **Delete empty folders**, **Hide posts** and the folder of the last move are saved in `gui.json` (see [Settings](#settings))

## Settings tab

- Page switch - **Livestreams**, **Posts**, **Check Frequency**, **Recording Priority**, **Rates**, **Notifications**, **Web UI** and **General** buttons at the top of the tab, with the **Open settings folder** button at the far right of the same row, shown on every page (see [Settings](#settings)).

- Posts page - Holds the settings of the Posts sites (see [Posts site settings](#posts-site-settings))

- Web UI page - Holds the settings of the web page that jj-dlp can serve (see [Web UI](#web-ui))
    - A note at the top says **The Web UI is intended to be used on your local network only.**
    - **Enable Web UI** switch - Turns the server on or off at once, using the values typed in the boxes below
    - Status - A dot and a line of text. Gray is **Off**, amber is **On, waiting for a username and password**, green is **Running on port N** and red is **Could not start** followed by the reason, such as a port that another program already uses
    - Address - Shown while the server is running, for example `http://192.168.1.77:8766`, with a **Copy** button. It is this PC's address on the local network, looked up when the page opens and when the status changes
    - Missing files note - An amber line shown under the address while the web page files are not found: **Static web bundle not found: copy the Svelte 'out' folder into bin/web-gui next to jj-dlp.**
    - **Port** box - Digits only. The default is 8766
    - **Username** box and **Password** box - The password box is always empty and hides what is typed. A line under it says whether a password is saved. Leave it blank to keep the saved password
    - **Apply** button - Saves the port, the username and a new password, and restarts the server at once. It is only available while one of them differs from what is saved

- Check Frequency page - Changes the check frequency of many streamers and accounts, without opening each one's settings
    - One row for each streamer and each Posts account, with its name and a dropdown with **Highest**, **High**, **Normal**, **Low** and **Lowest**, each with the site's interval in a few characters, for example `Normal (3m)`. Picking one saves it at once: the row moves to its new place in the sort order and its outline lights up, then fades over a second and a half (with animations off, the outline is steady for that long). Rows are grouped by site, livestream sites first, and each group's header has the number of rows, as in `Twitch (Livestreams) (12)` or `TikTok (Posts) (30)`. Switched-off sites and sites with nothing added are left out
    - Last live - A streamer's name is followed by a dot and the time since they were last live, such as `3d ago`, `5h ago`, `12m ago` or `<1m ago`, or `live` while they are live. Nothing is shown for a streamer never seen live, or for Posts accounts
    - Columns - The rows fill the height of the window and then continue in further columns, so about 170 rows are visible at the default window size without scrolling, and more in a wider or taller window. A group that continues in the next column has no header there. When there are more rows than fit, the page scrolls
    - Hovering over a header shows the site's interval for each frequency. Hovering over a name that was cut short shows the full name
    - Order - Within each group, rows are sorted by check frequency, Highest first, then by name. The order cannot be changed
    - Only in the desktop app
- Recording Priority page - Holds the recording limit and the priority list (see [Recording Priority](#recording-priority))
    - Recording limit card - The **Recording limit** box, with the **Revert** and **Save changes** buttons on the right. A blank box means no limit, and only digits can be typed. It stays in place while the priority list scrolls, and shows an unsaved changes message beside the buttons while there are edits (see [Recording Priority](#recording-priority))
    - Priority card - The **PRIORITY** title with the **Move up** and **Move down** buttons, then one row for each streamer with its **Always record** switch. The title row stays in place, and only the rows scroll
    - Edits are held as a draft until you click **Save changes**. Nothing is applied while you edit

- Rates page - Shows the requests each check makes (see [Rates](#rates))

- Notifications page - Holds the notification and warning settings of the sites and the global notification settings (see [Notifications](#notifications), [Output warnings](#output-warnings), [Restart warnings](#restart-warnings) and [Recording file checks](#recording-file-checks))
    - Sub-pages - **Livestreams**, **Posts** and **General** buttons at the top of the page
    - Livestreams sub-page
        - Site list - Shown at the top of the sub-page. Chooses the site whose settings are shown, and every field below belongs to that site. It lists the sites you have set up on the Livestreams page
        - A note is shown under the site list while notifications or warnings are disabled globally (see below)
        - Edits are held as a draft until you click **Save changes**. The draft is the same one as in the Site card, so an edit made in either place is shown in both, and **Save changes** in either place saves both
        - Enable Notifications for <site> Livestreams - The master switch for notifications about the site's streamers (see [Notifications](#notifications)). A streamer's own setting can override it
        - Enable Warnings for <site> - Shown to the right of **Enable Notifications for <site> Livestreams**. Turns every warning chip of the site on or off at once. Greyed out and shown off while all warnings are disabled globally. The **Warn** choices of the list below are kept, and apply again when it is turned on
        - Desktop Notifications - Shows a desktop notification. Greyed out and shown off while **Enable Notifications** is off. The choice is kept, and shown again when **Enable Notifications** is turned on
        - Mobile Notifications (ntfy) - Sends an ntfy notification to the topic below. Greyed out and shown off while **Enable Notifications** is off, in the same way as **Desktop Notifications**
            - Save changes is unavailable while it is on and neither **ntfy topic** nor the global ntfy topic is valid
        - Send test button - Sends a test notification to the channels that are turned on, using the values on the page. Unavailable while neither channel is on, or while **Mobile Notifications (ntfy)** is on and no valid topic is set
        - Notification Cooldown (minutes) - The minutes before the same kind of notification is sent again for the same streamer, from 0 up. 0 turns the cooldown off. Save changes is unavailable until it is blank or a whole number of at least 0
        - Notification Timeout (seconds) - How many seconds the desktop notification is shown, from 1 up. Save changes is unavailable until it is blank or a whole number of at least 1
        - ntfy topic (example: j73hd92xl) - The topic name used for ntfy notifications. The field is greyed out, has no hint text and cannot be edited while **Mobile Notifications (ntfy)** or **Enable Notifications** is off. The field has a red border while both are on and no valid topic is set. A topic can use letters, digits, `-` and `_`, up to 64 characters
            - While the field can be edited and is blank, its hint text shows the global ntfy topic, which the site then uses
            - **Randomize** button - Shown beside the field. Fills it with a new random topic. Greyed out while the field cannot be edited. Nothing is saved until you press **Save changes**
            - Anyone who knows the topic name can read the notifications sent to it, so choose a name that is hard to guess. It is saved as plain text in `sites.json`
        - Wait for confirmed growth - Holds the went live notification until the recording file is seen growing
        - Notify when already live at launch - Also sends the went live notification when a streamer is already live at their first check after jj-dlp starts
        - Notifications and warnings list - Shown under the **NOTIFICATIONS AND WARNINGS** title, with **Notify**, **Warn** and **Flash** columns and a row for each of **Live**, **Stalled**, **Restarts**, **Interrupts** and **Errors**
            - **Live** - The first row. It has only a **Notify** switch, which turns the went live notification on or off for the site
            - **Notify** - Sends a notification for that kind (see [Notifications](#notifications)). Greyed out and shown off while **Enable Notifications** is off, while **Desktop Notifications** and **Mobile Notifications (ntfy)** are both off, or while all notifications are disabled globally
            - **Warn** - Shows the chip for that kind: `STALLED N×`, `RESTARTED N×`, `INTERRUPT N×` or `ERROR N×`. Greyed out and shown off while **Enable Warnings** is off, or while all warnings are disabled globally
            - **Flash** - Pulses the **Livestreams** tab button and colors a streamer's row of the site while the chip of that kind is showing (see [Livestreams tab](#livestreams-tab)). The **Live** row has none. Greyed out and shown off while the **Warn** switch of its row is off, while **Enable Warnings** is off, or while all warnings are disabled globally. The choice is kept, and applies again when they are turned on
                - While it is off for a kind, the tab button and the rows do not change color for that kind, and the chip and the **Clear warnings** button work as normal
            - Every new site except one made from the **Twitter/X** template starts with **Warn** and **Flash** on in the **Stalled** row. Existing sites keep their saved choices
            - A new site made from the **Twitter/X** template starts with **Flash** off in the **Errors** row, and **Warn** and **Flash** off in the **Stalled** row. Every other new site has them on
            - **Notify**, **Warn** and **Flash** are separate, so a kind can send notifications without showing its chip, and the other way round
        - Clear warnings after (minutes, 0 = never) - How many minutes after a warning's latest trigger its chip is cleared, from 0 up. It applies to the restart, interrupt, error and stalled warnings, and the count is kept when a chip is cleared. 0 never clears them, and is different from leaving the field blank. Save changes is unavailable until it is blank or a whole number of at least 0 (see [Restart warnings](#restart-warnings), [Output warnings](#output-warnings) and [Recording file checks](#recording-file-checks))
        - Warning threshold (restarts) - How many restarts a streamer needs before the `RESTARTED N×` chip is shown, from 1 up. Save changes is unavailable until it is blank or a whole number of at least 1
        - A hint under these two fields says that restarts are counted based on **Consider a stream ended after (minutes)** in Settings > Livestreams
        - Warn if file doesn't exist after (seconds) - How many seconds after the recording file is verified the file must exist, from 1 up. Save changes is unavailable until all four recording file times are blank or valid (see [Recording file checks](#recording-file-checks))
        - Warn if file doesn't start growing after (seconds) - How many seconds after the file is verified before it must start growing, from 1 up
        - Warn if file stops growing for (seconds) - How many seconds the file may go without growing before the recording is marked `STALLED`, from 1 up
        - Check for growth every (seconds) - How often the recording file is checked, in seconds (minimum 5)
        - Interrupt patterns (separate with |) - The phrases that make a line of the recorder's output count toward the `INTERRUPT N×` chip and send the interrupt notification, separated with `|` and matched in any upper or lower case. The box is required while the **Notify** or **Warn** switch of the **Interrupts** row is on, and has a red border while it is blank, and **Save changes** is unavailable until it has a value. It is shown blank and greyed out, and cannot be edited, while both switches are off. A blank field is not replaced by a default (see [Output warnings](#output-warnings))
        - Error patterns (separate with |) - The phrases that make a line of the recorder's output count toward the `ERROR N×` chip and send the error notification, in the same way. It is shown beside **Interrupt patterns**, in one row. Both fields apply from the next line of output
        - Save changes button - Saves your edits. Unavailable while there are no edits, or while the draft is not valid
        - Revert button - Discards your edits
        - Defaults button - Fills the page with the notification and warning settings a site starts with, which are those of the site template with the same name as the site, or the **New site** settings for any other name. The other Site card settings are not changed. Nothing is saved until you press **Save changes**, and **Revert** brings back the saved values
        - unsaved changes - A chip shown beside the buttons while the draft is different from what is saved
    - Posts sub-page
        - Site list - Shown at the top of the sub-page. Chooses the Posts site whose settings are shown
        - Edits are held as a draft until you click **Save changes**. The draft is the same one as in the Posts site card, so an edit made in either place is shown in both
        - Enable Notifications for <site> Posts - The master switch for notifications about new posts on the site (see [Posts](#posts))
        - Desktop Notifications - Shows a desktop notification. Greyed out and shown off while **Enable Notifications** is off. The choice is kept, and shown again when **Enable Notifications** is turned on
        - Mobile Notifications (ntfy) - Sends an ntfy notification to the topic below. Greyed out and shown off while **Enable Notifications** is off, in the same way as **Desktop Notifications**
        - ntfy topic (example: j73hd92xl) - The topic name used for ntfy notifications. The field is greyed out, has no hint text and cannot be edited while **Mobile Notifications (ntfy)** or **Enable Notifications** is off. The field has a red border while both are on and no valid topic is set, and Save changes is unavailable until one is. While the field can be edited and is blank, its hint text shows the global ntfy topic, which the site then uses
            - **Randomize** button - Shown beside the field. Fills it with a new random topic. Greyed out while the field cannot be edited. Nothing is saved until you press **Save changes**
        - Save changes button, Revert button and unsaved changes chip - Work in the same way as on the Livestreams sub-page
    - General sub-page - Applies to every site, Livestreams and Posts. Changes apply immediately, and are saved in `settings.json` (see [Settings](#settings))
        - Disable all notifications globally - Stops every notification, without changing any site's own settings. The notification controls on the other sub-pages are greyed out while it is on (see [Notifications](#notifications))
        - Disable all warnings globally - Hides every warning chip, without changing any site's own settings. The **Warn** controls on the Livestreams sub-page are greyed out while it is on. Notifications are not affected
        - Global ntfy topic (example: j73hd92xl) - The ntfy topic used by every site whose own topic is blank. A topic can use letters, digits, `-` and `_`, up to 64 characters, and it can be left blank. The **Save** button, or Enter, saves it, and the field has a red border and **Save** is unavailable while a topic that is not blank is not valid
            - **Randomize** button - Fills the box with a new random topic of 12 lowercase letters and digits. Nothing is saved until you press **Save**
            - **Revert** button - Puts the saved topic back in the box. Unavailable while the box is the same as the saved topic
            - While no topic has been saved, jj-dlp generates a random topic when it starts and saves it right away, so sites with a blank ntfy topic can use it

- Livestreams page
    - Site list - Chooses the site whose Site card is shown. Shown at the top of the page, above the Site card
        - It lists every site you have set up and every site template that has no site yet, followed by **New site**
        - Site templates - Pre-created settings for some popular sites. A template does not need to be chosen before streamers can be added. Its site is created when the first streamer is added to it from the Livestreams tab, and choosing the template here is for editing the site's settings first (see [Livestreams tab](#livestreams-tab))
        - A template fills in the site name, URL template, checker arguments, recorder arguments, site color and the interrupt and error patterns. Every other field is left blank, so it uses the default (see [Site defaults](#site-defaults)). **Quick check ended streams** is on in every template. The **Youtube** template also fills in **Check every, while live (seconds)** (900 seconds). The **Twitter/X** template also fills in **Check every** (300 seconds), **Check every, while live (seconds)** (900 seconds), **Stream checker** and the gallery-dl arguments (see [Twitter/X livestreams](#twitterx-livestreams)). The **Tiktok** template adds `--plugin-dirs "{yt_dlp_dir}/yt-dlp-custom"` to its checker and recorder arguments, which loads the TikTok live plugin (see [TikTok live plugin](#tiktok-live-plugin))
        - Choosing a template that has no site yet adds the site and shows its Site card
        - Choosing a template for a site that already exists does not add a second site (names are compared ignoring case). The Site card of the existing site is shown instead
        - While no site is chosen, such as before any site has been added, the list shows `Site` and no Site card is shown
        - **New site** opens an empty Site card. The card is not saved until you add it
            - **Add site** button - Adds the site. Unavailable until the card has a site name and a URL template, and every field is valid
            - **Discard** button - Closes the card without adding a site
            - Choosing **New site** again keeps the card you are editing
            - After the site is added, its Site card is shown
            - The **Revert** and **Defaults** buttons are not shown on the blank card
																																																														   
        - Each template comes with its own site color
																		   
    - Site card
        - The fields are arranged in compact rows, so all of a site's settings fit in the default window size. The site name and URL template labels include an example, and the checker arguments and recorder arguments labels include a short description of their placeholders
        - A field that can be left blank shows its default as grey hint text (see [Site defaults](#site-defaults))
        - Site name (example) - The display name for the site. Required, with no default. The field has a red border while it is blank, and Save changes is unavailable until it has a name
        - URL template (example) - The stream address for the site, with `{username}` where the streamer's name goes. Set this before adding streamers to the site. Saving a changed template rewrites the saved URL of every streamer built from the old template. Required, with no default. The field has a red border while it is blank, and Save changes is unavailable until it has a value
        - Check every (seconds) - Five fields below the site name and path, one for each check frequency from **Highest** to **Lowest**: how often to run the yt-dlp checker command for the streamers with that frequency, in seconds, from 5 up (defaults 60, 120, 180, 300 and 900). The time is counted from when the previous check has finished, so a slow check does not shorten it. Save changes is unavailable until every field is blank or a whole number of at least 5. A streamer picks its frequency in its settings (see [Streamer settings](#streamer-settings))
        - Check every, while live (seconds) - A sixth field to the right of the **Lowest** field: how often a streamer that is live is checked, in seconds, from 5 up. A blank field (hint text `Default`) checks live streamers together with the others, at their frequency's interval, as before
            - When set, a streamer that is seen live leaves its frequency's check and is checked by itself at this interval, together with the site's other live streamers. It goes back to its frequency's check when it is no longer seen live, and a streamer that is not live is not affected. The **Twitter/X** template uses 900 seconds, which keeps the number of requests to X low while a streamer is live
            - The first check of a live streamer is made within one interval after the streamer was seen live. With [Quick check](#quick-check) on, a recording that ends on its own is checked again shortly after, without waiting for this interval
            - Save changes is unavailable until the field is blank or a whole number of at least 5
																														  
        - Consider a stream ended after (minutes) - How many minutes the checker must go without seeing the streamer live before the live time is cleared, from 1 up (default 30). Save changes is unavailable until it is blank or a whole number of at least 1 (see [Live time](#live-time))
																																																																																									
																																																				  
        - The restart, warning, file check, notification and pattern fields of a site are on the Notifications page (see below). **Consider a stream ended after (minutes)** stays here, and also sets how soon after an unexpected exit a new recorder counts as a restart (see [Restart warnings](#restart-warnings))
																																																																																																																																																													  
																																																														
																																															 
																																																																													 
																																																																													 
        - Site color - The color of the site's name and tags (see [Site color](#site-color)). The hex field has a red border and Save changes is unavailable until the hex value is valid
            - Swatch - Shows the color that will be used
            - Hex field - The color as `#RRGGBB`, with or without the `#`. It is saved in uppercase. Disabled while **Use theme color** is on
            - Use theme color - Uses the accent color of the current theme instead of a chosen color
            - Preset swatches - A row of colors to click. Clicking one fills the hex field and turns **Use theme color** off. The swatch that matches the current color is outlined
																																																																			 
																															   
																																						  
																							   
																																										
																																												  
																																								
																								 
																																																							 
																																																													
																																													   
																																																																																	   
																																									  
														
																					   
																										   
																																							 
        - Name restarted recordings _partN - Names a recording that starts again during the same stream with the next `_partN` (see [Auto-suffix](#auto-suffix)). A streamer's own setting can override it. Shown beside **Consider a stream ended after (minutes)**
        - Path to yt-dlp executable - The full path to yt-dlp, just `yt-dlp` if it is on your `PATH`, or a relative path such as `bin\yt-dlp\windows\yt-dlp.exe` (see [yt-dlp path](#yt-dlp-path)). Leave blank to use the bundled yt-dlp for your platform. The hint shows the path that will be used
        - Default Check Frequency - A dropdown with **Highest**, **High**, **Normal**, **Low** and **Lowest**, shown at the right of the first row, each with the interval typed for it, for example `Normal (every 3 minutes)`. It is the check frequency a streamer added to the site starts with, and changing it does not change streamers that are already added. **Normal** by default, in every template
        - yt-dlp checker arguments ( {urls} = list of streamer's URL, {yt_dlp_dir} = yt-dlp folder ) - The yt-dlp arguments or options to pass when checking for livestreams. Shown to the left of **gallery-dl checker arguments**. Leave blank to use `--verbose --print-traffic --dump-json {urls}`
            - **Copy** button - Shown to the right of the box. Copies the hint while the box is blank, and otherwise the text that is in the box
            - The output format is detected from the arguments. `--dump-json` (or `-j`) reads one JSON line per live stream, and `--simulate` (or `-s`) reads the lines printed by `--print`. If both are present, `--dump-json` is used
            - A warning is shown under the row when the arguments have neither, because no live streams can be detected without one of them (see [Problems](#problems))
            - While **Stream checker** is **gallery-dl**, these arguments are used to check the livestream links that gallery-dl finds, with `{urls}` standing for those links
        - Stream checker - Chooses what finds a streamer's livestream. **yt-dlp** (the default) checks each streamer's URL directly. **gallery-dl** lists the newest posts of the streamer's X profile for a livestream link, and yt-dlp then checks each link found (see [Twitter/X livestreams](#twitterx-livestreams))
            - Choosing **yt-dlp** blanks the two gallery-dl fields below and turns them off. The text in them is cleared, so it is gone if **gallery-dl** is chosen again before the card is reverted
            - The **Twitter/X** template starts with **gallery-dl**
        - Path to gallery-dl executable - The full path to gallery-dl, just `gallery-dl` if it is on your `PATH`, or a relative path (see [gallery-dl path](#gallery-dl-path)). Leave blank to use the bundled gallery-dl for your platform. The hint shows the path that will be used. Blank and turned off while **Stream checker** is **yt-dlp**
        - gallery-dl checker arguments ( {url} = streamer's profile URL ) - The gallery-dl arguments that list a streamer's profile posts, with `{url}` where the profile URL goes, without a trailing `/` or `/tweets` (nothing is added to it, so write `{url}/tweets`). Shown to the right of **yt-dlp checker arguments**. The listing must be printed with `--dump-json`. Required while **Stream checker** is **gallery-dl**, and there is no default: the field has a red border, and Save changes (or Add site) is unavailable, while it has no `{url}`. Blank and turned off while **Stream checker** is **yt-dlp**
            - **Copy** button - Shown to the right of the box. Copies the text that is in the box, which is nothing while the box is blank or turned off. It stays available in both cases
            - Use `-o cards=ytdl` so a post that only holds a livestream card is listed, and `--post-range 1-3` to list only the newest 3 posts
        - yt-dlp recorder arguments ( {url} = the streamer's URL, {yt_dlp_dir} = yt-dlp folder ) - The yt-dlp arguments or options to pass when downloading a livestream. Leave blank to use the default`
            - **Copy** button - Shown to the right of the box. Copies the hint while the box is blank, and otherwise the text that is in the box
            - A warning is shown under the field when `--no-part` is missing, because the recording file cannot be verified without it. Not shown while the field is blank, because the default has `--no-part` (see [Recording file checks](#recording-file-checks))
        - Output folder - The path to save the livestream file. Leave blank to use the global output folder, and the hint shows the full path of the global output folder
            - **Browse** button - Shown beside the field. Opens your system's folder dialog, which starts in the folder that is used now. Choosing a folder fills the field, and nothing is saved until you press **Save changes**
            - **Open** button - Shown beside the **Browse** button. Opens the folder in your file manager, and creates it if it does not exist. It opens the global output folder while the field is blank
        - Subfolders - The subfolders each recording is saved in, below the output folder (see [Recording subfolders](#recording-subfolders))
            - Choose `No subfolder`, `streamer\`, `site\`, `streamer\site\` or `site\streamer\` (default `streamer\`)
            - Streamers use this layout unless their own settings choose another one (see [Streamer settings](#streamer-settings))
            - Effective path - Shows the full path a recording will be saved to, with `<streamer>` in place of the streamer's name (example: `Effective path: C:\Users\owner\Videos\jj-dlp\Twitch\<streamer>\<filename>.mp4`)
            - A warning is shown under the path when the recorder command has an absolute `--output` path, which stops subfolders from applying
        - Video player - The command that opens this site's recordings. Leave blank to use the global **Video player**, and the hint shows it (or `System Default Player` while that is blank). The label of the box is `Video player (example: C:\Program Files\mpv\mpv.exe --screen=1 {file})` (see [Player commands](#player-commands))
        - Image viewer - The command that opens this site's images. Leave blank to use the global **Image viewer**, and the hint shows it (or `System Default Player` while that is blank). Shown beside **Video player**. The label of the box is `Image viewer (example: C:\Program Files\IrfanView\i_view64.exe {file})`
        - Split recordings - Splits recordings of the site's streamers into parts (see [Split recordings](#split-recordings)). A streamer's own setting can override it
        - Split the recording after (minutes) - How many minutes each part runs, from 1 up. The field has a red border and Save changes is unavailable while **Split recordings** is on and the field is blank. Save changes is also unavailable while it holds anything other than a whole number of at least 1. Typing a value turns **Split recordings** on, and turning **Split recordings** off clears the field
																																																		  
        - Upgrade quality when available - Restarts a recording once when the stream offers a higher quality than the one being recorded (see [Upgrade quality](#upgrade-quality)). A streamer's own setting can override it. Shown under **Split recordings**
        - Restart stalled recordings - Stops a recording that has become `STALLED` and starts it again, up to a limit for each live time (see [Restart stalled recordings](#restart-stalled-recordings)). Shown under **Upgrade quality when available**
        - Quick check ended streams - Checks a streamer again on its own shortly after its recording ends (see [Quick check](#quick-check)). A streamer's own setting can override it. Shown under **Restart stalled recordings**
        - Quick check after (seconds) - How many seconds after a recording ends the quick check is made, from 1 up. A blank field uses the fallback shown as hint text. Save changes is unavailable until it is blank or a whole number of at least 1. Shown beside **Quick check ended streams**
        - Pause checking - Stops the site's streamers from being checked, so no new checks run for the site until it is turned off again
            - Recordings that are already running carry on, and a `PAUSED` chip is shown in the site header on the Livestreams tab (see [Livestreams tab](#livestreams-tab))
            - It applies when the site is saved, and checking starts again right away when it is turned off
																															 
																							   
																																								
																																														   
        - Save changes button - Saves your edits. Unavailable while the site name or URL template is blank, or any field is invalid
																																																													 
        - Revert button - Discards your edits
        - Defaults button - Fills the card with the default settings. Nothing is saved until you press **Save changes**, and **Revert** brings back the saved values
            - Everything except **Site name** is reset. The timings, yt-dlp path and other optional fields are cleared, so they use the defaults
            - A site named after an existing site template gets that template's settings, including its site color and patterns. Any other site gets the **New Site** settings, with blank URL template and arguments
            - **Interrupt patterns** and **Error patterns** are filled in from those settings instead of being cleared
            - Uses the current defaults, so it also applies any new defaults added in later versions
        - Remove site button - Shown at the bottom right of the Site card of a custom site, below the other buttons. Built-in sites (the site templates) do not have it
            - Pressing it shows `Really delete this site and N streamers?` beside it, with **Yes, delete** and **Cancel** buttons. **Yes, delete** removes the site and all N of its streamers, and stops their recordings. Recorded files stay where they were saved
            - Choosing another site in the site list cancels the question

- General page
    - Folders card
        - Global output folder - The path to save livestream files for sites that have no output folder of their own. Press **Save** or Enter to apply it
            - The hint text shows the folder that is used while the field is blank
            - **Browse** button - Shown beside the field. Opens your system's folder dialog, which starts in the folder that is used now. Choosing a folder fills the field, and nothing is saved until you press **Save**
            - **Open** button - Shown beside the **Browse** button. Opens the folder in your file manager, and creates it if it does not exist. It opens the folder that is used while the field is blank
            - Spaces before and after the path are ignored
            - The folder cannot be blank. Saving a blank field puts the standard output folder back
    - Players card - Sets the global player commands (see [Player commands](#player-commands)). Shown under the Enable/Disable Sites card
        - Video player - The command that opens videos, as a full path or a name on your `PATH`, followed by any arguments. Blank by default, and the hint shows `System Default Player`. A note under the title says: `Allows you to specify the filepath and arguments of your video player. Example: C:\Program Files\mpv\mpv.exe --screen=1 {file}`
        - Image viewer - The command that opens images. Blank by default, and the hint shows `System Default Player`. It has its own note, with an image viewer as the example
        - **Save** - Saves both commands. Pressing Enter in either box does the same. Unavailable while there are no edits. Spaces before and after a command are ignored
    - Disk space card - Lists the drives that are tracked and lets you add more (see [Disk space](#disk-space)). Shown under the Folders card. Changes apply immediately
        - A short description is shown under the card title
        - **Show percentage** - Adds the percentage free to the header chips and to the notifications
        - **Show free** - Adds or removes the word `free` in the header chips and in the notifications
        - Low limits - Two boxes, shown as `Mark a drive low below [ ] % free or [ ] GB free`. Only digits can be typed, and the percentage is at most 100. A blank box uses the fallback shown as hint text
        - Drive rows - One row for each tracked drive, with its name, its free space out of its total size with the percentage free, and what uses it. The free space is shown in the warning color while the drive is low
            - Used by - The output folders that are on the drive, shown as **Global**, the name of a livestream site, or `Posts:` followed by the name of a Posts site
            - **Added manually** is shown for a drive you added that no output folder is on
            - **Not connected** is shown in place of the space for an added drive that is not mounted right now
        - **▲** and **▼** buttons - Shown at the right of every row. Move the drive one place up or down in the list. **▲** is unavailable on the first row and **▼** on the last. The order is used for the header chips (see [Disk space](#disk-space))
        - **Remove** button - Shown on the drives you added. The drive stops being tracked unless an output folder is still on it, and is then shown without the button
        - **Add a drive...** list - Lists the connected drives that are not tracked yet, with their free space. Choosing one adds it right away. It is not shown when there is nothing to add
        - The drives you add are saved (see [Settings](#settings))
    - Enable/Disable Sites card - Has a switch for every built-in site, in a **Livestreams** column and a **Posts** column. Shown under the Disk space card. Changes apply immediately
        - A short description is shown under the card title
        - A switch is on while the site is enabled. Every site is enabled by default, except Instagram Posts
        - Turning a switch off hides the site everywhere in the app, removes its template from the site list, and stops everything for it: nothing is checked, recorded, downloaded, scheduled or logged. A Livestreams site that is switched off stops its recordings
        - Turning a switch on brings the site back, and its streamers or accounts are checked again
        - The saved sites, streamers, accounts and library of a switched-off site are kept
        - The switches are saved in `disabled_sites.json` (see [Settings](#settings))
    - Compact view card - Has a **FULL VIEW** section and, under it, a **COMPACT VIEW** section. Changes apply immediately
        - **FULL VIEW** section - Sets when the normal view uses two columns (see [Livestreams tab](#livestreams-tab))
            - Column Width Min - The narrowest a column may be, from 300 to 1300 px in steps of 10 (default 850). The streamer rows of each site panel are split into two columns when the window is at least twice this wide, and use one column when it is narrower. It is separate from the **Column Width Min** of the **COMPACT VIEW** section
            - Reset button - Shown in the section header. Restores the width to its default
            - The value is saved when you release the slider
        - **COMPACT VIEW** section - Sets how compact view sizes its rows, how many columns it uses and how long streamer names can be (see [Compact view](#compact-view))
        - Maximum - The largest row height, from 15 to 48 px (default 31). Rows use this size while there is room
        - Minimum - The smallest row height, from 15 to 48 px (default 15). Rows never shrink below this size
        - Column Width Min - The narrowest a column may be, from 300 to 1300 px in steps of 10 (default 540). Compact view uses as many columns as fit at this width, up to three, and one column when the window is narrower than two columns
        - Name length - How many characters of a streamer name are shown before it is cut off with `…`, from 6 to 30. Hovering a shortened name shows the full name
																		   
        - Maximum and Minimum stay in order: moving one past the other moves the other one with it
        - Reset button - Shown in the header of the **COMPACT VIEW** section. Restores all four values to their defaults, and does not change the **FULL VIEW** section
        - Values are saved when you release the slider
    - Display card - Sets the scale of the whole window, so jj-dlp looks the same on small laptop screens and large monitors. Changes apply immediately
        - Automatic UI scale - Picks the scale from the size of the monitor the window opens on, measured in the pixels the system gives to programs (default on). A 1920 × 1080 monitor is 100%, and the scale follows the monitor size from 80% to 150% in steps of 5%
        - While it is on, the card shows the scale that is in use. The scale is checked each time jj-dlp starts, and the window is resized to the new scale the first time it changes
        - Scale - Shown while **Automatic UI scale** is off. Sets the scale by hand, from 70% to 200% in steps of 5% (default 100%). It is applied when you release the slider
        - The scale applies to the text, rows, buttons and the window size together, and the sizes in the **Compact view** card and the Window card are measured at the scale
        - Reset button - Shown in the card header. Turns **Automatic UI scale** on and sets the manual scale to 100%
        - On Wayland the desktop places the window, so it is not moved back to the center when the scale changes
        - The settings are saved right away
    - Updates card - Sets how jj-dlp checks for new releases (see [Updates](#updates)). Changes apply immediately
        - Check for updates automatically - Turn off to stop jj-dlp from contacting GitHub on its own (default on)
        - Include release candidates - Also offers pre-release versions such as `2.0.1-rc.1` (default off)
        - What's new button - Shown in the card header. Opens the changelog (see [Changelog](#changelog))
        - Check now button - Shown in the card header. Looks for a new release right away, even when automatic checks are off
        - The running version is shown under the toggles
    - Startup card - Delays the first checks after jj-dlp starts, so that the checks of many sites do not all run at once. Changes are saved right away and apply the next time jj-dlp starts, in `settings.json`
        - Delay checking livestreams on startup - Each livestream checker waits half of the **Check every** of its frequency, then checks at a random time in the other half (default off)
        - Delay checking posts on startup - Each Posts account waits half of the **Check every** of its frequency, then checks at a random time in the other half (default off)
        - For example, with a **Check every** of 300 seconds, the first check is not made for 150 seconds and then runs after a random 1 to 150 seconds. Later checks use the normal interval
        - With a toggle off, each first check still runs at a random time within 30 seconds of launch, so the checks do not all start at once
    - Window card - Sets whether jj-dlp remembers the window size and resets it to the default (see [Settings](#settings)). Changes apply immediately
        - Remember window size - Reopens jj-dlp at the size the window had when it was last closed (default off). Turning it on saves the current size right away
        - The size is saved when jj-dlp closes. If the app is killed, the size saved before is used
        - With the toggle off, the window opens at the standard size
        - A remembered size is never smaller than 640 × 420 px
        - Only the size is remembered, not the position, so the window always opens centered on the screen
        - A window that would not fit the screen, such as with a large display scale setting, opens smaller, leaving room for the title bar and the taskbar, and stays centered
        - Reset button - Shown in the card header. Resizes the window to the standard size right away. If **Remember window size** is on, that size is also saved
    - Checking outline card - Turns the outline of the item the checker is on on and off, for the Livestreams tab and for the Posts tab. Changes apply immediately and are saved in `gui.json`
        - Outline the streamer being checked - Outlines the streamer row that is being checked, in the normal view and in Compact view (default on) (see [Livestreams tab](#livestreams-tab))
        - Outline the account being checked on Posts - Outlines the account in the Posts sidebar that is being checked (default on) (see [Posts](#posts))
        - With a toggle off, nothing is outlined on that tab, and the fast animation tick is not started for it
    - Graphics card - Sets how the window is drawn. Changes are saved right away. Animations apply immediately; the other options apply the next time jj-dlp starts
        - Enable animations - Turns the pulsing and glowing animations on and off (default on). Changes apply immediately
            - With animations off, the glows and outlines stay on at a steady level instead of pulsing
        - Enable vsync - Draws in step with the screen refresh (default on). Turning it off can reduce freezes while the computer is busy, but may cause tearing
        - Enable antialiasing - Smooths the edges of drawn shapes (default on)
    - Log card - Sets how many messages the Log tab keeps and which words color them (see [Log tab](#log-tab)). Changes apply immediately
        - Buffer Length - How many messages the Log tab shows, from 100 to 5000 in steps of 100 (default 500)
        - Values are saved when you release the slider
        - Lowering it removes the oldest messages from the tab. The saved history in `ui.log.txt` is not changed
        - Red words, Amber words and Green words - Lists of words, separated by `|`, that color the messages of the Engine sub-tab (see [Log tab](#log-tab)). Changes apply and are saved as you type
        - Red not words, Amber not words and Green not words - Lists of words, separated by `|`, that stop a message from getting that color. The default Red not words list is `reset:`, so a message that contains `reset:` is never red
        - A message that contains any word of a list, and none of that color's not words, is colored with it. The match is not case sensitive. If a message matches more than one color, red wins over amber and amber over green. A message that a not word keeps out of one color can still get a lower one, so a message with `reset:` is amber by default
        - Empty entries are ignored, and an empty list colors nothing
        - Reset colors button - Shown in the card header. Sets the six lists back to their defaults
    - When the window is at least 1000 px wide, the Compact view, Log and Graphics cards are shown in the left column, beside the Display, Updates, Startup, Window and Checking outline cards in the right column. When it is narrower, the cards are stacked

		   
											   
																																															  
																										
																					   
																																															  
																							 
																							  
																									   
																												  
																					
											
										 
																
																													   
													  
- Edits are held as a draft until you click **Save changes**
																	  
- Command arguments
    - Split on spaces. Use double or single quotes for values containing spaces
    - Backslashes are kept literally, so Windows paths work as written. The exception is a backslash before a double quote inside double quotes, which keeps the quote as part of the value
    - The same rules apply to the arguments of a Posts site (see [Posts site settings](#posts-site-settings))
    - The command is run directly, not through a shell
    - A blank checker or recorder command uses its default (see [Site defaults](#site-defaults))
    - `{urls}` - In the checker command, replaced by every streamer URL of the site, one argument each. If it is left out, the URLs are added at the end
    - `{url}` - In the recorder command, replaced by the streamer's stream URL. If it is left out, the URL is added at the end
    - `{yt_dlp_dir}` - In the checker and recorder commands, replaced by the folder of the bundled yt-dlp executable (`bin/yt-dlp/windows`, `bin/yt-dlp/linux` or `bin/yt-dlp/macos`), for example `--plugin-dirs "{yt_dlp_dir}/yt-dlp-custom"`
    - jj-dlp adds its own `--print-to-file` options to the end of the recorder command when a recording starts, for the recording file checks (see [Recording file checks](#recording-file-checks))
    - jj-dlp also adds an `--output` option to the end of the recorder command when recording subfolders are used, and from the second part of a recording (see [Recording subfolders](#recording-subfolders) and [Split recordings](#split-recordings))
- Recorders run with the output folder as their working directory, so relative `--output` templates save there
    - If the global output folder is blank in a settings file edited by hand, and the site has no output folder, recordings are saved in the folder jj-dlp was started from
    - With recording subfolders, the subfolders are added in front of the `--output` template, so recordings are saved inside them (see [Recording subfolders](#recording-subfolders))
- The output folder is created if it does not exist
- URL template
    - Each site has a URL template, which is the stream address with `{username}` standing in for the streamer's name
    - Adding a streamer saves the full URL built from the template. Saving a changed template rewrites the saved URL of every streamer whose URL was built from the old template. A streamer added from a pasted URL that does not match the old template is left as it is

## Site defaults

- Blank fields - Most Site card fields can be left blank. A blank field uses the default shown as grey hint text in the field
    - The default is applied each time it is needed and is not saved in the site, so a default changed in a later version applies to every site that leaves the field blank
    - A value typed in the field is used instead of the default
    - **gallery-dl checker arguments** have no default. They start blank, and they are required while **Stream checker** is **gallery-dl** (see [Settings tab](#settings-tab))
    - **Site name** and **URL template** have no defaults and start blank. **Output folder** uses the global output folder when blank (see [Settings tab](#settings-tab))
    - **Video player** and **Image viewer** start blank and use the global players when blank (see [Player commands](#player-commands))
    - **Interrupt patterns** and **Error patterns** are the exception. A blank field is only possible while both switches of its row are off, and it is not replaced by a default (see [Output warnings](#output-warnings))
- Site templates only fill in the site-specific fields, so a site made from a template uses the defaults for everything else (see [Settings tab](#settings-tab))

## yt-dlp path

- A site with a blank **Path to yt-dlp executable** uses the bundled yt-dlp for your platform
    - Windows - `bin\yt-dlp\windows\yt-dlp.exe`
    - Linux - `bin/yt-dlp/linux/yt-dlp_linux`
    - Other systems - `yt-dlp`, found through your `PATH`
- A relative path is searched in this order, and the first file found is used
    - The folder containing jj-dlp
    - Up to three folders above it
    - The current working folder
- This works the same whether you start jj-dlp from its own folder or from another one
- `/` and `\` are both accepted in a relative path
- Absolute paths and plain names such as `yt-dlp` are used as written
- Linux - If the bundled yt-dlp is not executable, jj-dlp sets the executable bit and writes a message to the Log tab. The Posts tab does the same for its yt-dlp, and writes a message to the Log tab too

## gallery-dl path

- A site with a blank **Path to gallery-dl executable** uses the bundled gallery-dl for your platform
    - Windows - `bin\gallery-dl\windows\gallery-dl.exe`
    - Linux - `bin/gallery-dl/linux/gallery-dl.bin`
    - Other systems - `gallery-dl`, found through your `PATH`
- A relative path is searched, and Linux files are made executable, in the same way as for yt-dlp (see [yt-dlp path](#yt-dlp-path))
- A Site card's **Path to gallery-dl executable** is used while its **Stream checker** is **gallery-dl** (see [Twitter/X livestreams](#twitterx-livestreams)). It is separate from the path of a Posts site

## Process panel

- Recorder card
    - State - `STARTING`, `RUNNING`, `STOPPING` or `EXITED · CONFIRMING`, with a red `STALLED N×` chip added when the recording file is missing or has stopped growing
    - Uptime, the site, and the full command line, wrapped onto extra lines when it is long. The command line includes the options jj-dlp adds for the recording file checks, for recording subfolders and for recording parts
    - bootloader - Shown when yt-dlp is a PyInstaller binary, which launches a second copy of itself
    - yt-dlp - The real yt-dlp process (the deepest process with the same name as the one launched)
    - ffmpeg - Each ffmpeg child, anywhere in the tree
    - other - Each remaining live process of the recorder's tree, whatever its name, so no process that keeps a card on the Processes tab is hidden
    - Latest output line - The latest line of yt-dlp output. The collapsed card shows it as a single line, cut off at the edge of the card. The expanded card shows it in its own **Last line** panel
- Expanded card - The expanded view of a recorder card. The panels are shown in this order
    - **Output** panel - Shown once the recorder has printed at least one line (see [Output warnings](#output-warnings))
        - Shows the full output of the recorder, which is every line of its stdout and stderr, oldest first
        - Only complete lines are shown. Progress lines that are rewritten in place are not, and are only shown in the **Last line** panel
        - Keeps the newest 500 lines of each recorder, and the oldest lines are dropped. A very long line is cut off
        - Has a fixed maximum height and scrolls. It follows the newest line while you are at the bottom, and stays where it is once you scroll up, until you scroll back to the bottom
        - **Wrap** switch - Wraps long lines. With it off, long lines stay on one line and the panel also scrolls sideways. It is saved, and applies to every recorder card
        - **Copy** button - Copies the whole output to the clipboard
        - The output is removed when the recorder card is removed
    - **Last line** panel - Shown below the **Output** panel. Before any line has been printed, it is shown without the **Output** panel
    - The full command line
- A card is removed only after the launched process and every child seen in its tree have exited
- If stray children linger 20 seconds after the main process exits, they are killed
- If processes of the tree are still running 60 seconds after the main process exited, the Log tab gets one message that names them, with their process numbers and states
- If they are still running 120 seconds after the main process exited, jj-dlp stops waiting for them
    - The Log tab gets one message, the card is removed, and the recording is treated as ended, so a stream that is still live is recorded again
    - The processes that are still running stay on the list in `recorders.json` until they end, so they are stopped when jj-dlp starts again (see [Recorder cleanup](#recorder-cleanup))

## Stopping behaviour

- When a recorder is stopped (pause, remove, or quitting the app), how it is stopped depends on your platform
													  
    - Linux - `SIGINT` to the recorder's process group so ffmpeg can finish the file, then `SIGKILL` if it is still running after 20 seconds
    - Windows - `Ctrl+C` to the recorder, sent by a short helper process that jj-dlp starts, so ffmpeg can finish the file, then `taskkill /T /F` if it is still running after 20 seconds, which ends yt-dlp and ffmpeg together. If the `Ctrl+C` cannot be sent, `taskkill /T /F` is used right away
- Closing the window stops all recorders before the app exits
- If the app itself is killed, running recorders keep going until jj-dlp starts again, which stops them (see [Recorder cleanup](#recorder-cleanup))

## Updates

- Update check - Runs at launch and every 6 hours, and again whenever you change a toggle in the Updates card
    - Only a version higher than the running one is offered
    - A failed check is written to the Log tab
    - Check now writes `jj-dlp vX is up to date` to the Log tab when there is nothing newer
- Update banner - Shown above the tabs as **Update available!**, with the new version and the running version
    - `(release candidate)` is shown after the version when the release is a pre-release
    - **Update** button - Asks for confirmation before anything is changed
    - Confirmation - Shows how many recordings will be stopped, with **Install & restart** and **Cancel** buttons
    - Turning off automatic checks, or turning off release candidates while a release candidate is offered, removes the banner
- Install steps
    - The release is downloaded and checked against its SHA-256 file while recordings keep running
    - The window closes and all recorders are stopped (see [Stopping behaviour](#stopping-behaviour))
    - jj-dlp is replaced and starts again, with a new watcher (see [Watcher](#watcher))
    - The new version applies the settings resets that came with the release, if there are any (see [Settings resets](#settings-resets))
- If the download or the check fails, nothing is stopped, and the banner shows `Last attempt failed:` with the reason
- If the final install step fails, the old version starts again and the reason is written to the Log tab
- What is installed
    - Windows and Linux - The jj-dlp executable is replaced, and the `bin` folder in the release is copied over the `bin` folder next to jj-dlp. Files with the same name are overwritten, and other files are left alone
    - macOS - The jj-dlp executable and the `bin` folder from the release archive (the `yt-dlp-custom` and `gallery-dl-custom` plugin folders) are replaced. yt-dlp and gallery-dl are found through your `PATH`
- Leftover files - Windows - Files named `.jj-dlp.<random>.__selfdelete__.exe` or `.jj-dlp.<random>.__relocated__.exe` can stay in the jj-dlp folder after an update if they fail to be deleted. jj-dlp tries to delete them at every start, retrying for about a minute while they are still in use by the previous version
- Updates only install into a copy of jj-dlp extracted from a release archive
    - A copy running from a Cargo `target` folder is a development build and is never updated
    - Windows and Linux - A `bin` folder must be next to the jj-dlp executable
- Release builds - Windows (64-bit), Linux (64-bit) and macOS (Apple Silicon)
- Release candidates - A release candidate is only offered when **Include release candidates** is on. Once the final version is released, it is offered to release candidate users even with the toggle off
- `update.json` - Holds `enabled` (default `true`) and `include_rc` (default `false`). Unlike `settings.json`, `sites.json`, `streamers.json` and `state.json`, it is read again at every check, so edits made by hand are picked up without a restart

## Changelog

- What's new window - Lists the changes of every version, newest first, over a dimmed window. The changelog is built into jj-dlp, so it needs no download and works offline
- When it opens - At launch, when the running version is different from the version whose changelog was last shown. This covers updates from the banner, `jj-dlp --update` and manual installs
    - A new install does not open it
    - A version that was installed before this feature existed opens it once
    - It opens for release candidates too
- **X** button - Shown in the top right corner of the window. It, or a click outside the window, closes the window and records that this version's changelog was shown. If jj-dlp is closed without closing the window, it opens again at the next launch
- What's new button - In the Updates card in Settings. Opens the window again at any time
- `changelog_seen.json` - Holds `version`, the version whose changelog was last shown. Deleting it while the other files exist makes the window open at the next launch (see [Settings](#settings))

## Settings resets

- Settings resets - A release can set chosen settings back when jj-dlp starts for the first time in that version, so a value saved by an earlier version that is no longer right is fixed without editing files by hand
    - Applied once, at launch, before anything is checked or recorded. This is the first launch after an update (see [Updates](#updates)), whether it was installed from the GUI or with `jj-dlp --update`
    - Applies in GUI mode, `--no-gui` and `--engine-only` (see [Command-line modes](#command-line-modes)). `jj-dlp --update` does not apply them, because the new version applies them the next time it starts
    - When versions were skipped, the resets of every skipped version are applied, and each reset is applied only once
    - A new install has nothing to reset
- What can be reset
    - The global output folder
    - Any field of the Site card. A reset applies to every site, or only to one built-in site (see the Built-in sites item below)
    - Any field of a Posts site except its accounts and **Pause checking**. The name is only reset on a built-in site, to the template's name, and is left as it is when another Posts site already uses that name. A reset applies to every Posts site, or only to one built-in Posts site, and the posts library is never changed
    - The streamer settings for logging and recording subfolders. A reset applies to every streamer
    - The update settings (see [Updates](#updates))
    - The on/off switch of a built-in Livestreams or Posts site, which is set back to the site's default (see [Settings tab](#settings-tab)). A reset applies to every site, or only to one built-in site
    - The theme, the Compact view settings, the Remember window size setting and window size, the Log tab buffer length, and the Red words, Red not words and Amber words (see [Settings tab](#settings-tab))
    - Streamers and the list of sites and Posts sites are never changed by a reset, and neither are site names, except the one Posts site name above
- How a setting is reset
    - A field that can be left blank is set back to blank, so it uses the default again (see [Site defaults](#site-defaults)). Any other setting is set back to its default value
    - Checker arguments, recorder arguments, gallery-dl arguments, URL template, site color, the **Flash** switch of the **Errors** row, the **Warn** and **Flash** switches of the **Stalled** row and **Check every, while live (seconds)** are set to the settings of the site template the site was made from (see [Settings tab](#settings-tab) and the Built-in sites item below). A site that is not a built-in site is left as it is
    - For a Posts site, the checker arguments, download arguments, gallery-dl listing arguments, URL template, **Post lister**, **Use TikTok Photos scraper**, automatic download, size and time limits, backfill, **Open m3u8 instead of site**, **Fast check latest post**, **Check every**, the site name and automatic delete settings are set to the settings of the site template the Posts site was made from (see [Posts site settings](#posts-site-settings) and the Built-in sites item below). A Posts site that is not a built-in site is left as it is. **Check every** is set to the template's value for a built-in site, and to the default for any other site. Every other Posts site field is set back to its default
    - When a reset changes a URL template, the saved URL of every streamer or account built from the old template is rewritten to match, as when the template is changed in the site settings. Others are left as they are
    - A reset either replaces whatever value is saved, or only replaces a value that is still the specific old value the release names. In the second case, a value you changed to something else is left alone
    - **Quick check ended streams** is turned on for every site, whatever its value
    - A setting that already has the value it would be reset to is not changed
- Log tab - One message is written for each setting that was changed, right after the `--- session started (vX) ---` message (see [Log tab](#log-tab))
    - The message starts with where the setting is: `settings`, `site '<name>'`, `posts site '<name>'`, `streamer '<name>'`, `update.json`, `gui.json` or `disabled_sites.json`
    - It then shows the field name as it is written in the settings files, the old value and the new value (example: `site '<name>' exe_path reset: "old-path" -> ""`)
    - A site that is not a built-in site is skipped for a template-based field, with no message
    - The old values are not kept anywhere else, so the message is the only record of them
- Built-in sites - A site made from a site template, or named like one, is marked with a hidden key so a reset can find it even after it is renamed
    - At every launch, before the resets, a site with no key whose name matches a site template (ignoring case and spaces around the name) gets that template's key. A site named **TikTok** is therefore always a built-in site
    - The key is kept when the site is renamed or edited. A site renamed to a template's name gets the key when it is saved, or at the next launch
    - A message `site '<name>' site_key set: <key>` is written to the Log tab for each site that gets a key
    - A site that is not named like a template has no key and is never changed by a reset that is limited to one built-in site
    - The key is saved as `site_key` in `sites.json` and `posts.json`. A file saved by an earlier version has none, and gets it at the next launch
- If a file cannot be saved, a message `config reset: cannot save <file>` with the reason is written to the Log tab, and the resets are tried again at the next launch
- `config_rev.json` - Holds the number of the last settings resets that were applied (see [Settings](#settings))

## Single instance

- Only one jj-dlp can run at a time for each settings folder, so two copies never record the same streamers or write the same settings files
    - Copies that use different settings folders can run together (see [Command-line modes](#command-line-modes))
    - Applies to GUI mode, `--no-gui` and `--engine-only`, which also block each other
    - `--update` does not take part in this check (see [Command-line modes](#command-line-modes))
- Starting a second copy - The second copy shows `jj-dlp is already running.` and exits, and the first copy keeps running
    - Windows, GUI mode - Shown in a message box
    - Other cases - Printed to the terminal, and the exit code is 1
- Watcher - The watcher takes its own lock, so a second copy is stopped by the watcher before it starts anything (see [Watcher](#watcher))
    - The app that the watcher starts keeps the lock described here, and waits up to 15 seconds for it when it is started again, so a crash that has just happened does not show `jj-dlp is already running.`
    - When the app finds another copy already running, it exits with a code that tells the watcher not to start it again
- After an update - The new version waits up to 15 seconds for the old one to exit, so it does not show `jj-dlp is already running.` while the old copy is still closing (see [Updates](#updates))
- The lock is released when jj-dlp exits, including when it is killed or crashes, so nothing needs to be cleaned up by hand
- `instance.lock` - The small file used for the lock, in the config folder (see [Settings](#settings)). It can be deleted when jj-dlp is not running
- `watcher.lock` - The small file the watcher uses for its own lock, in the config folder. It can be deleted when jj-dlp is not running
- If the lock file cannot be opened, jj-dlp starts anyway

## Watcher

- Watcher - Starts jj-dlp as a separate process and starts it again if it exits unexpectedly, so recording carries on after a crash without anyone opening the app
    - Used by GUI mode, `--no-gui` and `--engine-only`. `--update` and `--help` do not use it (see [Command-line modes](#command-line-modes))
    - Two jj-dlp processes are shown while it runs, such as in the Task Manager. The small one is the watcher, which only watches, and the one that uses more memory is the app. The window, the settings and the recorders all belong to the app
    - Every option jj-dlp is started with is passed on to the app, including `--config-dir=<path>`
    - `--no-watcher` runs the app on its own, without a watcher (see [Command-line modes](#command-line-modes))
- When the app is started again - Whenever it ends in any way other than the ones listed below
    - A crash, a panic and the process being killed are all started again, including **End task** on the app's own entry in the Task Manager
    - The window failing to open, or ending with an error, is started again too, and the reason is written to `crash.log`
    - Not started again - The app closing normally, such as closing the window or pressing Ctrl+C with `--no-gui`, and the app finding another copy already running (see [Single instance](#single-instance))
        - On Linux and macOS, an app that is ended with an interrupt, terminate or hangup signal is not started again either
        - The watcher exits too
    - Ending the app and the watcher together, such as **End task** on the whole jj-dlp entry of the Apps list in the Task Manager, stops everything, because nothing is left to start the app again
- Delay - The watcher waits a short time before starting the app again. The wait doubles each time the app ends soon after starting, up to a limit, and starts over once the app has run for a couple of minutes
    - The watcher never gives up
    - Stopping the watcher during the wait stops it without starting the app
- Stopping - Ctrl+C, and a terminate or hangup signal on Linux and macOS, are passed on to the app, which stops its recorders and exits (see [Stopping behaviour](#stopping-behaviour))
    - The watcher waits up to a minute for the app to exit, and then ends it
    - Closing the window stops the recorders and exits, and the watcher exits with it
- If the watcher ends - The app checks every few seconds that its watcher is still running. When it is not, the app stops the recorders it started, writes a line to `crash.log` and exits (see [Recorder cleanup](#recorder-cleanup))
    - Ending the watcher on its own therefore never leaves an app running that nothing is watching
- Single copy - One watcher runs for each settings folder, so a second copy shows `jj-dlp is already running.` and exits (see [Single instance](#single-instance))
- After an update - The app starts the new version and exits, which also ends the old watcher. The new version starts with its own watcher (see [Updates](#updates))
- Crash log - Each time the app exits, the watcher adds a line to `crash.log` with the time, how it ended and how long it ran (see [Crash log](#crash-log))
    - Started again - `Watcher: jj-dlp exited unexpectedly (exit code 101 / 0x00000065 after 86400s); restarting in 2s.` The exit code is shown in decimal and in hex. On Linux and macOS a signal number is shown in place of the exit code
    - Not started again - `Watcher: jj-dlp exited (exit code 0 / 0x00000000 after 600s); not restarting.`
    - A panic, if there was one, is written by the app before its exit line
- Log tab - A started again app writes the message of an unclean previous session, followed by `Restarted automatically by the watcher after jj-dlp exited unexpectedly (<how it ended>).` The first start, and the start after an update, do not write the second message (see [Log tab](#log-tab))
- Not covered
    - An app that has frozen but not exited is not started again
    - A recording that was running when the app crashed is cut off. Once the app is back, a streamer that is still live is recorded again, as a new part while auto-suffix is on (see [Auto-suffix](#auto-suffix))

### Recorder cleanup

- Recorder cleanup - Stops recorder processes that a crash left running, so a started again jj-dlp does not record the same stream twice
    - Works in GUI mode, `--no-gui` and `--engine-only`, with or without the watcher, so it also applies when jj-dlp is started by hand after a crash
    - Nothing is left to clean up after a normal exit, because the recorders are stopped first (see [Stopping behaviour](#stopping-behaviour))
- Tracking - While recorders run, the processes of every recorder, including its yt-dlp and ffmpeg processes, are written to `recorders.json` in the settings folder (see [Settings](#settings))
    - The list is updated as processes start and stop, and is emptied when the last recorder has stopped
    - A recorder that crashed less than about a second after starting may not be on the list yet
    - The processes of a recorder that jj-dlp stopped waiting for stay on the list for as long as they run (see [Process panel](#process-panel-1))
- At launch - Before anything is checked or recorded, every process on the list that is still running is stopped
    - A process is only stopped when it is still the same process that was listed, so an unrelated program that has been given the same process number is never stopped
    - On Linux and macOS, the whole process group of a recorder is stopped
- Log tab - `Stopped N recorder process(es) left running by the previous session.` is written to the Log tab and to `crash.log`, only when something was stopped (see [Log tab](#log-tab))

## Config problems

- Config problems - Protect your settings when a settings file cannot be loaded, so a typo in a file edited by hand does not wipe your sites and streamers
    - Checked at launch. The files are `settings.json`, `sites.json`, `streamers.json` and `state.json`, and for the Posts tab `posts.json` and `posts_library.json` (see [Settings](#settings))
    - A file that is missing while the others exist, or that is not valid, is a problem. The first launch, when none of the files exist, is not
- What happens
    - A copy of each existing file is saved next to it with `.bad` added to its name (example: `sites.json.bad`). An earlier `.bad` copy is replaced
    - jj-dlp starts with no sites and no streamers, and does not save anything, so the broken files are not overwritten
    - Edits made while saving is paused are not saved, and a message is written to the Log tab each time a save is refused
    - The settings files and the Posts files are handled separately, so one group can be broken while the other loads
- Banner - Shown above the tabs with the reason and two buttons, and it pulses
    - **Open config folder** - Opens the config folder (see [Settings](#settings))
    - **Start fresh** - Lets jj-dlp save again, replacing the broken files with what is shown now. The `.bad` copies are kept, and one message is written to the Log tab (see [Log tab](#log-tab))
    - The banner stays until you press **Start fresh** or restart jj-dlp with the files fixed. A reload while the app is running does not clear it
- Fixing it by hand - Correct the file, or copy its `.bad` copy back over it, and restart jj-dlp
- `gui.json` - An invalid file is kept as `gui.json.bad`, and jj-dlp carries on without its saved window, theme and Compact view values until a setting is saved again. It does not show the banner or pause saving
- `--no-gui` - Also keeps the `.bad` copies and does not save over the broken files, but has no window to show the banner

## Web UI

- Web UI - A page served by jj-dlp, for watching and managing streamers from a phone or another PC. It is off by default and is set up on the **Web UI** page of the Settings tab (see [Settings tab](#settings-tab))
    - Works in GUI mode and in `--no-gui` mode. `--engine-only` has no web UI (see [Command-line modes](#command-line-modes))
    - It needs a username and a password. Until both are set, turning it on shows **On, waiting for a username and password** and no server runs
- Address - `http://<address of this PC>:<port>`, with port 8766 unless it is changed
    - The server listens on every network connection of the PC, so a phone on the same Wi-Fi can open it. The Web UI page of the Settings tab shows the address, and the Log tab or the terminal shows `Web UI running at <address>` each time the server starts
    - Windows can ask whether to allow jj-dlp through the firewall the first time. Allow it on private networks only
    - The page is plain HTTP, so the password and the login cookie are not encrypted. Use it on your local network only, and do not forward its port from the router
- Signing in - The browser asks for the username and password
    - The password is saved as a salted PBKDF2-SHA256 hash in `settings.json`, never as the password itself
    - After the first sign in a login cookie keeps the browser signed in for 30 days after its last use. The logins are kept in `web_next_sessions.json`, so they survive a restart of jj-dlp
    - Changing the username or the password signs every browser out
- Livestreams page - The second page button, after **Posts**. It shows the streamers of the Livestreams tab and refreshes at the poll interval set on the Settings page of the web page
    - Add row - A site list, a username box and an **Add** button at the top. The list holds the sites that have a URL template (see [Livestreams tab](#livestreams-tab)). A name that is already in the list is refused
        - Names can only hold letters, digits and `_ - . @`, so a name cannot change the rest of the stream address
    - Summary - How many streamers are live, how many are recording and how many there are in total. **Clear warnings** is shown beside it only while a warning chip is showing, and hides every chip and keeps the counts, as in the app (see [Output warnings](#output-warnings))
    - Problems - A site whose last check failed is shown at the top with the reason (see [Problems](#problems))
    - **Live** panel - The streamers that are live, the most recently live first, above the site panels. It is not shown while no streamer is live (see [Sorting](#sorting))
    - Site panels - One panel for each site that has a streamer that is not live, in the order set in the app, with the site name in the site color, `LOGGING` and `PAUSED` chips and the time to the next check, which reads `checking…`, `paused` or `waiting for first check` when there is no time to show
        - **▲** and **▼** - Move the site up or down, as in the app (see [Livestreams tab](#livestreams-tab))
    - Streamer row - The dot, the name, the resolution, the `live for` time, the skip message, the stream URL with the `last live` time, the status chips, the **Record** switch, the check interval button and the **Remove** button
        - Chips - `RECORDING`, `STALLED N×`, `LIVE`, `OFFLINE`, `PAUSED`, `SCHEDULED`, `RESTARTED N×`, `INTERRUPT N×`, `ERROR N×` and `LOGGING`, shown in the same cases as in the app. Clicking a chip does nothing on this page (see [Livestreams tab](#livestreams-tab))
        - Row border - Red while `STALLED N×` is shown, amber while `RESTARTED N×`, `INTERRUPT N×` or `ERROR N×` is shown
        - **Record** - Switches the streamer on or off, in the same way as the switch in the app
        - Check interval button - Shows the interval of the streamer's check frequency, with an amber outline while the streamer's check group is waiting for its website's turn. Opens the **Check frequency** popup with the five frequencies and their intervals, which sets the frequency at once, and a **Pause checking** or **Resume checking** button (see [Recording Priority](#recording-priority))
        - **Remove** - Asks **Remove <name>?** to confirm, then deletes the streamer from the list
        - A setup problem that blocks the streamer's recording is shown under the row
    - Every action made on the page is added to the log as `[WebUI <address of the browser>] <what was done>`
- Page order - **Posts**, **Livestreams**, **Files**, **Log** and **Settings**. The web page opens on **Posts**, showing **Feed** with the **Unviewed** list
- Bottom bar - On a phone, the bar with the page buttons stays at the bottom of the screen while the page above it scrolls. It is hidden while a text box is being typed in
- Feed and Accounts - The top bar of the Posts page and the Accounts page holds a **Feed** button and an **Accounts** button, which share the width of the page below them, with the page that is showing highlighted. The bottom bar and the sidebar have no **Accounts** button, and **Posts** stays highlighted there while Accounts is showing
    - Opening the Posts tab - Coming to **Posts** from another page always shows **Feed** with the **Unviewed** list
    - Back to top - On Feed and Accounts, an up arrow at the bottom right jumps to the top of the page. It is hidden while the page is at the top
    - Feed - The post library, with no account list. A post card has no **Page** button, except on the **Dismissed** filter
        - Account name - Tapping the username on a post card adds that account to the current filter: the list shows only that account's posts, the section and the search stay as they are, and a **Filtered: @<username>** button that removes the account filter is shown. The page also goes to the top
        - Site name - Tapping the site's name on a post card opens the account's profile page in the browser
        - **Mark all viewed** - A button with a double checkmark, to the right of the **Newest** or **Oldest** button, shown on the **Unviewed** list while it has posts. The first tap changes it to the checkmark and **Mark all viewed?**, and a second tap marks every post in the list as viewed, after the account and the search have been applied. Tapping anywhere else, or waiting 4 seconds, changes it back, and a tap elsewhere still does what it normally does. Scrolling does not change it back
        - **Delete** - Shown on the card of a downloaded post, without a popup. The first tap changes the button to **Delete?** with a solid red color, and a second tap within 4 seconds deletes the post's file, as **Delete** does in the app. Tapping elsewhere, or waiting, changes it back (see [Posts](#posts))
        - Instant update - A card changes as soon as **✕** or **Delete?** is tapped, without waiting for the PC running jj-dlp. A dismissed or deleted post disappears. If the request fails, the card comes back at once, and if the change has not happened after about 15 seconds, the card shows the post as it is
        - Empty Feed - While no account has been added, the page says `No accounts added yet` and `Add an account from the Accounts tab to start monitoring for new posts.`. With accounts added, only the first line is shown, and it says why the list is empty
    - Accounts - The account list, **Expand all**, **Collapse all**, **Pause all** and **Add Account**. Tap anywhere on a site's row to hide or show its accounts; a minus sign marks an expanded site and a plus sign a collapsed one. Sites start expanded, and the choice is kept while the browser tab stays open. A collapsed site shows a warning icon before its name while the last check of one of its accounts has failed. Choosing an account shows its posts on Feed
        - Search - The box above **All accounts** narrows the list to the accounts whose name contains the text, the accounts with a post in the chosen section whose caption contains it, and the selected account. Matching sites are shown open. Choosing an account that is listed only because of a caption keeps the text in Feed's search box; otherwise Feed's box starts empty. The box on Accounts is emptied when you leave the page
- Posts viewer - Tapping a post card on the Posts page opens a full-screen feed
    - Full-screen feed - Starts on the post that was tapped and holds the posts of the list as it was when the card was tapped, in the same order, so the order does not change while posts are opened
        - Tap left or right - A tap on the left side of the screen goes to the previous post, and a tap on the right side goes to the next one. Arrow Left and Arrow Right, and the arrow buttons shown on a wide screen, move between posts too. A tap on the right side of the last post closes the feed, whether **Auto-advance** is on or off
        - Swipe down - Closes the feed and goes back to the Posts page, scrolled to the post that was showing. The back arrow at the top left of a wide screen and Esc do the same
        - Account name - Tapping `@<username>` in the caption line closes the feed, adds that account to the current filter and goes to the top of the Posts page
        - Site name - Tapping the site's name in the caption line opens the account's profile page in the browser, and the feed stays open
        - Top progress bar - One segment for each post, filled as the posts are passed, with the current one filling as its video plays. With more than 100 posts, it shows 90 segments at a time, and the last of them is long to show that more posts follow. When the post of the long segment is done, the bar starts again from the first segment with the next posts. The final set of posts has one segment each and no long segment
        - Video - Plays when it becomes the post that is showing. It repeats while **Auto-advance** is off. Tapping the middle of the screen pauses or plays it
        - Auto-advance - Off by default. While on, the next post is shown when a video ends, or after 5 seconds on a photo or on a post that is not saved, and the feed closes after the last post. The choice is remembered in the browser
        - 2x and 0.5x speed - Touching and holding the right side of a video for about a third of a second switches between normal and 2x speed, and the left side between normal and 0.5x speed. A small label shows the speed for a second. The speed stays until it is switched again, also on the next posts, and goes back to normal when the feed is closed
        - Pinch to zoom - Works on a video, playing or paused, on a touch screen only
            - Small pinch out - Hides everything except the progress line (clear display), without zooming
            - Larger pinch out - Zooms the video from where the fingers are, up to 5x, and the zoom stays after the fingers are lifted. The display stays clear while zoomed
            - Pinch in - While zoomed, zooms out part of the way and the display stays clear. Zooming out all the way to normal size shows the display again. In clear display without zoom, a small pinch in shows it again. A tap does not
            - Dragging - While zoomed, one finger moves the video around. Tapping to change posts, swiping down to close and the speed hold are off until the zoom is back to normal. A tap pauses or plays
            - The next post - Shows the display again at normal size
        - Progress line - A thin line at the bottom of a video shows how far it has played, with its full length from the start. Touching and dragging it seeks, with the time shown above it while it is dragged. A photo has no line
        - **⋯** menu - The button at the top right of a video opens a menu with the kind of media at the top, such as `HEVC · 10-bit · 4:2:0 · AAC · MP4`, then **Mute**, **Auto-advance** and the playback methods. A check mark shows whether the sound is muted and whether Auto-advance is on, which both apply to every post, and which playback method is in use. A photo has no menu
            - Media type - The video codec, the bit depth, the chroma subsampling such as 4:2:0 or 4:4:4, the audio codec, the container, and `Live` while the file is still being written. Files with all of these the same share one playback method
            - **Direct** - Plays the file as it is. This is the default for 8-bit 4:2:0 H.264 with AAC or MP3 audio in an MP4, for 8 or 10-bit 4:2:0 HEVC with AAC or MP3 audio in an MP4, and for 8-bit 4:2:0 VP9 with Opus, Vorbis, AAC or MP3 audio in a WebM, MKV or MP4
            - **HLS Copy** - Plays a stream that ffmpeg makes on the PC running jj-dlp without re-encoding the video. This is the default for a recording that is still being written, an MPEG-TS recording, and H.264, HEVC or VP9 video that Direct does not cover, such as one with AC-3 audio. HEVC is tagged `hvc1` so Safari plays it. It is greyed out for video that cannot be copied
            - **HLS Encode** - Plays a stream that ffmpeg re-encodes to H.264 and AAC. This is the default for AV1, 10-bit H.264, 4:4:4 video, and other video no browser plays reliably. It uses more of the processor of the PC running jj-dlp
            - Remembered choice - Choosing a method is remembered in the browser for that media type only, also after the page is closed. Other media types keep their own method. For example, if HEVC with AAC in an MP4 does not play in Firefox without a GPU that decodes HEVC, choosing **HLS Copy** or **HLS Encode** makes every video of that type play as a stream, while H.264 videos keep playing directly
            - Streams - `Preparing stream…` is shown while one starts. Only the post that is showing is streamed, and its stream is stopped when you move on. The limits of the Files page apply (see the Files page below)
        - Photo - Shown whole, to fit the screen
        - Caption line - At the bottom left, `@<username>`, then the site and how long ago the post was made, such as `5m ago`, separated by dots. A TikTok video whose saved file is high quality has `HQ` after the time, in the theme's live color (green in most themes). The same photo icon as on the Feed page is shown to the right of the username while the post is a photo
        - Opened - A downloaded post is dimmed when it becomes the post that is showing, and stays in the **Unviewed** list until the list is switched to **Viewed**, **Starred** or **Failed**, or the Posts page is left for another page. Then every opened post is moved to the viewed posts. The dimming is shared with the app (see [Posts](#posts))
            - Only applies while **Mark a post viewed when it is opened** is on for the site
            - A post that is `Queued`, `Downloading`, `Not saved` or `Failed` is not marked opened while it is showing. A post that finishes downloading while it is showing is marked opened then
        - Star button - At the bottom right, stars or unstars the post that is showing, without affecting playback
        - **Save** button - Shown above the star button for a post that is `Not saved` or `Failed`, and downloads it
        - A post that is not downloaded shows its preview, its state, its error if it has one, and its caption instead of a video or a photo
- Files page - Lists the video and audio recordings in every site's output folder, grouped by site and then by streamer, with the files of each group sorted by name. The size of each file is shown at the right of its name
    - Groups - A **Site** header and a **Streamer** header under it, each with its file count. Every header starts collapsed, and tapping a header expands or collapses it. **Expand all** and **Collapse all** above the list open or close every header at once, and the choice is kept while the browser tab stays open. Files whose site or streamer is not known are in **Other**, listed last. The sorting and the streamer and site of each file are the same as on the Files tab of the app (see [Files tab](#files-tab))
    - Post files - Files of downloaded posts are not listed, as with **Hide posts** on the Files tab
    - File menu - Tapping a file opens a menu titled **File Options**, with the name of the file under the title and the buttons **Play**, **Fixup**, **Delete** and **Close**. Tapping outside the menu also closes it
    - **Play** - Opens the file in the browser's player and starts it from the beginning. **✕** closes it. The player has the browser's own controls and full-screen button, and a thin progress line with the time below the video. The progress line shows the full length of the file from the start, and dragging it seeks. In full screen the browser's own bar shows as well, and may grow while a stream is being made
    - 2x speed - Touching and holding the right side of the video, above the browser's own controls, for about a third of a second switches between normal and 2x speed, and a small `2x` or `1x` label shows for a second. The speed stays until it is switched again, and a tap on that side still pauses or plays. It works for streams too, but not in the iPhone's full screen player
    - How a file is played - The player has the same **⋯** menu at the top right as the Posts viewer, with the same media type, **Mute**, **Direct**, **HLS Copy** and **HLS Encode**, the same defaults and the same remembered choice. A file that is still being written, and every file Direct does not cover, such as an MPEG-TS recording made with `--fixup never` whatever its extension, is played as a stream that ffmpeg makes on the PC running jj-dlp
        - ffmpeg and ffprobe - Both must be in the PATH of the PC running jj-dlp. ffprobe reads the format and codecs of the file first
        - HLS Copy and HLS Encode - HLS Copy keeps the video as it is: H.264 goes into MPEG-TS segments, and HEVC, VP9 and AV1 into fragmented MP4 segments. HLS Encode re-encodes the video to H.264 with the `ultrafast` preset. In both, AAC and MP3 audio are copied, Opus audio is copied into fragmented MP4, and any other audio is re-encoded to AAC. Re-encoding uses more of the PC's processor, so it runs at a lower priority, and only one re-encoded stream can be open at a time
        - A finished file - Starts at once, and the progress line has its full length, read with ffprobe, from the first moment. A copied file is packaged while it plays, which takes seconds. Dragging the line to a part that is not packaged yet jumps there as soon as it is. A re-encoded file is seekable everywhere: when a part far ahead of what has been encoded is asked for, ffmpeg restarts there
        - A recording that is still being written - A file counts as still being written when it was modified in the last 30 seconds and its size is still growing, which is checked for 2 seconds when the player opens. It plays from its start. The progress line starts at the length recorded when the player opened and grows with the recording. The stream ends about 30 seconds after the recording stops growing
        - Limits - At most 3 streams are open at a time. A stream that is not asked for is closed after 45 seconds, and **✕** closes it at once. Its temporary files are in a `jj-dlp-hls` folder in the PC's temporary folder, hold a copy of the file the size of the recording, and are deleted when the stream closes and when jj-dlp starts or quits
    - **Fixup** - Runs Fixup on the file with **Delete original when finished** and **Convert to MP4 (no re-encode)** both on, as the defaults of the Fixup panel on the Files tab. The first tap changes the button to **Tap again to Fixup**, and a second tap within 4 seconds starts it. Only one Fixup runs at a time
    - Fixup status - A status line above the list shows the running job and, for 2 minutes, the result. **Cancel** on the status line stops the running Fixup and keeps the original, until it starts its final steps, after which it can no longer be cancelled, as on the Files tab. The list refreshes by itself while a Fixup runs, and the fixed file replaces the original in it. Starting, cancelling and finishing a Fixup are added to the log as `[WebUI <address of the browser>] <what was done>`. ffmpeg must be in the PATH of the PC running jj-dlp
    - **Refresh** - Reads the folders again. The list is read when the page opens, and does not refresh by itself except while a Fixup runs
    - **Delete** - Sends the file to the recycle bin, without a popup. The first tap changes the button to **Delete?** with a solid red color, and a second tap within 4 seconds deletes the file. Tapping **Fixup** or closing the menu cancels it. It is not available while the file has a Fixup running. The folder the file was in is left as it is, and the file is not deleted permanently. A file that is still being recorded may be refused by the system, and then the reason is shown above the list. The deletion is added to the log as `[WebUI <address of the browser>] Moved to recycle bin: <file name>`
    - Changes - The page cannot move or trim files. Only Fixup and **Delete** change files
- Every action made on the Posts page is added to the log as `[WebUI <address of the browser>] <what was done>`. An action on a single post ends with the post's file name (example: `[WebUI 192.168.1.57] Starred post: clip.mp4`), or with `@<username> (<post id>)` when the post has no file (example: `[WebUI 192.168.1.53] Dismissed post: @skye.binxy (1234567891234)`)
    - Marking a post opened or viewed is not added to the log
- Changing the port, the username or the password restarts the server at once. Switching it off closes the port
- A request from another site's page is refused, and a request body over 64 KB is refused
- Settings - `web_gui`, `web_gui_port`, `web_gui_user` and `web_gui_pass` in `settings.json`. `web_gui_pass` holds the hash, so set the password from the Web UI page and not by hand (see [Settings](#settings))

## Rates

- The **Rates** page of the Settings tab (see [Settings tab](#settings-tab)). It shows how many requests each check sends, so a wrong option does not quietly send many times more requests than intended
- One row for each check of a site that has enabled streamers or accounts. The table has these columns
    - **Site** - The site's name
    - **Type** - **Livestreams** or **Posts**
    - **Check** - **Normal check**, **Quick check**, **Full listing** or **Fast listing**
        - **Normal check** - The regular livestream check of a Livestreams site, or the listing of a Posts site that is listed by yt-dlp
        - **Quick check** - The check made again shortly after a recording ends (see [Quick check](#quick-check)). Shown once the site has quick check turned on, or after one has run
        - **Full listing** - The full listing of a Posts site that is listed by gallery-dl
        - **Fast listing** - The fast check of a Posts site that is listed by gallery-dl, shown while **Fast check latest post** is on (see [Post lister](#post-lister))
    - **Checker/Lister** - **yt-dlp** or **gallery-dl**, the program that made the check. A Livestreams site with **Stream checker** set to **gallery-dl** has one row for each program, because gallery-dl lists the posts and yt-dlp checks the links found (see [Twitter/X livestreams](#twitterx-livestreams))
    - **Requests (last)** - The requests per streamer or account in the last run of the check
    - **Per hour** - The requests of every run of the check in the last hour, for all of its streamers or accounts
- A cell shows `-` until the check has run and made at least one counted request
- How requests are counted
    - The checker arguments of the built-in sites start with `--verbose`, and the yt-dlp ones also with `--print-traffic`. jj-dlp counts the request lines in that output. Instagram's page script requests are not counted, because gallery-dl reads them only about once a day
    - A settings reset sets the checker arguments of the built-in sites to the template values once, in the first launch of this version, which adds these options. Edits made to those arguments before are replaced, and custom sites are not changed (see [Settings resets](#settings-resets))
    - A custom site, or a built-in site whose arguments were edited, needs `--verbose` in its gallery-dl arguments and `--verbose --print-traffic` in its yt-dlp arguments, or its requests are not counted
    - The full output is written to the log files, so with logging turned on they hold the verbose lines, which can show URLs, session tokens and, with `--print-traffic`, cookies and stream tokens. The rest of jj-dlp does not see the verbose lines
    - Downloads and the lookup of one post's details are not counted
- The counts are kept between launches in `rates.json` (see [Settings](#settings))
- A run that failed to start, timed out or printed no request lines is not recorded
- The web UI has no Rates page

## Command-line modes

- `jj-dlp` - Runs the app in GUI mode
- Only one jj-dlp can run at a time. A second `jj-dlp`, `--no-gui` or `--engine-only` exits right away (see [Single instance](#single-instance))
- `jj-dlp --no-gui` - Runs the app without a window. Log messages are printed to the terminal
    - The web UI runs too when it is turned on in `settings.json`, with `web_gui` set to `true` and a username and password already saved from the GUI (see [Web UI](#web-ui))
    - Posts are checked and downloaded too, in the same way as in GUI mode (see [Posts](#posts))
- `jj-dlp --engine-only` - Runs only the basic recording engine, without the settings layer or a window. Log messages are printed to the terminal
    - The web UI is not available
    - Posts are not checked or downloaded
    - Every enabled streamer is recorded as soon as they are seen live. Behavior that the settings layer decides, such as the intro delay, schedules, splitting and suffixes, does not apply (see [Intro delay](#intro-delay), [Schedule](#schedule) and [Split recordings](#split-recordings))
- `jj-dlp --config-dir=<path>` - Keeps the settings in `<path>` instead of the OS config folder, so more than one jj-dlp can run at the same time, each with its own settings (see [Settings](#settings))
    - Can be combined with `--no-gui`, `--engine-only` and `--update`
    - Everything that is kept in the settings folder is kept in `<path>`, including the lock that stops a second copy, so copies with different folders do not block each other (see [Single instance](#single-instance))
    - A relative path starts from the folder jj-dlp was started from. The folder is created when it is needed
    - After an update, jj-dlp starts again with the same option (see [Updates](#updates))
    - Each copy has its own global output folder, so set a different one in each copy if the recordings should be kept apart
- `jj-dlp --perf` - Writes timing information to `perf.log` in the settings folder
    - Lists operations in the engine, the window and the file writer that took long, and how many messages the window handled in each few seconds
    - A `gui stalled` line is added whenever the window did not respond for about a second and a half or more, with how long it was and how much processor time the window's thread used during it
    - A `gui stall in progress` line is added every few seconds while the window is unresponsive, showing what the window was doing, how many updates and redraws happened since the last tick, and a summary of what the window was showing
    - The `gui stall in progress` line is repeated every second and also says whether the window is in a move/resize or menu loop and when the engine stream last received and delivered events
    - On Windows, a `gui stall stack` line follows it, listing the functions or files the window's thread was waiting in (function names need the `.pdb` file next to the program)
    - An `executor lag` line is added when background tasks of the window wake up late, and an `engine_stream send blocked` line when the window stops taking messages from the engine
    - Slow updates and redraws are labelled by message kind or tab, and redraws are counted along with updates
    - Can be combined with `--config-dir`, `--no-gui` and `--engine-only`
    - After an update, jj-dlp starts again with the same option (see [Updates](#updates))
- `jj-dlp --experimental` - Reserved for features that are still hidden from the main window. Nothing is hidden behind it at the moment, so it changes nothing
    - Can be combined with `--config-dir`, `--perf`, `--no-gui` and `--engine-only`
    - After an update, jj-dlp starts again with the same option (see [Updates](#updates))
- `jj-dlp --backend=<name>` - Chooses how the window is drawn. The names are `dx12`, `vulkan`, `gl` and `software`, where `software` draws on the processor instead of the graphics card
    - Try another name when the window freezes or stutters, for example when it is minimized
    - A name that is not in the list prints the options and exits
    - Only the GUI mode has a window, so the other modes ignore it
    - Can be combined with `--config-dir` and `--perf`
- `jj-dlp --no-watcher` - Runs the app on its own, without the watcher that starts it again after a crash (see [Watcher](#watcher))
    - Only GUI mode, `--no-gui` and `--engine-only` use the watcher, so the other modes ignore it
    - A crash is then not followed by a new start, but recorders left running are still stopped the next time jj-dlp starts (see [Recorder cleanup](#recorder-cleanup))
    - Can be combined with `--config-dir`, `--perf`, `--backend`, `--no-gui` and `--engine-only`
- `jj-dlp --update` - Installs the latest release and exits, without opening a window or restarting
    - Add `--rc` to include release candidates for that run
    - Refuses to run while another jj-dlp is running. Close it first
    - Works even when automatic update checks are turned off
    - Settings resets that come with the release are applied the next time jj-dlp starts (see [Settings resets](#settings-resets))
- Both headless modes read the settings files at launch and record every enabled streamer (see [Settings](#settings))
    - `--no-gui` applies the intro delay and schedules, and `--engine-only` does not (see [Intro delay](#intro-delay) and [Schedule](#schedule))
- `--no-gui` checks for updates at launch and every 6 hours, and prints `Update available: vX. Run jj-dlp --update to install it.` It never installs an update by itself
- `--engine-only` does not check for updates
- Press Ctrl+C to stop all recorders and exit (see [Stopping behaviour](#stopping-behaviour))
- `jj-dlp --help` lists the options

## Settings

- Settings are saved automatically in the OS config folder, split across `settings.json`, `sites.json`, `streamers.json` and `state.json`
    - The Posts files, `live.json` and the log files are written in the background, so a change reaches the disk a moment after it is made. Anything still waiting is written when jj-dlp exits. A file that cannot be written is reported in the Log tab (see [Log tab](#log-tab))
    - Linux - `~/.config/jj-dlp/`
    - Windows - `%APPDATA%\jj-dlp\config\`
- `--config-dir=<path>` - Uses `<path>` in place of the OS config folder (see [Command-line modes](#command-line-modes))
- Open settings folder button - On the Settings tab, at the far right of the sub-tab row and shown on every sub-tab, opens the config folder
- Files in the config folder
    - `settings.json` - Holds the global output folder, the recording limit, the global notification settings, the global video and image player commands, the **Start with logging enabled for newly added accounts** setting and the web UI settings (see [Web UI](#web-ui))
    - `sites.json` - Holds the sites, including each site's **Stream ended after (minutes)** setting, restart warning settings, command output setting, interrupt and error warning switches, flash switches, interrupt and error patterns, site color, recording subfolder layout, recording file check times, split settings, upgrade quality setting, restart stalled recordings setting, quick check settings, live check interval, video and image player commands and notification settings. A field left blank is saved blank, and its default is applied when it is needed. Each site also has a `site_key` (see [Settings resets](#settings-resets))
    - `streamers.json` - Holds the streamers, including each streamer's log, subfolder, notification, split, auto-suffix, upgrade quality, quick check, check frequency, recorder arguments, intro delay, schedule and always record options, and the time each schedule last switched the streamer on and off. The order of the streamers in the file is the priority order (see [Recording Priority](#recording-priority))
    - `state.json` - Holds the number used for the next site or streamer you add
    - `gui.json` - Holds the theme, the Compact view settings, the Full view column width, the UI scale settings, the **Live first** setting, the **Group by site** setting, the sort option and the sort direction, the remembered window size, the Log tab buffer length, the Log tab color word lists, the **Wrap** setting of the Processes tab output, the **Wrap** setting of the Output sub-tab of the Log tab, the Graphics card settings, the Files tab settings, the **Newest first** and card size settings of the Posts page, and the drives added to the Disk space card, their order and the Disk space display settings
    - `file_owners.json` - Holds the streamer and the site that each recorded file came from, used to group the files on the Files tab (see [Files tab](#files-tab))
    - `disabled_sites.json` - Lists every built-in Livestreams site under `livestreams` and every built-in Posts site under `posts`, each set to `true` (switched off) or `false` (on). The app creates it at the first launch, with every site on except Instagram Posts, and saves it when a switch of the Enable/Disable Sites card is changed (see [Settings tab](#settings-tab)). A switched-off site is hidden everywhere in the app, its template is not in the site list, and nothing is checked, recorded, downloaded, scheduled or logged for it. Its saved sites, streamers, accounts and library are kept. A site missing from the file uses its default, and a file that cannot be read is ignored and left as it is. A settings reset can set a site's switch back to its default (see [Settings resets](#settings-resets))
    - `posts.json` - Holds the Posts sites, with their settings, their `site_key` and their accounts (see [Posts](#posts))
    - `posts_library.json` - Holds the posts that have been found, with whether each is viewed, starred or downloaded and where its file is (see [Posts](#posts))
    - `post_thumbs` folder - Holds the thumbnail of each post (see [Posts](#posts))
    - `live.json` - Holds when each live streamer was first seen live, when each streamer was last seen live, when jj-dlp last looked up last live times on Twitch, which recording part each live streamer is on, and which live streamers have had their quality upgraded (see [Live time](#live-time), [Last live](#last-live), [Split recordings](#split-recordings) and [Upgrade quality](#upgrade-quality))
    - `web_next_sessions.json` - Holds the browser logins of the web UI, as hashes of their login tokens and their expiry times (see [Web UI](#web-ui))
    - `update.json` - Holds the update settings (see [Updates](#updates))
    - `changelog_seen.json` - Holds the version whose changelog was last shown (see [Changelog](#changelog))
    - `config_rev.json` - Holds the number of the last settings resets that were applied. Deleting it while the other files exist makes every settings reset apply again at the next launch (see [Settings resets](#settings-resets))
    - `*.bad` files - Copies of files that could not be loaded, such as `sites.json.bad` (see [Config problems](#config-problems))
    - `ui.log.txt` - Holds the saved history of the Log tab (see [Log tab](#log-tab))
    - `instance.lock` - Used to stop a second jj-dlp from running (see [Single instance](#single-instance))
    - `toast_icon.png` - Windows only. The icon shown on desktop notifications, written when the first one is shown (see [Notifications](#notifications))
    - `watcher.lock` - Used to stop a second watcher from running (see [Watcher](#watcher))
    - `recorders.json` - Holds the processes of the running recorders, so recorders left running by a crash can be stopped (see [Recorder cleanup](#recorder-cleanup))
    - `crash.log` - Holds the panics that were recorded, reports of previous sessions that did not exit cleanly, and how the watcher saw jj-dlp exit (see [Crash log](#crash-log))
    - `session.json` - Exists while jj-dlp is running and is removed when it exits cleanly (see [Crash log](#crash-log))
    - `perf.log` - Written only when jj-dlp is started with `--perf` (see [Command-line modes](#command-line-modes))
    - `rates.json` - Holds the requests of the last run of each check and of its runs in the last hour (see [Rates](#rates))
    - `logs` folder - Holds the log files (see [Log files](#log-files))
    - `sidecars` folder - Holds one small file per recording streamer, used by the recording file checks (see [Sidecar files](#sidecar-files))
    - `post_sidecars` folder - Holds a small file for each post that is downloading, used to find the downloaded file (see [Posts](#posts))
- The default output folder is `jj-dlp` inside your Videos folder
- Linux - At launch jj-dlp also writes `jj-dlp.desktop` to `~/.local/share/applications` and an icon file to `~/.local/share/icons`, so the desktop can show the window icon. The launcher entry is updated when the jj-dlp executable moves, and nothing is written when a `jj-dlp.desktop` is already installed for all users
- `settings.json`, `sites.json`, `streamers.json`, `state.json` and `disabled_sites.json` are read at launch. Edits made to them by hand while the app is running are not picked up until the next launch
- All four files must be present and valid. If one is missing or invalid at launch, jj-dlp keeps a `.bad` copy of each file, shows a warning banner and does not save until you choose what to do (see [Config problems](#config-problems)). A reload while the app is running keeps the current settings and writes the reason to the Log tab
- When none of the files exist yet, which is the first launch, jj-dlp starts with no sites and no streamers (see [Livestreams tab](#livestreams-tab))

## Crash log

- `crash.log` - In the settings folder (see [Settings](#settings)). A panic on any thread adds an entry with the time, the version, the name of the thread, where in the code it happened, the message and a backtrace
    - The entry is written right away, before jj-dlp stops
    - On Windows, the backtrace only shows function names when the `.pdb` file is next to the executable
    - The file is emptied before the next write once it is over 1 MB
- Unclean exits - While jj-dlp runs, `session.json` in the settings folder records the process id, the version, when the session started and when it was last seen alive, and is updated every 30 seconds. A normal exit, including the restart after an update, removes it
    - When jj-dlp starts and finds `session.json`, the previous session ended without a clean exit. A line with those values is added to `crash.log` and to the Log tab (see [Log tab](#log-tab))
    - A `PANIC` entry before that line means a Rust panic. Without one, the process was killed, crashed outside of Rust code, such as a graphics driver fault, or the PC restarted or went to sleep
    - On Windows, Event Viewer, under Windows Logs, **Application** and **System**, shows crashes and restarts around the last-seen time
    - Applies to GUI mode, `--no-gui` and `--engine-only`. `--update` does not write it
    - Copies with different settings folders each have their own (see [Command-line modes](#command-line-modes))
- A panic while a file is being written in the background is recorded in the same way, and later writes carry on
- Watcher entries - The watcher adds a line each time the app exits, with how it ended and whether it is started again (see [Watcher](#watcher))
    - The exit code is the quickest way to tell a panic from a crash outside of Rust code. A panic ends with exit code 101, and a crash in a driver or library usually ends with a long code such as `0xC0000005`
    - A window that ends with an error is written as `GUI error: <reason>` before the exit line
    - `Watcher is gone; stopping recorders and exiting.` is written by the app when its watcher has ended (see [Watcher](#watcher))
    - `Stopped N recorder process(es) left running by the previous session.` is written when recorders left by a crash are stopped (see [Recorder cleanup](#recorder-cleanup))
- After a crash, the app that the watcher starts finds `session.json` and writes the unclean session line described above, so each crash is followed by that line and then by a restart message in the Log tab

## Log files

- Output logging is off by default
- Log files are written to the `logs` folder inside the settings folder
					 
- `<site>.checker.stdout.log` and `<site>.checker.stderr.log` - One pair per site. Each check adds the timestamp, the command line and the exit code and duration, followed by the output of that stream, to the file of each stream you enabled. Both files get the timestamp line, so each file can be read on its own
- `posts.<site>.<account>.checker.stdout.log` and `posts.<site>.<account>.checker.stderr.log` - One pair per Posts account. Each command run for the account, which is its list of posts and any extra call for a post's details, adds the timestamp, the command line and the exit code and duration, followed by the output of that stream, to the file of each stream you enabled
- `posts.<site>.downloader.stdout.log` and `posts.<site>.downloader.stderr.log` - One pair per Posts site, in the same format. Each download, and each look-up of a post's stream link, adds an entry. A tikwm download adds an entry only when tikwm fails (see [tikwm HQ downloads](#tikwm-hq-downloads))
- A command that times out or cannot be started adds the timestamp, the command line and the reason, such as `timed out after 30s`, instead of output, to the file of each stream you enabled. This applies to the checker of a Posts account and to the downloader of a Posts site
- A site's checker that is stopped for printing nothing for 120 seconds adds the timestamp, the command line and `no output for 120s; stopped`, followed by the output it had printed, to the file of each stream you enabled
- `twitch.streamer_username.stdout.log` and `twitch.streamer_username.stderr.log` - One pair per streamer. Each line is timestamped in your local time. A recording adds a `start:` line (command line, working folder, process id) and an `exit:` line (exit code, runtime)
- Turning a recorder log switch on or off during a recording adds a `logging enabled (pid N)` or `logging disabled` line to the file (see [Output sub-tab](#output-sub-tab))
- Times - The timestamps in log files and in `ui.log.txt` are your local time. Lines written by earlier versions stay in UTC
- Files are appended to. A file over 5 MB is emptied before the next write
- Log files can be read in the Log tab, without opening the folder (see [Output sub-tab](#output-sub-tab))

## Log tab

- Sub-tabs - **Engine** and **Output**, shown as buttons at the top of the tab
- Open Log button - Shown at the top right of the tab, on both sub-tabs. Opens `ui.log.txt` in the settings folder in your default app (see [Settings](#settings))
    - **Engine** - The messages described below
    - **Output** - The log files of the sites and streamers (see [Output sub-tab](#output-sub-tab))
- Filter - A **Filter log lines…** box at the top right of the **Engine** sub-tab. Only messages containing the typed text are shown. The match is not case sensitive and includes the time of each message
    - The count beside the heading reads `Showing <shown> of <total> recent lines`
    - **Clear** button - Shown while the box has text, and empties it
    - The filter is not remembered after jj-dlp is closed
- Messages - The most recent engine messages, with times in your local time. The number kept is the **Buffer Length** in the Log card on the Settings tab, 500 by default (see [Settings tab](#settings-tab)): 
- streamers going live
- recordings starting
- streamers and accounts that are added, and removed
- failed checks
- checks stopped for printing nothing for 120 seconds, with how many streamers were not checked
- check problems appearing and clearing
- recordings stopping unexpectedly
- streamers switched on or off by their schedule
- recordings stopped for a streamer with a higher priority
- recording files that become `STALLED` or start growing again
- recordings whose stream has ended, and live checks that could not be made
- recorders stopped because the stream has ended and YouTube is processing it
- stalled recordings that are restarted, and restarts that reach the limit
- recorder output that matches an interrupt or error pattern, once for each kind per live session, with the pattern that matched
- recording resolutions that cannot be read, and ffprobe not found in PATH
- recordings restarted for a higher quality, and quality upgrades that are not armed or cannot work
- quick checks that are made, that reach the limit or that fail
- recording file paths that disagree or are not verified
- recording parts that start, and splits that are not seen growing in time
- recording files that are renamed to `_part1`, or cannot be renamed
- recording files, and other files, links and folders, that cannot be opened
- setup notices
- no cookies found in the browser
- unmatched live entries
- yt-dlp files made executable
- last live times found on Twitch
- Twitch lookups that fail
- notifications that fail to send, and `notify-send` not found on Linux
- test notifications sent from the Notifications page
- new posts that are found on an account
- posts whose download fails
- posts that tikwm has not finished at the first check time, so it is checked again
- posts whose automatic download is skipped for being over the size limit or the time limit
- accounts whose check fails or changes
- accounts whose ID lookup from a video URL fails
- posts that are deleted or dismissed by auto-delete, one message for each post
- posts whose stream link cannot be found, or whose player cannot be started
- Files tab jobs that finish, fail or are cancelled
- update checks that fail
- updates downloading and ready to install
- updates that fail
- settings that are reset after an update
- broken config files that are replaced with **Start fresh**, and saves that are refused while saving is paused
- files that could not be written, such as a library or settings file, with the reason
- a previous session that ended without a clean exit (see [Crash log](#crash-log))
- jj-dlp being started again by the watcher after it exited unexpectedly, with how it ended (see [Watcher](#watcher))
- recorder processes left running by a previous session that are stopped (see [Recorder cleanup](#recorder-cleanup))
- `jj-dlp vX is up to date` after Check now
- Colors - The time of each message is dimmed. The message is red, amber or green when it contains a word from the Red words, Amber words or Green words lists in the Log card on the Settings tab and none of that color's not words (see [Settings tab](#settings-tab)), and is shown in the normal color otherwise
    - Colors are worked out from the message text when it is shown, so messages saved in `ui.log.txt` are colored too, and changing a list recolors every message at once
    - The **Log** page of the Web UI colors its messages with the same lists, and uses the app's text colors of the theme chosen for the Web UI
- History - Messages are saved to `ui.log.txt` in the settings folder with the full local date and time, and the Log tab shows the saved messages again after jj-dlp restarts (see [Settings](#settings))
    - Each launch adds a `--- session started (vX) ---` message, so the messages of different sessions can be told apart
    - When `ui.log.txt` grows past 4 MB it is cut back to its newest 5000 lines

### Output sub-tab

- Output sub-tab - The **Output** sub-tab of the Log tab. Lists the log files of every site and streamer, with a switch to turn each one on or off and a button to view it (see [Log files](#log-files))
    - List - Shown on the left, under a **LOG FILES** title, with the **stdout** and **stderr** column headers above it. The headers stay in view while the list scrolls
        - Each site is shown by name in its site color (see [Site color](#site-color)), with a **Checker** row, followed by a row for each of its streamers
        - Below the sites, a **POSTS** title is followed by each Posts site by name, with a **Downloader** row, then a `Checker per account` note and a row for each of its accounts, shown as `@<account>`. Each account has its own checker files, and the downloader files belong to the site
        - Each row has a switch and a **View** button under **stdout**, and another pair under **stderr**, with the **View** button right beside its switch. Each pair is one file, so the checker and every streamer have a stdout file and a stderr file
        - Long streamer names are shortened
        - The list follows the sites and streamers you have added, so a streamer that is added or removed on the Livestreams tab appears or disappears here. A site with no streamers only has its **Checker** row. The Posts rows follow the Posts sites and accounts in the same way
        - With no sites and no Posts sites, a message asks you to add one
        - The scroll position of the list is remembered. Switching to another tab or sub-tab and back returns the list to where it was
        - **Start with logging enabled for newly added accounts** switch - Shown at the bottom of the list, below the scrolling part, so it stays in view. It applies to both the Livestreams tab and the Posts tab
            - While it is on, every streamer and every Posts account that is added, for any site, starts with both its **stdout** and **stderr** switches on. While it is off, they start off
            - It is off until you turn it on, and is saved as soon as you click it, in `settings.json`
            - It only affects streamers and accounts added afterwards. It does not change the switches of the ones already in the list, and the **Checker** and **Downloader** rows of a site are not changed
    - Switches - The Posts switches are only on this sub-tab, and the Posts site settings have none. The checker and recorder switches are only on this sub-tab too, and the Site card and the streamer's settings have none
        - A switch is saved as soon as you click it, without **Save changes**
        - A Posts switch applies to the next check or download that starts, and does not change any other setting of the site
																																		   
        - Turning a recorder switch on or off during a recording adds a `logging enabled (pid N)` or `logging disabled` line to the file, from the next line of output (see [Log files](#log-files))
    - **View** button - Opens the file in the viewer on the right
        - Unavailable until the file exists. A file is only created when something is first written to it, so turning a switch on does not create the file until the next check, download or recording prints output
        - The button of the file that is open is highlighted
        - The list of files that exist is refreshed about every second
    - Viewer - Shown on the right, with the name of the open file above it. Only one file is open at a time, and opening another file replaces it
        - Opening a file shows its newest 500 lines, and then adds new lines as they are written, the same as `tail -f`
        - The oldest line is at the top and the newest at the bottom
        - Only complete lines are shown. A line that is still being written is shown once it is finished
        - The file is checked about once a second while the **Output** sub-tab is shown. Switching to another tab or to the **Engine** sub-tab stops the checks, and returning shows everything written in the meantime
        - The oldest lines are dropped as the viewer grows, so it does not slow down on a log that keeps growing
        - When a file is emptied for being over 5 MB, the viewer starts again from the new lines
        - When the open file does not exist yet, a message says it is waiting for it, and its lines are shown once it is created
        - The text can be selected and copied, with **Ctrl+C**, but not edited
        - **Follow** switch - Scrolls to the newest line as lines are added. Opening a file turns it on
            - Selecting text, moving the cursor with the keyboard and scrolling up turn it off, so the view stays still while you read or copy
            - While it is off, new lines are held back and the switch shows how many (example: `Follow (3 new)`). Turning it on adds them and scrolls to the newest line
        - **Wrap** switch - Wraps long lines. With it off, long lines stay on one line. It is saved, and applies to every file. It is separate from the **Wrap** switch on the Processes tab (see [Process panel](#process-panel-1))
        - **Copy** button - Copies the selected text, or the whole view when nothing is selected. Unavailable until a file is open
        - **Open logs folder** button - Shown beside **Copy**. Opens the `logs` folder inside the settings folder, and creates it if it does not exist
            - With a file open, the file is selected in the folder on Windows and macOS, and on Linux the folder is opened
            - Available while no file is open
    - The open file stays selected when you switch to another tab
- Settings - The **Wrap** switch is saved in `gui.json`. The **Start with logging enabled for newly added accounts** switch is saved in `settings.json` (see [Settings](#settings))

## Source layout

For people working on the code; nothing here changes how the app behaves.

- `CLAUDE.md` is the starting point for a development session.
- `docs/ARCHITECTURE.md` lists the crates, what each module owns and which may depend on which. The compiler enforces the direction between crates.
- `docs/DATA_MODEL.md` and `docs/WORKFLOWS.md` describe the stored files and the main flows.
