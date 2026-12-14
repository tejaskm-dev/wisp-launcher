import backdrop from "../../assets/modern/backdrop.webp";
import clouds from "../../assets/modern/clouds.webp";
import eyeL from "../../assets/modern/eyeL.webp";
import eyeR from "../../assets/modern/eyeR.webp";
import fabric from "../../assets/modern/fabric.webp";
import ghost from "../../assets/modern/ghost.webp";
import ghostBook from "../../assets/modern/ghosts/book.webp";
import ghostCrate from "../../assets/modern/ghosts/crate.webp";
import ghostLantern from "../../assets/modern/ghosts/lantern.webp";
import ghostMap from "../../assets/modern/ghosts/map.webp";
import ghostPair from "../../assets/modern/ghosts/pair.webp";
import ghostSleep from "../../assets/modern/ghosts/sleep.webp";
import ghostTea from "../../assets/modern/ghosts/tea.webp";
import ghostWave from "../../assets/modern/ghosts/wave.webp";
import knot from "../../assets/modern/kit/knot.webp";
import lanternOff from "../../assets/modern/kit/lantern-off.webp";
import lanternOn from "../../assets/modern/kit/lantern-on.webp";
import wordmark from "../../assets/modern/logo/wordmark.webp";
import moss from "../../assets/modern/moss.webp";
import petal1 from "../../assets/modern/petal1.webp";
import petal2 from "../../assets/modern/petal2.webp";
import petal3 from "../../assets/modern/petal3.webp";
import petal4 from "../../assets/modern/petal4.webp";
import petal5 from "../../assets/modern/petal5.webp";
import play from "../../assets/modern/play.webp";
import rod from "../../assets/modern/rod.webp";
import scene from "../../assets/modern/scene.webp";
import shutL from "../../assets/modern/shutL.webp";
import shutR from "../../assets/modern/shutR.webp";
import tag from "../../assets/modern/tag.webp";
import tassel from "../../assets/modern/tassel.webp";
import tip from "../../assets/modern/tip.webp";
import azureBackdrop from "../../assets/azure/backdrop.webp";
import azureClouds from "../../assets/azure/clouds.webp";
import azureGhost from "../../assets/azure/ghost.webp";
import azureBook from "../../assets/azure/ghosts/book.webp";
import azureCrate from "../../assets/azure/ghosts/crate.webp";
import azureLantern from "../../assets/azure/ghosts/lantern.webp";
import azureMap from "../../assets/azure/ghosts/map.webp";
import azurePair from "../../assets/azure/ghosts/pair.webp";
import azureSleep from "../../assets/azure/ghosts/sleep.webp";
import azureTea from "../../assets/azure/ghosts/tea.webp";
import azureWave from "../../assets/azure/ghosts/wave.webp";
import azureFlameOff from "../../assets/azure/kit/flame-off.webp";
import azureFlameOn from "../../assets/azure/kit/flame-on.webp";
import azureKnot from "../../assets/azure/kit/knot.webp";
import azureWordmark from "../../assets/azure/logo/wordmark.webp";
import azurePetal1 from "../../assets/azure/petal1.webp";
import azurePetal2 from "../../assets/azure/petal2.webp";
import azurePetal3 from "../../assets/azure/petal3.webp";
import azurePetal4 from "../../assets/azure/petal4.webp";
import azurePetal5 from "../../assets/azure/petal5.webp";
import azureScene from "../../assets/azure/scene.webp";
import nativeWordmark from "../../assets/native/logo/wordmark.webp";
import { useLook } from "../../lib/look";

/** The Modern look's art: generated pictures, cut into pieces (see src/assets/modern). */
export const MODERN_ART = {
  scene,
  /** The scene, small and blurred: the warm glow behind every page but Home. */
  backdrop,
  clouds,
  ghost,
  eyeL,
  eyeR,
  shutL,
  shutR,
  rod,
  fabric,
  tip,
  tassel,
  tag,
  play,
  moss,
  petals: [petal1, petal2, petal3, petal4, petal5],
};


/** Wisp's wordmark in the Wisp look: the name in voxel letters, the moon and torii behind it. */
export const MODERN_LOGO = { wordmark, ratio: 240 / 112 };

/** The kit's pieces that sit in the page as pictures (the rest are drawn by kit.css). */
export const KIT_ART = { lanternOff, lanternOn, knot };

/** The ghost's poses, for empty pages: what it's up to says what the page is waiting for. */
export const GHOST_POSES = {
  /** Holding up its lantern, looking: nothing found. */
  search: ghostLantern,
  /** Asleep on a cushion: nothing happening. */
  sleep: ghostSleep,
  /** Carrying a crate: nothing installed yet. */
  crate: ghostCrate,
  /** Reading: nothing written yet. */
  book: ghostBook,
  /** Waving hello. */
  wave: ghostWave,
  /** Reading a map: no worlds yet, or something that's gone missing. */
  map: ghostMap,
  /** Two ghosts, friends. */
  pair: ghostPair,
  /** A cup of tea: all caught up. */
  tea: ghostTea,
};
export type GhostPose = keyof typeof GHOST_POSES;

/** The scene picture's size: everything placed on it is in percentages of this. */
export const SCENE_SIZE = { width: 1672, height: 941 };

/**
 * Azure: the same shrine, ghost and kit in cold moonlight (src/assets/azure). The scene keeps Wisp's
 * layout exactly, so the lanterns, ghost and parallax line up without new numbers.
 */
const AZURE = {
  scene: azureScene,
  backdrop: azureBackdrop,
  clouds: azureClouds,
  ghost: azureGhost,
  petals: [azurePetal1, azurePetal2, azurePetal3, azurePetal4, azurePetal5],
  wordmark: azureWordmark,
  wordmarkRatio: 473 / 224,
  /** The toggle's knob: a spirit flame, dim and lit. */
  knobOff: azureFlameOff,
  knobOn: azureFlameOn,
  /** The knot on a section heading's cord. */
  knot: azureKnot,
  poses: {
    search: azureLantern,
    sleep: azureSleep,
    crate: azureCrate,
    book: azureBook,
    wave: azureWave,
    map: azureMap,
    pair: azurePair,
    tea: azureTea,
  } satisfies Record<GhostPose, string>,
};

const WISP: typeof AZURE = {
  scene,
  backdrop,
  clouds,
  ghost,
  petals: MODERN_ART.petals,
  wordmark,
  wordmarkRatio: MODERN_LOGO.ratio,
  knobOff: lanternOff,
  knobOn: lanternOn,
  knot,
  poses: GHOST_POSES,
};

/**
 * Native has no shrine scene: its window is a world picture (NativeWorld) and its pieces come from the
 * button style you pick (native.css), so only its wordmark is its own here; the ghost's poses stay Wisp's.
 */
const NATIVE: typeof AZURE = { ...WISP, wordmark: nativeWordmark, wordmarkRatio: 477 / 224 };

/** The scene, ghost and pieces for the look that's on: Azure's moonlit set, Native's, or Wisp's own. */
export function useLookArt(): typeof AZURE {
  const look = useLook();
  return look === "azure" ? AZURE : look === "native" ? NATIVE : WISP;
}
