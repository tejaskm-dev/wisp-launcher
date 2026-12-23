import { createContext, useContext } from "react";
import type { Look } from "../data/types";

/** Which interface Wisp wears (Settings > Appearance). The app always says which; Classic is only what stands here without it. */
export const LookContext = createContext<Look>("classic");

/**
 * True in the looks built on Wisp's kit (Wisp, Azure and Native), for the few parts that change
 * shape and not just style (see modern/kit.css). They share the kit's shapes; each dresses them in
 * its own art (modern/azure.css, modern/native.css).
 */
export function useModern(): boolean {
  return useContext(LookContext) !== "classic";
}

/** The look itself, for the parts that differ between Wisp, Azure and Native. */
export function useLook(): Look {
  return useContext(LookContext);
}
