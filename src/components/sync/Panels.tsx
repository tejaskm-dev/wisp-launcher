import { ArrowDown, ArrowUp, CheckCheck, ChevronDown, CircleCheck, CloudOff, CopyPlus, History, Laptop, Monitor, MonitorSmartphone, Power, TriangleAlert, Wrench, type LucideIcon } from "lucide-react";
import { useId, useState } from "react";
import type { Settings, SyncEvent, SyncOverview, SyncPrefs } from "../../data/types";
import { cn } from "../../lib/cn";
import { timeAgo } from "../../lib/format";
import { Sparkle } from "../brand/Sparkle";
import { Button } from "../ui/Button";
import { Panel } from "../ui/Page";
import { Toggle } from "../ui/Toggle";
import { describeChoices, placeOf, WHAT_SYNCS } from "./describe";
import { QuietButton, SURFACE } from "./parts";

// ── What sync did lately ──

const EVENT: Record<SyncEvent["kind"], { icon: LucideIcon; tone: string }> = {
  sent: { icon: ArrowUp, tone: "text-amber" },
  brought: { icon: ArrowDown, tone: "text-sky" },
  settled: { icon: CheckCheck, tone: "text-moss" },
  "kept-both": { icon: CopyPlus, tone: "text-moss" },
  repaired: { icon: Wrench, tone: "text-moss" },
  finished: { icon: CircleCheck, tone: "text-moss" },
  restored: { icon: History, tone: "text-cream-300" },
  removed: { icon: CloudOff, tone: "text-mute" },
  problem: { icon: TriangleAlert, tone: "text-coral" },
};
const EVENTS_SHOWN = 5;

export function Lately({ log, now }: { log: SyncEvent[]; now: number }) {
  const [all, setAll] = useState(false);
  if (log.length === 0) return null;
  const shown = all ? log : log.slice(0, EVENTS_SHOWN);
  return (
    <Panel title="What sync did lately" className="sync-surface">
      <ul className="mt-2 flex flex-col">
        {shown.map((event, index) => {
          const look = EVENT[event.kind] ?? EVENT.finished;
          return (
            <li key={`${event.at}-${index}`} className="flex items-start gap-3 py-2 text-sm leading-relaxed">
              <look.icon size={15} strokeWidth={2.4} className={cn("mt-1 shrink-0", look.tone)} aria-hidden="true" />
              <span className="min-w-0 flex-1 text-cream-300">{event.text}</span>
              <span className="mt-0.5 shrink-0 text-xs text-mute">{timeAgo(event.at, now)}</span>
            </li>
          );
        })}
      </ul>
      {log.length > shown.length && (
        <QuietButton className="mt-2" onClick={() => setAll(true)}>
          Show {log.length - shown.length} more
        </QuietButton>
      )}
    </Panel>
  );
}

// ── Choices made once ──

const STAYS_LOCAL = ["Resolution and fullscreen", "Render distance", "Graphics, smooth lighting and particles", "GUI scale and brightness", "Sodium, Iris and Distant Horizons settings"];

