import { AnimatePresence, m } from "motion/react";
import { cn } from "../../../lib/cn";
import { easeOutExpo } from "../../../lib/motion";
import { Sparkle } from "../../brand/Sparkle";
import { Button } from "../../ui/Button";
import { AlbumBar, CardActions, CardNotes, CardPicture, growLabel, LeftOff, useKeepInView, wheelSideways, type AlbumProps } from "./parts";
import { blockName, factsOf, shortWhen } from "./words";
import "./album.css";

/**
 * Classic's album: one big, quiet picture, titled like a film, with the rest of the days as frames
 * underneath. The frame you're on is wider than its neighbours.
 */
export function ClassicAlbum({ cards, card, index, select, path, caption, nextPicture, growing, grow, now, tabs }: AlbumProps) {
  const strip = useKeepInView(index);
  const facts = factsOf(card);
  const { tally } = card;
  return (
    <div className="flex flex-col gap-4">
      <AlbumBar tabs={tabs}>
        <CardActions card={card} path={path} caption={caption}>
          {grow && (
            <Button variant="secondary" onClick={grow}>
              {growLabel(growing)}
            </Button>
          )}
        </CardActions>
      </AlbumBar>

      <div className="album-film relative overflow-hidden rounded-[28px] bg-ink-800">
        <CardPicture card={card} path={path} width={1920} className="absolute inset-0" />
        <div aria-hidden="true" className="absolute inset-0 bg-[linear-gradient(to_top,rgb(14_13_12/0.94),rgb(14_13_12/0.72)_24%,rgb(14_13_12/0.34)_44%,transparent_68%)]" />
        {nextPicture && <button type="button" aria-label="Next picture of that day" onClick={nextPicture} className="absolute inset-0" />}
        <AnimatePresence mode="wait" initial={false}>
          <m.div
            key={growing ? "growing" : card.key}
            initial={{ opacity: 0, y: 14 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, transition: { duration: 0.12 } }}
            transition={{ duration: 0.55, ease: easeOutExpo }}
            className="pointer-events-none absolute inset-x-0 bottom-0 flex flex-wrap items-end justify-between gap-x-10 gap-y-4 px-8 pb-7 *:pointer-events-auto"
          >
            <div className="min-w-0 max-w-[60%]">
              <p className="font-serif text-[clamp(22px,2vw,30px)] italic leading-tight text-cream-200">{caption}</p>
              <h2 className="flex items-start gap-3 font-display text-[clamp(34px,4.4vw,68px)] font-bold leading-[1.02] tracking-[-0.03em]">
                <span className="min-w-0 break-words">{card.title}</span>
                <Sparkle className="mt-2 size-5 shrink-0 text-ember" />
              </h2>
              {facts.length > 0 && !growing && (
                <ul className="mt-3.5 flex flex-wrap gap-x-5 gap-y-1.5 text-sm font-semibold text-cream-200">
                  {facts.map((fact) => (
                    <li key={fact.line} className="flex items-center gap-2">
                      <img src={fact.icon} alt="" className="size-5" />
                      {fact.line}
                    </li>
                  ))}
                </ul>
              )}
            </div>
            {!growing && (
              <div className="flex w-[min(34%,400px)] min-w-[240px] flex-col gap-2 text-cream">
                <CardNotes card={card} noteClassName="font-serif text-[22px] italic leading-[1.25]" />
                <div className="flex flex-col gap-0.5 text-[13px] text-cream-300">
                  {tally?.mostMined && <p>Mostly {blockName(tally.mostMined)}.</p>}
                  {(tally?.advancements?.length ?? 0) > 0 && <p>Earned {tally?.advancements?.join(", ")}.</p>}
                  <LeftOff card={card} />
                </div>
              </div>
            )}
          </m.div>
        </AnimatePresence>
        {growing && (
          <span aria-hidden="true" className="absolute inset-x-0 bottom-0 h-1 bg-cream/15">
            <span className="block h-full bg-ember transition-[width] duration-700 ease-out-expo" style={{ width: `${((growing.at + 1) / growing.of) * 100}%` }} />
          </span>
        )}
      </div>

      <div ref={strip} onWheel={wheelSideways} className="no-scrollbar relative flex gap-2.5 overflow-x-auto pb-1">
        {cards.map((one, at) => (
          <button key={one.key} type="button" aria-current={at === index} aria-label={`${one.title}, ${shortWhen(one.at, now)}`} title={one.title} onClick={() => select(at)} className="group flex shrink-0 flex-col gap-2 text-left">
            <CardPicture card={one} path={one.pictures[0]?.path ?? null} width={480} className={cn("relative h-[92px] rounded-[16px] transition-[width,filter] duration-500 ease-out-expo", at === index ? "w-[190px]" : "w-[96px] brightness-[0.6] group-hover:brightness-90")} />
            <span className={cn("px-1 text-[13px] transition-colors", at === index ? "font-bold text-cream" : "font-medium text-mute group-hover:text-cream-300")}>{shortWhen(one.at, now)}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
