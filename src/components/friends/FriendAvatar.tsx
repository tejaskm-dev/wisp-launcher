import type { PresenceTone } from "../../lib/friends";
import { cn } from "../../lib/cn";

const DOT: Record<PresenceTone, string> = {
  hosting: "bg-ember",
  playing: "bg-moss",
  online: "bg-sky",
  away: "bg-amber",
  busy: "bg-coral",
  offline: "bg-transparent ring-[2px] ring-inset ring-mute-2",
};

const SIZES = {
  sm: { box: "size-8", text: "text-sm", dot: "size-3 border-2" },
  md: { box: "size-10", text: "text-base", dot: "size-3.5 border-[2.5px]" },
  lg: { box: "size-12", text: "text-lg", dot: "size-4 border-[3px]" },
  xl: { box: "size-24", text: "text-4xl", dot: "size-6 border-4" },
} as const;

/**
 * A friend's face in the ghost's outline (the rounded tile whose tail flicks out at the corner),
 * pixel-sharp, with a dot for what they're up to. No face: their initial.
 */
export function FriendAvatar({ face, name, tone, size = "md", ring = "border-ink-800", className }: { face: string | null; name: string; tone?: PresenceTone; size?: keyof typeof SIZES; ring?: string; className?: string }) {
  const sized = SIZES[size];
  return (
    <span className={cn("relative inline-block shrink-0", sized.box, className)}>
      {face ? (
        <img src={face} alt="" draggable={false} className={cn("ghost-shape block bg-ink-700 object-cover [image-rendering:pixelated]", sized.box)} />
      ) : (
        <span aria-hidden="true" className={cn("ghost-shape grid place-items-center bg-cream/10 font-display font-bold text-cream-300", sized.box, sized.text)}>
          {name.trim().charAt(0).toUpperCase() || "?"}
        </span>
      )}
      {tone && tone !== "offline" && <span aria-hidden="true" className={cn("absolute -bottom-0.5 -left-0.5 rounded-full", ring, sized.dot, DOT[tone])} />}
    </span>
  );
}

/** The dot alone, for menus and labels. */
export function PresenceDot({ tone, className }: { tone: PresenceTone; className?: string }) {
  return <span aria-hidden="true" className={cn("inline-block size-2.5 shrink-0 rounded-full", DOT[tone], className)} />;
}
