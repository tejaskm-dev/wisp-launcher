import { Check } from "lucide-react";
import type { ReactElement } from "react";
import classicArt from "../../assets/art/hero-moon-shrine.jpg";
import azureScene from "../../assets/azure/scene.webp";
import azurePaper from "../../assets/azure/kit/paper.webp";
import azureEnd from "../../assets/azure/strip/end.webp";
import azureStrip from "../../assets/azure/strip/paper.webp";
import nativeBlock from "../../assets/native/moss/block.webp";
import nativeBlockDown from "../../assets/native/moss/block-down.webp";
import nativeButton from "../../assets/native/moss/btn.webp";
import nativePanel from "../../assets/native/moss/panel.webp";
import nativeWorld from "../../assets/native/views/river-thumb.webp";
import { MODERN_ART } from "../modern/art";
import type { Look } from "../../data/types";
import { cn } from "../../lib/cn";
import { Sparkle } from "../brand/Sparkle";

const LOOKS: { value: Look; label: string; note: string }[] = [
  { value: "modern", label: "Wisp", note: "Your world front and centre, over a living shrine scene." },
  { value: "azure", label: "Azure", note: "The same shrine under the moon: indigo paper and spirit light." },
  { value: "native", label: "Native", note: "Chunky blocks in a style you pick, over a drifting world." },
  { value: "classic", label: "Classic", note: "The dashboard: worlds, sync, servers and news on one page." },
];

const THUMBS: Record<Look, () => ReactElement> = { modern: ModernThumb, azure: AzureThumb, native: NativeThumb, classic: ClassicThumb };

/** Settings → Appearance: Wisp (stored as "modern"), Azure, Native or Classic, each shown as a small picture of itself. */
export function LookPicker({ value, compact = false, onChange }: { value: Look; /** Names only, no notes. */ compact?: boolean; onChange: (look: Look, origin: { x: number; y: number }) => void }) {
  return (
    <div role="radiogroup" aria-label="Interface" className="grid grid-cols-2 gap-3">
      {LOOKS.map((look) => {
        const chosen = look.value === value;
        return (
          <button
            key={look.value}
            type="button"
            role="radio"
            aria-checked={chosen}
            onClick={(event) => {
              if (look.value === value) return;
              // The new look opens out of the picture you clicked (its middle, from the keyboard).
              const box = event.currentTarget.getBoundingClientRect();
              const fromPointer = event.detail > 0;
              onChange(look.value, { x: fromPointer ? event.clientX : box.left + box.width / 2, y: fromPointer ? event.clientY : box.top + box.height / 3 });
            }}
            className={cn(
              "group relative flex flex-col overflow-hidden rounded-2xl border text-left transition-[border-color,transform] duration-300 ease-out-expo",
              chosen ? "border-cream/70" : "border-cream/10 hover:-translate-y-0.5 hover:border-cream/30",
            )}
          >
            <span className={cn("relative block overflow-hidden bg-ink-950", compact ? "aspect-[2/1]" : "aspect-[16/9]")}>
              {(() => {
                const Thumb = THUMBS[look.value];
                return <Thumb />;
              })()}
            </span>
            <span className={cn("flex items-start gap-2 border-t border-cream/8 bg-ink-850 px-3.5", compact ? "py-2" : "py-3")}>
              <span className="min-w-0 flex-1">
                <span className="block text-sm font-bold">{look.label}</span>
                {!compact && <span className="mt-0.5 block text-xs leading-snug text-mute">{look.note}</span>}
              </span>
              <span
                aria-hidden="true"
                className={cn(
                  "mt-0.5 grid size-5 shrink-0 place-items-center rounded-full border transition-colors",
                  chosen ? "border-cream bg-cream text-ink-900" : "border-cream/25 text-transparent",
                )}
              >
                <Check size={12} strokeWidth={3} />
              </span>
            </span>
            {chosen && <Sparkle className="absolute right-2.5 top-2.5 size-3.5 text-ember" />}
          </button>
        );
      })}
    </div>
  );
}

