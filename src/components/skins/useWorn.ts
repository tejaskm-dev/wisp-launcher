import { useEffect, useState } from "react";
import { getSkins } from "../../data/api";
import type { SkinModel } from "../../data/types";
import { skinSource } from "./skinSource";
import { makeDefaultSkin } from "./skinTexture";

export interface Worn {
  source: string | HTMLCanvasElement;
  model: SkinModel;
  key: string;
}

/** The skin you wear (Skins, then Wear), with its model; Wisp's own until you add one. */
export function useWorn(): Worn | null {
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
