import { Shirt, Shuffle } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { getSkins } from "../../data/api";
import type { SkinModel } from "../../data/types";
import { loadItem } from "../../lib/skinRender/items";
import { SHOTS, type PoseName } from "../../lib/skinRender/poses";
import { renderStill, type Scene } from "../../lib/skinRender/render";
import { keptStill, stillKey } from "../../lib/skinRender/stills";
import { normalizeSkin } from "../../lib/skinRender/voxels";
import { preloadSkinsPage } from "../../lib/preload";
import { useApp } from "../../state/AppContext";
import { skinSource } from "../skins/skinSource";
import { makeDefaultSkin } from "../skins/skinTexture";
import { NATIVE_LIGHT } from "./nativeLight";

/** The order a click goes through them; Home starts at the table, the play box. */
const ORDER: PoseName[] = ["table", "wave", "glance", "lounge", "tilt", "shoulder"];
const POSE_KEY = "wisp.nativePose";
const SAMPLES = 64;
/** Heights are rendered in steps, so a small resize reuses the picture. */
const STEP = 40;
/** Below this there's no room for the player over the play box. */
const MIN_HEIGHT = 130;

/**
 * Where each pose goes over the play box: `x`, the middle of the player across the box (percent);
 * `scale`, their height from head to box against the room above it; `max`, a cap in pixels. Standing
 * poses go dead centre and as big as the room, up to 480px; the shy one fills the room however tall
 * it is (on a big screen the room runs up to the top bar); sitting on the box goes left and a little
 * smaller; the table sits right of centre, clear of the world's name.
 */
const PLACE: Record<PoseName, { x: number; scale: number; max: number }> = {
  table: { x: 64, scale: 1, max: 340 },
  glance: { x: 50, scale: 1, max: 480 },
  tilt: { x: 50, scale: 1, max: 480 },
  shoulder: { x: 50, scale: 1, max: 480 },
  wave: { x: 50, scale: 1, max: Infinity },
  lounge: { x: 38, scale: 0.95, max: 460 },
};
const tall = (pose: PoseName, room: number) => Math.round(Math.min(room * PLACE[pose].scale, PLACE[pose].max));
/** As `tall`, but no wider than the box: a pose holding a blade out is a wide picture. */
const fitted = (pose: PoseName, room: number, width: number) => {
  const shot = SHOTS[pose].home;
  return Math.round(Math.min(tall(pose, room), (width * Math.min(1, shot.line)) / shot.aspect));
};

interface Worn {
  source: string | HTMLCanvasElement;
  model: SkinModel;
  key: string;
}

/** The skin you wear (Skins, then Wear), with its model; Wisp's own until you add one. */
function useWorn(): Worn | null {
  const [worn, setWorn] = useState<Worn | null>(null);
  useEffect(() => {
    let active = true;
    const load = async () => {
      let next: Worn;
      try {
        const library = await getSkins();
        const skin = library.skins.find((candidate) => candidate.id === library.active);
        next = skin ? { source: await skinSource(skin), model: skin.model, key: `${skin.id}:${skin.updated}` } : wisp();
      } catch {
        next = wisp();
      }
      if (active) setWorn((current) => (current?.key === next.key ? current : next));
    };
    void load();
    window.addEventListener("wisp:skins-changed", load);
    return () => {
      active = false;
      window.removeEventListener("wisp:skins-changed", load);
    };
  }, []);
  return worn;
}

let wispSkin: HTMLCanvasElement | null = null;
const wisp = (): Worn => ({ source: (wispSkin ??= makeDefaultSkin(false)), model: "classic", key: "wisp" });

async function pixelsOf(source: string | HTMLCanvasElement): Promise<ImageData> {
  if (typeof source !== "string") return normalizeSkin(source);
  const image = new Image();
  image.src = source;
  await image.decode();
  return normalizeSkin(image);
}

function storedPose(): PoseName {
  const stored = localStorage.getItem(POSE_KEY) as PoseName | null;
  return stored && stored in SHOTS ? stored : "table";
}

/**
 * Native's player on Home: the skin you wear, rendered still in one of Wisp's poses, in the light of
 * the world behind it, sitting at (or standing on, or behind) the play box. Hovering it offers the
 * Skins page and the next pose. Each picture is made once, on the GPU, then kept; nothing runs while it is on screen.
 */
