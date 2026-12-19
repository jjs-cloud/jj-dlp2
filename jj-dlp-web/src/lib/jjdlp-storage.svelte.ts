import type { ConnectionSettings, ThemeKind } from './jjdlp-types';

const STORAGE_KEY = 'jjdlp_web_settings_v2';

export const DEFAULT_SETTINGS: ConnectionSettings = {
  pollSecs: 5,
  skin: 'glass',
  newestFirst: true,
  cardWidth: 280,
};

const VALID_SKINS: ThemeKind[] = ['glass', 'neon', 'matrix', 'soft'];

function parseSettings(raw: string | null): ConnectionSettings {
  if (!raw) return DEFAULT_SETTINGS;
  try {
    const parsed = JSON.parse(raw) as Partial<ConnectionSettings>;
    const skin = parsed.skin && VALID_SKINS.includes(parsed.skin) ? parsed.skin : DEFAULT_SETTINGS.skin;
    const pollSecs =
      typeof parsed.pollSecs === 'number' && parsed.pollSecs >= 2 && parsed.pollSecs <= 60
        ? parsed.pollSecs
        : DEFAULT_SETTINGS.pollSecs;
    const cardWidth =
      typeof parsed.cardWidth === 'number' && parsed.cardWidth >= 220 && parsed.cardWidth <= 380
        ? parsed.cardWidth
        : DEFAULT_SETTINGS.cardWidth;
    return {
      pollSecs,
      skin,
      newestFirst: typeof parsed.newestFirst === 'boolean' ? parsed.newestFirst : DEFAULT_SETTINGS.newestFirst,
      cardWidth,
    };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

function readStored(): ConnectionSettings {
  try {
    return parseSettings(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_SETTINGS;
  }
}

let current = $state.raw<ConnectionSettings>(readStored());

// Keeps several open tabs in sync.
window.addEventListener('storage', (e) => {
  if (!e.key || e.key === STORAGE_KEY) current = readStored();
});

/** The saved web UI settings, reactive. */
export const connectionSettings = {
  get value(): ConnectionSettings {
    return current;
  },
};

export function saveConnectionSettings(settings: ConnectionSettings): void {
  current = settings;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Storage can be unavailable; the settings then last until the page is closed.
  }
}

export function applySkinAttribute(skin: ThemeKind): void {
  document.documentElement.setAttribute('data-skin', skin);
}
