/**
 * A reactive set that lasts while the browser tab is open, so it outlives the panel using it and a
 * reload. A new session starts empty.
 */
export function sessionSet<T extends string | number>(storageKey: string) {
  function read(): Set<T> {
    try {
      return new Set<T>(JSON.parse(window.sessionStorage.getItem(storageKey) ?? '[]'));
    } catch {
      return new Set<T>();
    }
  }

  let current = $state.raw(read());

  return {
    get value(): Set<T> {
      return current;
    },
    set value(next: Set<T>) {
      current = next;
      try {
        window.sessionStorage.setItem(storageKey, JSON.stringify([...next]));
      } catch {
        // Storage can be unavailable; the set then lasts until the page is closed.
      }
    },
  };
}