/** What syncs and what doesn't: closed, since it's chosen once, with the choice in its line. */
export function Choices({ settings, onChange }: { settings: Settings | null; onChange: (patch: Partial<SyncPrefs>) => void }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  return (
    <section aria-labelledby={`${id}-title`} className={SURFACE}>
      <h2 className="ui-panel-title font-display text-[19px] font-bold tracking-[-0.01em]">
        <button type="button" aria-expanded={open} aria-controls={open ? `${id}-body` : undefined} onClick={() => setOpen((value) => !value)} className="group flex w-full items-center gap-4 rounded-xl text-left">
          <span className="flex min-w-0 flex-1 flex-col">
            <span id={`${id}-title`}>What syncs</span>
            <span className="mt-0.5 font-sans text-[13px] font-normal leading-relaxed tracking-normal text-mute">{settings ? `${describeChoices(settings.sync)}. Each computer chooses for itself.` : "Each computer chooses for itself."}</span>
          </span>
          <span className="flex shrink-0 items-center gap-1.5 font-sans text-[13px] font-bold tracking-normal text-cream-300 transition-colors group-hover:text-cream">
            {open ? "Close" : "Change"}
            <ChevronDown size={16} className={cn("transition-transform duration-300", open && "rotate-180")} aria-hidden="true" />
          </span>
        </button>
      </h2>
      {open && settings && (
        <div id={`${id}-body`} className="animate-card-in">
          <div className="mt-3 divide-y divide-cream/7">
            {WHAT_SYNCS.map((item) => (
              <Toggle key={item.key} label={item.label} description={item.description} checked={settings.sync[item.key]} onChange={(value) => onChange({ [item.key]: value })} />
            ))}
          </div>
          <h3 className="mt-5 text-[15px] font-bold">When a world changed on two computers</h3>
          <Toggle
            label="Settle it for me"
            description={
              settings.sync.settleConflicts
                ? "The copy played last wins, and Wisp says so. The other isn't lost: it stays as a restore point on the computer it was played on."
                : "Wisp asks which copy to keep (or keep both) before you play it."
            }
            checked={settings.sync.settleConflicts}
            onChange={(settleConflicts) => onChange({ settleConflicts })}
          />
          <h3 className="mt-4 text-[15px] font-bold">Stays on each computer</h3>
          <p className="mt-0.5 text-[13px] leading-relaxed text-mute">These depend on its screen and graphics, so every computer keeps its own.</p>
          <ul className="mt-2.5 grid gap-x-6 gap-y-2 @lg:grid-cols-2">
            {STAYS_LOCAL.map((item) => (
              <li key={item} className="flex items-center gap-2.5 text-[13px] text-cream-300">
                <Sparkle className="size-2.5 shrink-0 text-ember" />
                {item}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}

// ── Computers ──

export function Computers({ overview, now }: { overview: SyncOverview; now: number }) {
  return (
    <Panel title="Your computers" icon={<MonitorSmartphone size={19} aria-hidden="true" />} className="sync-surface">
      <ul className="mt-3 flex flex-col gap-2">
        {overview.devices.map((device) => {
          const Icon = device.os === "macOS" ? Laptop : Monitor;
          const playing = device.playing.length > 0;
          return (
            <li key={device.id} className="ui-well flex items-center gap-3 rounded-2xl bg-cream/4 p-3">
              <span className="relative grid size-9 shrink-0 place-items-center rounded-xl bg-cream/8 text-cream-300">
                <Icon size={18} aria-hidden="true" />
                {playing && <span aria-hidden="true" className="absolute -right-0.5 -top-0.5 size-2.5 rounded-full bg-moss ring-2 ring-ink-800" />}
              </span>
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="truncate text-sm font-bold">{device.name}</span>
                <span className="text-xs leading-relaxed text-cream-400">
                  {device.this ? "This one" : playing ? `Playing ${device.playing.join(", ")}` : `Last seen ${timeAgo(device.seen, now)}`}
                  {device.os && ` · ${device.os}`}
                </span>
              </span>
            </li>
          );
        })}
      </ul>
      {overview.devices.length <= 1 && (
        <p className="mt-3 text-[13px] leading-relaxed text-mute">To add another, open Wisp there and turn on Cloud sync with {placeOf(overview.folder)}. Your worlds and instances come across by themselves.</p>
      )}
    </Panel>
  );
}

export function TurnOff({ disabled, onAsk }: { disabled: boolean; onAsk: () => void }) {
  return (
    <Panel title="Turn off sync" description="Deletes nothing. Your worlds stay on this computer, and the folder stays in the cloud." className="sync-surface">
      <Button variant="secondary" icon={Power} className="mt-2" disabled={disabled} onClick={onAsk}>
        Turn off here
      </Button>
    </Panel>
  );
}