/** The scene, a tiny banner and a tiny parchment Play: Modern, from its own art. */
function ModernThumb() {
  return (
    <>
      <img src={MODERN_ART.scene} alt="" draggable={false} className="absolute inset-0 size-full object-cover object-[38%_50%]" />
      <span className="absolute inset-0 bg-linear-to-l from-ink-950/55 to-transparent" />
      <span className="absolute left-[6%] top-[10%] flex w-[15%] flex-col">
        <span className="block h-[66px] w-full" style={{ backgroundImage: `url(${MODERN_ART.fabric})`, backgroundSize: "100% auto" }} />
        <img src={MODERN_ART.tip} alt="" draggable={false} className="-mt-px block w-full" />
      </span>
      <span className="absolute right-[12%] top-[34%] flex w-[34%] flex-col items-center gap-1.5">
        <span className="h-1 w-[58%] rounded-full bg-cream/55" />
        <span className="h-2 w-full rounded-full bg-cream/85" />
        <img src={MODERN_ART.play} alt="" draggable={false} className="mt-1.5 block w-[78%]" />
      </span>
      <span className="absolute inset-x-[26%] bottom-[8%] flex gap-1">
        {[0, 1, 2].map((index) => (
          <span key={index} className={cn("h-3 flex-1 rounded-[3px] border bg-ink-950/70", index === 0 ? "border-cream/60" : "border-cream/15")} />
        ))}
      </span>
    </>
  );
}

/** The moonlit shrine, a tiny washi banner and a tiny torn-paper Play: Azure, from its own art. */
function AzureThumb() {
  return (
    <>
      <img src={azureScene} alt="" draggable={false} className="absolute inset-0 size-full object-cover object-[38%_50%]" />
      <span className="absolute inset-0 bg-linear-to-l from-ink-950/55 to-transparent" />
      <span className="absolute left-[7%] top-[12%] flex w-[11%] flex-col">
        <span className="block h-[58px] w-full" style={{ backgroundImage: `url(${azureStrip})`, backgroundSize: "100% auto" }} />
        <img src={azureEnd} alt="" draggable={false} className="-mt-px block w-full" />
      </span>
      <span className="absolute right-[12%] top-[34%] flex w-[34%] flex-col items-center gap-1.5">
        <span className="h-1 w-[58%] rounded-full bg-cream/55" />
        <span className="h-2 w-full rounded-full bg-cream/85" />
        <span
          className="mt-1.5 block h-[22px] w-[78%]"
          style={{ borderStyle: "solid", borderColor: "transparent", borderImage: `url(${azurePaper}) 30 40 fill / 6px 8px stretch`, backgroundImage: "var(--paint-border-image)" }}
        />
      </span>
    </>
  );
}

/** A world picture, a column of blocks and a dock with a block Play: Native in its default style. */
function NativeThumb() {
  return (
    <>
      <img src={nativeWorld} alt="" draggable={false} className="absolute inset-0 size-full object-cover" />
      <span className="absolute left-[5%] top-[14%] flex flex-col gap-[5px]">
        {[0, 1, 2, 3, 4].map((index) => (
          <img key={index} src={index === 0 ? nativeBlockDown : nativeBlock} alt="" draggable={false} className="block size-[15px]" />
        ))}
      </span>
      <span
        className="absolute inset-x-[16%] bottom-[12%] flex h-[30%] items-center justify-between gap-2 bg-ink-950/70 px-[5%]"
        style={{ borderStyle: "solid", borderColor: "transparent", borderImage: `url(${nativePanel}) 84 99 / 8.7px 10.3px round` }}
      >
        <span className="flex flex-1 flex-col gap-1">
          <span className="h-1 w-[40%] bg-cream/55" />
          <span className="h-2 w-[80%] bg-cream/85" />
        </span>
        <img src={nativeButton} alt="" draggable={false} className="block h-[46%] w-[38%] object-fill" />
      </span>
    </>
  );
}

/** A sidebar, the hero card and a row of cards: Classic in outline. */
function ClassicThumb() {
  return (
    <span className="absolute inset-0 flex bg-ink-900">
      <span className="flex w-[22%] flex-col gap-1.5 border-r border-cream/6 bg-ink-950 p-2">
        <span className="h-2 w-[70%] rounded-full bg-cream/70" />
        <span className="mt-1 h-2.5 w-full rounded-full bg-cream" />
        {[0, 1, 2, 3].map((index) => (
          <span key={index} className="h-1.5 w-[75%] rounded-full bg-cream/15" />
        ))}
      </span>
      <span className="flex flex-1 flex-col gap-1.5 p-2">
        <span className="h-2.5 w-[55%] rounded-full bg-ink-750" />
        <span className="relative h-[52%] overflow-hidden rounded-md">
          <img src={classicArt} alt="" draggable={false} className="absolute inset-0 size-full object-cover" />
        </span>
        <span className="flex flex-1 gap-1.5">
          {[0, 1, 2].map((index) => (
            <span key={index} className="flex-1 rounded-md bg-ink-750" />
          ))}
        </span>
      </span>
    </span>
  );
}
