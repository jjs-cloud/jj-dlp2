import { ConnectionSettings, ThemeKind } from './jjdlp-types';

const STORAGE_KEY = 'jjdlp_web_settings_v2';
const SETTINGS_EVENT = 'jjdlp-settings-change';

export const DEFAULT_SETTINGS: ConnectionSettings = {
  pollSecs: 5,
  skin: 'glass',
  newestFirst: true,
  cardWidth: 280,
};

const VALID_SKINS: ThemeKind[] = ['glass', 'neon', 'matrix', 'soft'];

let cachedRaw: string | null = null;
let cachedSettings: ConnectionSettings = DEFAULT_SETTINGS;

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

export function getConnectionSettingsSnapshot(): ConnectionSettings {
  if (typeof window === 'undefined') return DEFAULT_SETTINGS;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw !== cachedRaw) {
      cachedRaw = raw;
      cachedSettings = parseSettings(raw);
    }
    return cachedSettings;
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export function getServerSettingsSnapshot(): ConnectionSettings {
  return DEFAULT_SETTINGS;
}

export function subscribeConnectionSettings(callback: () => void): () => void {
  if (typeof window === 'undefined') return () => {};
  const onStorage = (e: StorageEvent) => {
    if (!e.key || e.key === STORAGE_KEY) callback();
  };
  const onCustom = () => callback();
  window.addEventListener('storage', onStorage);
  window.addEventListener(SETTINGS_EVENT, onCustom);
  return () => {
    window.removeEventListener('storage', onStorage);
    window.removeEventListener(SETTINGS_EVENT, onCustom);
  };
}

export function saveConnectionSettings(settings: ConnectionSettings): void {
  if (typeof window === 'undefined') return;
  try {
    const raw = JSON.stringify(settings);
    window.localStorage.setItem(STORAGE_KEY, raw);
    cachedRaw = raw;
    cachedSettings = settings;
    window.dispatchEvent(new Event(SETTINGS_EVENT));
  } catch {
    // Ignore storage quota errors in restricted browsing contexts
  }
}

export function applySkinAttribute(skin: ThemeKind): void {
  if (typeof document === 'undefined') return;
  document.documentElement.setAttribute('data-skin', skin);
}
