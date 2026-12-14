// Pictures already made, kept in IndexedDB so a player is rendered once per skin, pose and world,
// not every time Home opens. Only the most recent few are kept.

const DB = "wisp-stills";
const STORE = "stills";
const KEEP = 24;

interface Kept {
  blob: Blob;
  at: number;
}

let opening: Promise<IDBDatabase | null> | null = null;

function open(): Promise<IDBDatabase | null> {
  opening ??= new Promise((resolve) => {
    try {
      const request = indexedDB.open(DB, 1);
      request.onupgradeneeded = () => request.result.createObjectStore(STORE);
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
  return opening;
}

function done<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function read(key: string): Promise<Blob | null> {
  const db = await open();
  if (!db) return null;
  try {
    const kept = (await done(db.transaction(STORE).objectStore(STORE).get(key))) as Kept | undefined;
    return kept?.blob ?? null;
  } catch {
    return null;
  }
}

async function write(key: string, blob: Blob): Promise<void> {
  const db = await open();
  if (!db) return;
  try {
    const store = db.transaction(STORE, "readwrite").objectStore(STORE);
    await done(store.put({ blob, at: Date.now() } satisfies Kept, key));
    // Drop the oldest beyond the few kept.
    const keys = (await done(store.getAllKeys())) as string[];
    if (keys.length <= KEEP) return;
    const all = (await done(store.getAll())) as Kept[];
    const order = keys.map((name, index) => ({ name, at: all[index]?.at ?? 0 })).sort((a, b) => b.at - a.at);
    for (const { name } of order.slice(KEEP)) store.delete(name);
  } catch {
    // A picture not kept is made again next time.
  }
}

/** The picture kept under `key`, or `make`'s, kept for next time. */
export async function keptStill(key: string, make: () => Promise<Blob>): Promise<Blob> {
  const kept = await read(key);
  if (kept) return kept;
  const made = await make();
  void write(key, made);
  return made;
}

/** A short hash of what a picture is made from: the skin's pixels and the scene's settings. */
export function stillKey(pixels: Uint8ClampedArray, settings: unknown): string {
  const text = JSON.stringify(settings);
  let a = 0x811c9dc5;
  let b = 0x01000193 ^ 0x5bd1e995;
  const mix = (byte: number) => {
    a = Math.imul(a ^ byte, 0x01000193);
    b = Math.imul(b ^ byte, 0x5bd1e995) ^ (b >>> 13);
  };
  for (let i = 0; i < pixels.length; i++) mix(pixels[i]);
  for (let i = 0; i < text.length; i++) mix(text.charCodeAt(i) & 0xff);
  return (a >>> 0).toString(16).padStart(8, "0") + (b >>> 0).toString(16).padStart(8, "0");
}
