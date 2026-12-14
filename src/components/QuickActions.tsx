import { Box, ChevronRight, Compass, Download, Link2, Zap, type LucideIcon } from "lucide-react";
import { m } from "motion/react";
import { cn } from "../lib/cn";
import { useModern } from "../lib/look";
import { fadeUp, rise } from "../lib/motion";
import { PixelIcon, type PixelIconName } from "./modern/PixelIcon";
import { SectionHeader } from "./ui/SectionHeader";

export type QuickActionId = "import" | "instance" | "modpacks" | "link";

/** The same actions' pixel icons, in the Wisp look. */
const PIXEL: Record<QuickActionId, PixelIconName> = { import: "download", instance: "crate", modpacks: "compass", link: "link" };

const ACTIONS: { id: QuickActionId; label: string; hint: string; icon: LucideIcon; tone: string }[] = [
  { id: "import", label: "Import from another launcher", hint: "Official, Prism, Modrinth, CurseForge", icon: Download, tone: "bg-cream/8 text-cream" },
  { id: "instance", label: "New instance", hint: "Pick a version and mod loader", icon: Box, tone: "bg-sky/10 text-sky" },
  { id: "modpacks", label: "Browse modpacks", hint: "From Modrinth", icon: Compass, tone: "bg-amber/10 text-amber-soft" },
  { id: "link", label: "Link another computer", hint: "Your worlds follow you there", icon: Link2, tone: "bg-moss/10 text-moss-soft" },
];

export function QuickActions({ onAction }: { onAction: (id: QuickActionId) => void }) {
  if (useModern()) return <QuickTiles onAction={onAction} />;
  return (
    <m.section variants={rise} aria-labelledby="actions-title" className="flex flex-col gap-3.5">
      <SectionHeader id="actions-title" title="Quick actions" icon={<Zap size={18} strokeWidth={2} className="text-ember" aria-hidden="true" />} />
      <ul className="flex flex-col gap-2">
        {ACTIONS.map((action) => {
          const Icon = action.icon;
          return (
            <m.li key={action.id} variants={fadeUp}>
              <button
                type="button"
                onClick={() => onAction(action.id)}
                className="wisp-surface lit group flex w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left transition-colors duration-200 hover:bg-ink-750"
              >
                <span className={cn("grid size-9 shrink-0 place-items-center rounded-xl transition-transform duration-300 ease-out-expo group-hover:scale-110", action.tone)}>
                  <Icon size={18} strokeWidth={1.9} aria-hidden="true" />
                </span>
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate text-[15px] font-semibold">{action.label}</span>
                  <span className="truncate text-xs text-mute">{action.hint}</span>
                </span>
                <ChevronRight size={16} className="shrink-0 text-mute-2 transition-transform duration-300 group-hover:translate-x-1 group-hover:text-cream" aria-hidden="true" />
              </button>
            </m.li>
          );
        })}
      </ul>
    </m.section>
  );
}

/** Modern: the four actions as a row of tiles, each icon in lantern light, the name in serif. */
function QuickTiles({ onAction }: { onAction: (id: QuickActionId) => void }) {
  return (
    <m.section variants={rise} aria-labelledby="actions-title" className="flex flex-col gap-3.5">
      <SectionHeader id="actions-title" title="Quick actions" icon={null} />
      <ul className="grid grid-cols-2 gap-3 xl:grid-cols-4">
        {ACTIONS.map((action) => {
          return (
            <m.li key={action.id} variants={fadeUp} className="flex">
              <button
                type="button"
                onClick={() => onAction(action.id)}
                className="wisp-card group flex w-full flex-col items-start gap-4 p-4 text-left transition-transform duration-500 ease-out-expo hover:-translate-y-1"
              >
                <span className="flex w-full items-center justify-between">
                  <span className="grid size-11 place-items-center rounded-full bg-amber/10 text-amber-soft shadow-[0_0_24px_-6px_rgba(240,160,75,0.45)] transition-[box-shadow,transform] duration-500 ease-out-expo group-hover:scale-105 group-hover:shadow-[0_0_30px_-4px_rgba(240,160,75,0.7)]">
                    <PixelIcon name={PIXEL[action.id]} size={24} />
                  </span>
                  <ChevronRight size={16} className="text-cream/35 transition-[transform,color] duration-300 group-hover:translate-x-0.5 group-hover:text-cream" aria-hidden="true" />
                </span>
                <span className="flex min-w-0 flex-col gap-1">
                  <span className="font-display text-[19px] leading-tight text-cream">{action.label}</span>
                  <span className="text-[12.5px] leading-snug text-mute">{action.hint}</span>
                </span>
              </button>
            </m.li>
          );
        })}
      </ul>
    </m.section>
  );
}
