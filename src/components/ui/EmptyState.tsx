import { m } from "motion/react";
import type { ReactNode } from "react";
import { useModern } from "../../lib/look";
import { fadeUp } from "../../lib/motion";
import { useLookArt, type GhostPose } from "../modern/art";

interface EmptyStateProps {
  art?: ReactNode;
  /** In the Modern look, the ghost's pose that stands in for `art`. */
  pose?: GhostPose;
  title: string;
  body: ReactNode;
  actions?: ReactNode;
}

/** A page-level "nothing here yet" panel. */
export function EmptyState({ art, pose, title, body, actions }: EmptyStateProps) {
  const modern = useModern();
  const { poses } = useLookArt();
  return (
    <m.div
      variants={fadeUp}
      className="ui-empty group flex flex-col items-center gap-4 rounded-[26px] border border-dashed border-cream/15 bg-cream/2 px-8 py-14 text-center"
    >
      {modern && pose ? <img src={poses[pose]} alt="" draggable={false} className="ghost-pose -mb-1 h-[136px] w-auto" /> : art}
      <h2 className="font-display text-2xl font-bold tracking-[-0.01em]">{title}</h2>
      <p className="max-w-md text-[15px] leading-relaxed text-mute">{body}</p>
      {actions && <div className="mt-2 flex flex-wrap justify-center gap-2.5">{actions}</div>}
    </m.div>
  );
}
