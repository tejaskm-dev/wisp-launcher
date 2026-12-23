import type { CollectionProject, Loader } from "../../data/types";
import { compatibleLoaders } from "../install/compat";

const LOADERS: Loader[] = ["fabric", "neoforge", "forge", "quilt"];

const newer = (a: string, b: string) => {
  const [left, right] = [a, b].map((version) => version.split(".").map(Number));
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const difference = (left[index] ?? 0) - (right[index] ?? 0);
    if (difference !== 0) return difference > 0;
  }
  return false;
};

/** Whether a project has builds for a loader and Minecraft version. */
export const runsOn = (project: CollectionProject, loader: Loader, gameVersion: string) =>
  project.gameVersions.includes(gameVersion) && (compatibleLoaders(loader, project.projectType) ?? []).some((candidate) => project.loaders.includes(candidate));

/** The loader and Minecraft release most of a collection runs on; the newest of equals. */
export function bestHome(projects: CollectionProject[]): { loader: Loader; gameVersion: string; fits: number } | null {
  const releases = new Set(projects.flatMap((project) => project.gameVersions).filter((version) => /^\d+(\.\d+)+$/.test(version)));
  let best: { loader: Loader; gameVersion: string; fits: number } | null = null;
  for (const loader of LOADERS) {
    for (const gameVersion of releases) {
      const fits = projects.filter((project) => runsOn(project, loader, gameVersion)).length;
      if (fits > 0 && (!best || fits > best.fits || (fits === best.fits && loader === best.loader && newer(gameVersion, best.gameVersion)))) best = { loader, gameVersion, fits };
    }
  }
  return best;
}
