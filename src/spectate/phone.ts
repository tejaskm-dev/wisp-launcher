/**
 * The world view as a page inside the phone apps. The app draws the buttons; this draws the
 * world, asks the computer for it through the app, and says what's going on.
 *
 * `pnpm phone:spectate` builds it into phone/spectate/spectate.html, which both apps carry.
 */
import { WorldView, type Now, type Opened } from "./view";

interface Host {
  /** iOS: posting a message resolves with the answer. */
  webkit?: { messageHandlers: { wisp: { postMessage: (message: unknown) => Promise<unknown> } } };
  /** Android: the answer comes back through `wisp.answer`. */
  WispHost?: { ask: (number: number, method: string, params: string) => void; told: (text: string) => void };
}

const host = window as unknown as Host;
const waiting = new Map<number, { done: (value: unknown) => void; failed: (error: Error) => void }>();
let last = 0;

function ask<T>(method: string, params: object): Promise<T> {
  if (host.webkit) return host.webkit.messageHandlers.wisp.postMessage({ method, params: JSON.stringify(params) }).then((answer) => JSON.parse(answer as string) as T);
  return new Promise<T>((done, failed) => {
    waiting.set(++last, { done: done as (value: unknown) => void, failed });
    host.WispHost?.ask(last, method, JSON.stringify(params));
  });
}

function tell(what: object) {
  if (host.webkit) void host.webkit.messageHandlers.wisp.postMessage({ told: JSON.stringify(what) }).catch(() => undefined);
  else host.WispHost?.told(JSON.stringify(what));
}

function bytes(text: string): Uint8Array<ArrayBuffer> {
  const plain = atob(text);
  const out = new Uint8Array(plain.length);
  for (let index = 0; index < plain.length; index++) out[index] = plain.charCodeAt(index);
  return out;
}

/** Undoes what `squeeze` does in crates/wisp-core/src/spectate/mod.rs. */
async function open(text: string): Promise<ArrayBuffer> {
  const sorted = new Uint8Array(await new Response(new Blob([bytes(text)]).stream().pipeThrough(new DecompressionStream("deflate"))).arrayBuffer());
  const head = 4 + new DataView(sorted.buffer).getUint32(0, true) * 20;
  const corners = (sorted.length - head) / 16;
  const out = new Uint8Array(sorted.length);
  out.set(sorted.subarray(0, head));
  for (let byte = 0; byte < 16; byte++) {
    const from = head + byte * corners;
    for (let corner = 0, to = head + byte; corner < corners; corner++, to += 16) out[to] = sorted[from + corner];
  }
  return out.buffer;
}

/** The front of a player's head, for the app's buttons. */
async function face(name: string, png: string) {
  const picture = new Image();
  picture.src = `data:image/png;base64,${png}`;
  await picture.decode();
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [8, 8];
  const pen = canvas.getContext("2d")!;
  const part = picture.width / 64;
  for (const x of [8, 40]) pen.drawImage(picture, x * part, 8 * part, 8 * part, 8 * part, 0, 0, 8, 8);
  tell({ face: name, picture: canvas.toDataURL() });
}

let view: WorldView | null = null;

const wisp = {
  start(id: string, reach: number) {
    view?.end();
    const stage = document.getElementById("stage")!;
    const canvas = document.createElement("canvas");
    const labels = document.getElementById("names")!;
    stage.replaceChildren(canvas);
    labels.replaceChildren();
    const names = new Map<string, HTMLElement>();
    try {
      view = new WorldView(
        canvas,
        {
          open: (dimension) => ask<Opened>("spectate_open", { id, dimension }),
          chunks: (dimension, chunks) => ask<{ data: string }>("spectate_chunks", { id, dimension, chunks }).then((answer) => open(answer.data)),
          now: () => ask<Now>("spectate_now", { id }),
          skin: async (name) => {
            const skin = await ask<{ png: string; model: string } | null>("spectate_skin", { name });
            if (skin) void face(name, skin.png);
            return skin && { url: `data:image/png;base64,${skin.png}`, slim: skin.model === "slim" };
          },
        },
        {
          reach,
          told: (told) => tell(told),
          names: (list) => {
            for (const { name, x, y, near } of list) {
              let label = names.get(name);
              if (!label) {
                label = document.createElement("span");
                label.textContent = name;
                labels.append(label);
                names.set(name, label);
              }
              label.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px) translate(-50%, -100%)`;
              label.style.opacity = near > 120 ? "0" : "1";
            }
            for (const [name, label] of names) {
              if (list.some((one) => one.name === name)) continue;
              label.remove();
              names.delete(name);
            }
          },
        },
      );
    } catch (error) {
      tell({ players: [], mode: { kind: "fly" }, places: [], place: "minecraft:overworld", loading: false, problem: (error as Error).message });
    }
  },
  end() {
    view?.end();
    view = null;
  },
  fly: () => view?.fly(),
  follow: (name: string, eyes: boolean) => view?.follow(name, eyes),
  visit: (place: string) => view?.visit(place),
  move: (side: number, ahead: number, up: number) => view?.move(side, ahead, up),
  answer(number: number, worked: boolean, text: string) {
    const one = waiting.get(number);
    waiting.delete(number);
    if (worked) one?.done(JSON.parse(text));
    else one?.failed(new Error(text));
  },
};

(window as unknown as { wisp: typeof wisp }).wisp = wisp;
tell({ ready: true });