export function NativePlayer() {
  const { settings, navigate } = useApp();
  const world = settings?.nativeView ?? "river";
  const worn = useWorn();
  const [pose, setPose] = useState<PoseName>(storedPose);
  const boxRef = useRef<HTMLDivElement>(null);
  const [{ width, height }, setSize] = useState({ width: 0, height: 0 });
  const [still, setStill] = useState<{ url: string; pose: PoseName } | null>(null);

  // The room above the play box, in steps.
  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const measure = () => setSize((size) => (size.width === box.clientWidth && size.height === box.clientHeight ? size : { width: box.clientWidth, height: box.clientHeight }));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    return () => observer.disconnect();
  }, []);
  const room = height >= MIN_HEIGHT ? Math.ceil(height / STEP) * STEP : 0;
  const across = Math.ceil(width / STEP) * STEP;

  useEffect(() => {
    if (!worn || !room || !across) return;
    const controller = new AbortController();
    let url: string | null = null;
    const shot = SHOTS[pose].home;
    (async () => {
      const held = SHOTS[pose].item;
      const [skin, item] = await Promise.all([pixelsOf(worn.source), held ? loadItem(held) : undefined]);
      const scale = Math.min(2, window.devicePixelRatio || 1);
      const frameHeight = Math.round((fitted(pose, room, across) / Math.min(1, shot.line)) * scale);
      const frameWidth = Math.round(frameHeight * shot.aspect);
      const scene: Scene = {
        skin,
        model: worn.model,
        pose: SHOTS[pose].pose,
        item,
        camera: shot.camera,
        lighting: NATIVE_LIGHT[world],
        catcher: 0.55,
        table: shot.stand ? { min: [-60, -40, shot.stand.edge], max: [60, shot.stand.top, 80] } : undefined,
      };
      const key = stillKey(skin.data, { model: worn.model, pose: scene.pose, item: held, camera: scene.camera, lighting: scene.lighting, table: scene.table, frameWidth, frameHeight, SAMPLES });
      const blob = await keptStill(key, () => renderStill(scene, { width: frameWidth, height: frameHeight, samples: SAMPLES, signal: controller.signal }));
      if (controller.signal.aborted) return;
      url = URL.createObjectURL(blob);
      setStill({ url, pose });
    })().catch(() => {
      // No WebGL2 or float targets: Home simply has no player.
    });
    return () => {
      controller.abort();
      if (url) {
        const made = url;
        // Let the picture fade out before its URL goes.
        setTimeout(() => URL.revokeObjectURL(made), 1000);
      }
    };
  }, [worn, pose, world, room, across]);

  const next = () => {
    const following = ORDER[(ORDER.indexOf(pose) + 1) % ORDER.length];
    localStorage.setItem(POSE_KEY, following);
    setPose(following);
  };

  const shown = still && SHOTS[still.pose].home;
  // The player's height from head to box, and the whole picture's size (it reaches down over the box when they sit at it).
  const figure = still ? fitted(still.pose, height, width) : 0;
  const frame = shown ? { height: figure / Math.min(1, shown.line), width: (figure / Math.min(1, shown.line)) * shown.aspect } : null;
  return (
    <div ref={boxRef} className="native-player">
      {still && frame && room > 0 && (
        // The player's own space: hovering it (or tabbing into it) brings out what you can do with them.
        <div className="native-player-figure" style={{ height: figure, width: frame.width, left: `${PLACE[still.pose].x}%` }}>
          <AnimatePresence initial={false}>
            <m.img
              key={still.url}
              src={still.url}
              alt=""
              draggable={false}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.35 }}
              // Its top meets the room's top; the play box's edge (`line` down it) meets the room's foot.
              style={frame}
              className="native-player-still"
            />
          </AnimatePresence>
          <div className="native-player-actions">
            <button
              type="button"
              onClick={() => navigate("skins")}
              onPointerEnter={preloadSkinsPage}
              onFocus={preloadSkinsPage}
              className="ui-btn-secondary flex h-9 items-center gap-2 whitespace-nowrap px-3.5 text-[13.5px] font-semibold"
            >
              <Shirt size={16} aria-hidden="true" />
              Change skin
            </button>
            <button type="button" onClick={next} className="ui-btn-secondary flex h-9 items-center gap-2 whitespace-nowrap px-3.5 text-[13.5px] font-semibold">
              <Shuffle size={16} aria-hidden="true" />
              New pose
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
