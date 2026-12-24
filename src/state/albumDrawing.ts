import { albumChunks, albumClose, albumDue, albumKeep, albumOpen } from "../data/api";
import type { Outlook } from "../data/types";
import { WorldView } from "../spectate/view";

/** The pictures' size, in pixels: as big as the album ever shows them on most screens. */
const SIZE: [number, number] = [1600, 900];
/** How many chunks out. The world is read a little further than this (src-tauri/src/album.rs). */
const REACH = 9;

async function base64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
}

/** Golden hour rather than the dark: a picture of a night shows nothing. */
const light = (time: number) => (time > 12_200 && time < 23_400 ? 12_200 : time);

let drawing: Promise<void> | null = null;
let again = false;

/**
 * Draws the pictures the album is still missing, one after another in the background, off the
 * screen. `drew` hears after each session, and `busy` when there's something to draw and when it's
 * done. Asked again meanwhile, it looks once more at the end.
 */
export function drawAlbum(drew: () => void, busy: (drawing: boolean) => void): Promise<void> {
  if (drawing) {
    again = true;
    return drawing;
  }
  drawing = (async () => {
    const failed = new Set<string>();
    let view: WorldView | null = null;
    let used = false;
    try {
      do {
        again = false;
        for (;;) {
          const next = (await albumDue()).find((one) => !failed.has(one.entry));
          if (!next) break;
          if (!used) busy(true);
          used = true;
          try {
            const set = await albumOpen(next.entry);
            view ??= new WorldView(document.createElement("canvas"), { open: () => Promise.reject(new Error("still")), now: () => Promise.reject(new Error("still")), chunks: (place, wanted) => albumChunks(place, wanted.map(([x, z]) => [x, z])) }, { reach: REACH, told: () => {}, still: true });
            if (set.sheet) await view.takeSheet({ sheet: set.sheet, size: set.size });
            const take = async (kind: "spot" | "home", from: Outlook | null, time: number) => {
              if (from) await albumKeep(next.entry, kind, await base64(await view!.picture({ ...from, time, size: SIZE })));
            };
            // Always at the same hour, so that only the world changes from one to the next. It goes
            // first: a session counts as drawn once its other picture is there.
            await take("home", set.home, 3000);
            if (!set.spot) failed.add(next.entry);
            await take("spot", set.spot, light(set.time));
            drew();
          } catch (error) {
            console.warn("A picture for the album didn't come out:", error);
            failed.add(next.entry);
            // It may have been this view's: the next one begins with its own sheet.
            view?.end();
            view = null;
            await albumClose();
          }
          await new Promise((rest) => setTimeout(rest, 150));
        }
      } while (again);
    } catch (error) {
      console.warn("The album couldn't be drawn:", error);
    } finally {
      view?.end();
      if (used) {
        await albumClose().catch(() => {});
        busy(false);
      }
      drawing = null;
    }
  })();
  return drawing;
}
