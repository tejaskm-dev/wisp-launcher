import { useSyncExternalStore } from "react";

/** The album's own news: `version` goes up with each picture Wisp draws, `drawing` while it's at it. */
let state = { version: 0, drawing: false };
const listeners = new Set<() => void>();

function tell(next: Partial<typeof state>) {
  state = { ...state, ...next };
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export const useAlbumNews = () => useSyncExternalStore(subscribe, () => state);

/** Pictures were drawn, or deleted: whatever shows them reads them again. */
export const picturesChanged = () => tell({ version: state.version + 1 });

/** Draws what the album is missing, in a moment (the world drawing code only loads for this). */
export function drawSoon(wait = 6_000): () => void {
  const timer = setTimeout(() => {
    void import("./albumDrawing")
      .then(({ drawAlbum }) =>
        drawAlbum(
          () => picturesChanged(),
          (drawing) => tell({ drawing }),
        ),
      )
      .catch(() => tell({ drawing: false }));
  }, wait);
  return () => clearTimeout(timer);
}
