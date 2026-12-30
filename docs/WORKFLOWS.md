# Main workflows

## Livestream recording

1. `engine` checker workers report which streamers are live.
2. `policy::on_engine` records the status; `policy::on_recording` decides using enabled state, delay, schedule and priority.
3. `policy` sends `Command::StartRecording`; `engine::recorder` starts yt-dlp.
4. `livestreams::files` confirms the output file and watches its growth; `policy::on_parts` numbers, splits and renames parts.
5. `engine::matcher` matches the recorder's output; `policy::on_engine` counts the matches, and `policy::on_notify` raises notifications and warning chips.
6. The front ends take in the events through `policy::Board`.
7. Shutdown: `policy` stops preparing recordings and the engine stops recorders gracefully.

A clicked desktop notification (Windows) comes back as `PolicyEvent::NotificationClicked`, and the GUI focuses its window and opens the page. Posts clicks travel through `PostsMsg` and the `PostsSink`.

## Posts download

1. `posts::monitor` schedules account checks through `checkqueue`, which shares each website's turn with livestream checks.
2. `posts::runner` lists posts and downloads them.
3. The monitor saves the library and reports through its `PostsSink`.
4. `policy` forwards the reports as `PolicyEvent`s to the front ends.
5. `posts::post_files` tells the Files tab which files belong to posts.
