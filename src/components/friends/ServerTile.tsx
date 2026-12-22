import { Server } from "lucide-react";
import type { ServerChatSummary } from "../../data/types";
import { cn } from "../../lib/cn";
import { isServerUp } from "../../lib/friends";

const SIZES = {
  sm: { box: "size-8", icon: 15, dot: "size-3 border-2" },
  md: { box: "size-10", icon: 18, dot: "size-3.5 border-[2.5px]" },
  xl: { box: "size-24", icon: 40, dot: "size-6 border-4" },
} as const;

/** A server where a friend's face would be: the same outline, with a dot while it's up (amber on its way up). */
export function ServerTile({ server, size = "md", ring = "border-ink-800" }: { server: ServerChatSummary; size?: keyof typeof SIZES; ring?: string }) {
  const sized = SIZES[size];
  const up = isServerUp(server);
  const starting = server.state === "starting" && !server.playing;
  return (
    <span className={cn("relative inline-block shrink-0", sized.box)}>
      <span aria-hidden="true" className={cn("ghost-shape grid place-items-center", sized.box, up ? "bg-moss/15 text-moss-soft" : "bg-cream/10 text-mute")}>
        <Server size={sized.icon} />
      </span>
      {up && <span aria-hidden="true" className={cn("absolute -bottom-0.5 -left-0.5 rounded-full", ring, sized.dot, starting ? "bg-amber" : "bg-moss")} />}
    </span>
  );
}
