# Data model

JSON files in the config folder.

| File | Owner | Holds |
| --- | --- | --- |
| `settings.json`, `sites.json`, `streamers.json`, `state.json` | `settings` | Global settings, Livestreams sites, streamers, app state |
| `posts.json`, `posts_library.json` | `posts` | Posts sites and accounts, the post library |
| `gui.json` | `prefs` | Front-end preferences |
| `update.json` | `policy::update` | Updater settings |
| `disabled_sites.json` | `disabled` | Switched-off built-in sites |
| `config_rev.json` | `resets` | Last applied reset revision |
| `live.json` | `livestreams::live` | Live history |
| `file_owners.json` | `filemgr::owners` | Which streamer a file belongs to |
| `rates.json` | `engine::rates` | Check rate statistics |
| `recorders.json` | `engine::pidfile` | Running recorder processes |
| `changelog_seen.json`, `session.json`, `web_next_sessions.json` | `changelog`, `crash`, `web` | Small runtime records |

Outside these, Windows toasts use `toast_icon.png` in the config folder and the registry key `HKCU\Software\Classes\AppUserModelId\jj-dlp`, both written by `notify`.

## Changing stored data

- A new field takes `#[serde(default)]`.
- Changing a stored value once, for existing users, is an entry in `resets/table.rs` (`RESETS`) with a higher `CONFIG_REV`. `resets/appliers.rs` applies the entries and `resets.rs` runs them.
- Filling in data that older files lack, at every launch, is `resets/backfill.rs`.
- A reset the user asks for belongs to the screen that offers it.
- Anything else that converts stored data is migration code. It needs no approval, but the reply that hands over the change must mention it.
