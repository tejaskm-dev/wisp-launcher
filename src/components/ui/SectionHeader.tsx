import type { ReactNode } from "react";
import { useModern } from "../../lib/look";
import { useLookArt } from "../modern/art";

interface SectionHeaderProps {
  id: string;
  title: string;
  icon: ReactNode;
  count?: number;
  action?: ReactNode;
}

export function SectionHeader({ id, title, icon, count, action }: SectionHeaderProps) {
  const art = useLookArt();
  // Modern: small capitals, like Home's shelf heading, and a twisted cord with its knot running to the action.
  if (useModern()) {
    return (
      <header className="flex min-h-9 items-center gap-4">
        <h2 id={id} className="shrink-0 font-pixel text-[14px] font-medium uppercase tracking-[0.22em] text-cream/80">
          {title}
        </h2>
        {count !== undefined && <span className="-ml-2 shrink-0 text-[12px] font-semibold tabular-nums text-cream/45">{count}</span>}
        <span aria-hidden="true" className="flex min-w-16 flex-1 items-center opacity-85">
          <span className="ui-rope min-w-3 flex-1" />
          <img src={art.knot} alt="" draggable={false} className="ui-knot -mx-px h-[18px] w-auto" />
          <span className="ui-rope min-w-3 flex-1" />
        </span>
        {action && <div className="flex shrink-0 items-center gap-1">{action}</div>}
      </header>
    );
  }
  return (
    <header className="flex min-h-9 items-center gap-2.5">
      {icon}
      <h2 id={id} className="ui-section-title font-display text-[21px] font-bold tracking-[-0.01em]">
        {title}
      </h2>
      {count !== undefined && <span className="text-sm tabular-nums text-mute-2">{count}</span>}
      {action && <div className="ml-auto flex items-center gap-1">{action}</div>}
    </header>
  );
}
