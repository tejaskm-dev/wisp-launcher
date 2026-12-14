// Things players hold in Wisp's renders. Each is Wisp's own, generated as a picture and built from
// blocks, one for each of its pixels, the way the game draws held items.

import duskCleaver from "../../assets/items/dusk-cleaver.png";
import type { Item } from "./rig";

export type ItemName = "duskCleaver";

interface ItemPicture extends Omit<Item, "sprite"> {
  src: string;
}

const ITEMS: Record<ItemName, ItemPicture> = {
  // A broad indigo blade with a gold edge and a red guard.
  duskCleaver: { src: duskCleaver, grip: [3, 19], tip: [20, 0], pixel: 0.5, depth: 2 },
};

const loaded = new Map<ItemName, Promise<Item>>();

/** The item, its picture read once and kept. */
export function loadItem(name: ItemName): Promise<Item> {
  let item = loaded.get(name);
  if (!item) {
    const { src, ...rest } = ITEMS[name];
    item = (async () => {
      const image = new Image();
      image.src = src;
      await image.decode();
      const canvas = document.createElement("canvas");
      canvas.width = image.naturalWidth;
      canvas.height = image.naturalHeight;
      const context = canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D;
      context.drawImage(image, 0, 0);
      return { ...rest, sprite: context.getImageData(0, 0, canvas.width, canvas.height) };
    })();
    item.catch(() => loaded.delete(name));
    loaded.set(name, item);
  }
  return item;
}
