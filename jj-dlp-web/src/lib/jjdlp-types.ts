export type ThemeKind = 'glass' | 'neon' | 'matrix' | 'soft';

export const THEME_LABELS: Record<ThemeKind, string> = {
  glass: 'Midnight Glass',
  neon: 'Neon Cyberpunk',
  matrix: 'Terminal Matrix',
  soft: 'Soft Dark',
};

export type CheckPriority = 'Highest' | 'High' | 'Normal' | 'Low' | 'Lowest';

export const CHECK_PRIORITIES: CheckPriority[] = ['Highest', 'High', 'Normal', 'Low', 'Lowest'];

export type PostState = 'Remote' | 'Queued' | 'Downloading' | 'Ready' | 'Failed' | 'Removed';

export type PostSection = 'unviewed' | 'viewed' | 'starred' | 'dismissed' | 'failed';

export interface PostItem {
  id: string;
  site_id: number;
  site_name: string;
  site_key: string;
  account: string;
  title: string;
  url: string;
  posted_at: number | null;
  duration: number | null;
  found_at: number;
  has_thumb: boolean;
  has_media: boolean;
  state: PostState;
  error: string;
  attempts: number;
  viewed: boolean;
  opened_at: number | null;
  starred: boolean;
  photo: boolean;
  num: number;
  hq: boolean;
  hq_want: boolean;
  wait_until: number | null;
  /** Only on dismissed posts. */
  dismissed_at?: number;
  can_restore?: boolean;
}

export interface DismissedCount {
  site_id: number;
  account: string;
  count: number;
}

export interface PostAccount {
  name: string;
  url: string;
  enabled: boolean;
  baselined: boolean;
  priority: CheckPriority;
  tikwm: boolean | null;
  checking: boolean;
  waiting_holder: string | null;
  error: string | null;
}

export interface PostSiteSummary {
  id: number;
  name: string;
  site_key: string;
  paused: boolean;
  use_tikwm: boolean;
  checking: boolean;
  next_check_at: number | null;
  intervals: Record<CheckPriority, number>;
  accounts: PostAccount[];
}

export interface AddSiteOption {
  kind: 'site' | 'preset';
  site_id?: number;
  preset?: string;
  name: string;
  site_key: string;
}

export type LogLevel = 'error' | 'warn' | 'good' | 'info';

export interface PostsStatusPayload {
  generated_at: number;
  all_paused: boolean;
  sites: PostSiteSummary[];
  add_options: AddSiteOption[];
  posts: PostItem[];
  dismissed?: DismissedCount[];
  notices: string[];
  log: string[];
  /** Color level of each `log` line, worked out with the desktop app's color words. */
  log_levels?: LogLevel[];
}

export type ConnectionHealth = 'connecting' | 'connected' | 'auth_error' | 'unreachable';

export interface ConnectionSettings {
  pollSecs: number;
  skin: ThemeKind;
  newestFirst: boolean;
  cardWidth: number;
}

export type PostsActionPayload =
  | { action: 'check_now' }
  | { action: 'set_paused'; paused: boolean }
  | { action: 'check_account'; site_id: number; name: string }
  | { action: 'add_account'; site_id?: number; preset?: string; input: string }
  | { action: 'remove_account'; site_id: number; name: string }
  | { action: 'set_account_settings'; site_id: number; name: string; priority: CheckPriority; tikwm: boolean | null }
  | { action: 'set_viewed'; ids: string[]; viewed: boolean }
  | { action: 'set_opened'; ids: string[] }
  | { action: 'restore_star'; id: string }
  | { action: 'set_starred'; id: string; starred: boolean }
  | { action: 'download'; id: string }
  | { action: 'download_hq'; id: string }
  | { action: 'cancel_download'; id: string }
  | { action: 'delete'; id: string }
  | { action: 'dismiss'; id: string }
  | { action: 'open_page'; id: string }
  | { action: 'open_profile'; id: string };

export interface LiveSiteCheck {
  ok: boolean;
  problem: string | null;
  at: number;
  next_at: number;
  checking: boolean;
}

export interface LiveSite {
  id: number;
  name: string;
  color: string | null;
  paused: boolean;
  logging: boolean;
  can_add: boolean;
  intervals: Record<CheckPriority, number>;
  check: LiveSiteCheck | null;
}

export interface LiveStreamer {
  id: number;
  site_id: number;
  name: string;
  url: string;
  enabled: boolean;
  live: boolean;
  recording: boolean;
  checking_paused: boolean;
  scheduled: boolean;
  logging: boolean;
  priority: CheckPriority;
  pause_checking: boolean;
  live_since: number | null;
  last_live: number | null;
  resolution: string | null;
  skipping: boolean;
  skip_ends_at: number | null;
  waiting_on: string | null;
  issue: string | null;
  stalls: number;
  restarts: number;
  interrupts: number;
  errors: number;
}

export interface LiveStatusPayload {
  generated_at: number;
  any_warning: boolean;
  problems: string[];
  sites: LiveSite[];
  streamers: LiveStreamer[];
}

export type LiveActionPayload =
  | { action: 'add'; site_id: number; username: string }
  | { action: 'enable' | 'disable' | 'remove'; streamer_id: number }
  | { action: 'set_priority'; streamer_id: number; priority: CheckPriority }
  | { action: 'set_pause_checking'; streamer_id: number; paused: boolean }
  | { action: 'swap_sites'; a: number; b: number }
  | { action: 'clear_warnings' };

export interface ActionResponse {
  ok: boolean;
  message?: string;
  error?: string;
}

export interface FileItem {
  id: string;
  name: string;
  size: number;
  mtime: number;
  site: string | null;
  streamer: string | null;
  fixing: boolean;
}

export interface FileJob {
  name: string;
  state: 'running' | 'done' | 'cancelled' | 'failed';
  message: string;
}

export interface FilesListPayload {
  ok: boolean;
  files: FileItem[];
  jobs: FileJob[];
}

/** What the active feed slide tells the viewer about pinch zoom. */
export interface ZoomView {
  hidden: boolean;
  locked: boolean;
}
