type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);

/** The field that identifies an item inside a list, if the items have one. */
function keyOf(item: unknown): string | number | undefined {
  if (!isObj(item)) return undefined;
  const k = item.id ?? item.name;
  return typeof k === 'string' || typeof k === 'number' ? k : undefined;
}

/** Returns `next`, reusing every part of `prev` that has not changed so unchanged rows keep the same identity. */
export function share<T>(prev: unknown, next: T): T {
  if (prev === next) return next;

  if (Array.isArray(next) && Array.isArray(prev)) {
    const byKey = new Map<string | number, unknown>();
    const keyed = next.length > 0 && keyOf(next[0]) !== undefined;
    if (keyed) for (const p of prev) byKey.set(keyOf(p) as string | number, p);
    let same = prev.length === next.length;
    const out = next.map((n, i) => {
      const old = keyed ? byKey.get(keyOf(n) as string | number) : prev[i];
      const merged = share(old, n);
      if (merged !== prev[i]) same = false;
      return merged;
    });
    return (same ? prev : out) as T;
  }

  if (isObj(next) && isObj(prev)) {
    const keys = Object.keys(next);
    let same = keys.length === Object.keys(prev).length;
    const out: Obj = {};
    for (const k of keys) {
      const merged = share(prev[k], next[k]);
      out[k] = merged;
      if (merged !== prev[k] || !(k in prev)) same = false;
    }
    return (same ? prev : out) as T;
  }

  return next;
}
