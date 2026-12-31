## v2.0.6
Major changes:
- Expanded the capabilities of the Web UI. You can now view posts directly in the web app.
Minor changes:
- In the Files tab, added a "Sync posts" button. This allows the app to "find" your posts again if you move your Posts folder.
- Added the "Check Frequency" tab in Settings. This tab allows you to more easily adjust the check frequency of all streamers and accounts.
- On the Posts tab, the search box now also filters the accounts list.
- On the Posts tab, in the left sidebar, each site is now collapsable.

## v2.0.5
Major changes:
- Livestreams are now checked every 3 minutes by default. You can adjust this per-streamer in the streamer settings.
- Posts are now checked every 15 minutes by default. You can adjust this per-account in the account settings. 
- Added "Snapchat" to the Posts tab
- Added "Twitter/X" to the Livestreams tab
- Added a Web UI to control jj-dlp from another device on your local network.
- Added an "HQ" button to each TikTok post. Clicking the HQ button will download the high quality version from tikwm.com. You can also turn this on per-account, as well as per-site. The rate limits for tikwm.com are unknown, so be careful with using it on too many accounts.
- Chaturbate and Instagram are disabled until further notice.
Minor changes:
- In the Livestreams tab, added "Recorder arguments" to the Streamer Settings. This allows you to override the site's "Recorder arguments" for one streamer only.
- Added the "Rates" tab. (Settings > Rates) This tab lets you see how many api requests each check is making, and how many requests per hour. 
- Checks no longer time out when a large number of streamers is added.
- Clicking the name of the streamer while in Compact view now opens the streamer settings.
- Added a yt-dlp extractor plugin for TikTok that reduces the number of api requests sent
- In the Livestreams and Posts tab, streamers and accounts are now outlined while they are being checked.
- In the Posts tab, added the ability to check a single account by pressing the ⟳ button next to the username. 
- In the Posts tab, the username on each post is now a clickable link to the profile page.
- In the Posts tab, viewed posts are now kept in the unviewed tab (and dimmed) until you switch away from the Posts tab.
- In the Livestreams tab, toggling a streamer off and then on again runs an immediate check for that streamer.
- In the Livestreams tab, added the ability to skip recording only the current stream by pressing the "Skip this stream" button in the Streamer Settings.
- Custom sites can now be removed.
- Added "Enable vsync" and "Enable antialiasing" toggles in Settings > Graphics.
- Checks now start randomly when the app starts, instead of all at once.
- Added "Delay checking livestreams on startup" and "Delay checking posts on startup" toggles in Settings > Startup. This can be useful if you have a lot of streamers/accounts, or you restart the app a lot.
- Added the ability to set your default video player and default image viewer. You can also specify arguments. This is a global setting in Settings > General > PLAYERS, and a site-level setting in Settings > Livestreams, and in Settings > Posts. 
    - Example: To use mpv for TikTok Posts only, on monitor 1, without resuming playback, and without keeping the window open, set "mpv --screen=1 --no-resume-playback --keep-open=no {file}" in Settings > Posts > TikTok > Video player.
    - Another example: To use vlc for all video files globally, set "vlc {file}" in Settings > General > Video player. 
- In Log > Output, added a toggle to automatically enable logging for newly added streamers and accounts.

## v2.0.4
- Added this changelog
- yt-dlp checker calls are now batched for streamers with the same "Check every". (only applies when "Check every" is set on the streamer settings)
- Added the "Youtube Videos" template in the Posts tab.
- Added the ability to remove failed posts via the x button in the top right corner of the thumbnail.
- The x button in the top right corner of the thumbnail on unsaved posts now changes color on hover.
- Removed the time picker (in streamer settings) in favor of a simpler time selector.
- Updated yt-dlp. The tiktok extractor now uses a different endpoint, which should improve the maximum qualtity offered for tiktok livestreams.
- Added "gallery-dl". This tool is used to scrape twitter/x profiles, using your cookies from firefox to access private/restricted accounts.
- Photos are now downloaded for TikTok and Twitter/X posts by jj-dlp directly, since yt-dlp does not download photo posts.
- Adding a new streamer no longer triggers the full site checker to run. Now, only a single check runs for the new streamer.
- Un-pausing a streamer no longer triggers the full site checker to run. Now, only a single check runs for the streamer.
- Adding a new posts account no longer triggers the full site checker to run. Now, only a single check runs for the new posts account.
- Viewed posts now stay in the unviewed tab for 30 seconds (by default), before moving to the viewed tab.
- moved "Open Settings folder" button
- changed default "Quick check" to 30 seconds
- When any streamer setting is changed, the "Settings" button text becomes brighter to let you know that the streamer's settings are different from the site's settings.
- Added color coding to the Log > Engine tab