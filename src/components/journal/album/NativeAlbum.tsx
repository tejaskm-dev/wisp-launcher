import { AnimatePresence, m } from "motion/react";
import { cn } from "../../../lib/cn";
import { Button } from "../../ui/Button";
import { AlbumBar, CardActions, CardNotes, CardPicture, growLabel, LeftOff, useKeepInView, wheelSideways, type AlbumProps } from "./parts";
import { blockName, factsOf, shortWhen } from "./words";
import "./album.css";

/**
 * Native's album: the day as you'd see it in the game. The picture fills the view in a frame of the
 * style's own blocks, the numbers are a scoreboard at the side, notes are lines of chat, and the
 * other days sit in the hotbar with their name over it.
 */
export function NativeAlbum({ cards, card, index, select, path, caption, nextPicture, growing, grow, now, tabs }: AlbumProps) {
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

      <div className="album-view relative">
        <div className="absolute inset-[10px] overflow-hidden">
          <CardPicture card={card} path={path} width={1920} className="absolute inset-0" />
          <div aria-hidden="true" className="absolute inset-x-0 bottom-0 h-1/2 bg-linear-to-t from-black/55 to-transparent" />
          {nextPicture && <button type="button" aria-label="Next picture of that day" onClick={nextPicture} className="absolute inset-0" />}

          {facts.length > 0 && !growing && (
            <m.dl key={card.key} initial={{ opacity: 0 }} animate={{ opacity: 1 }} className="album-hud absolute right-[14px] top-[20%] min-w-[190px] bg-black/50 text-[15px] text-white">
              <div className="bg-black/30 px-3 py-1 text-center font-display">{caption.split(",")[0]}</div>
              {facts.map((fact) => (
                <div key={fact.line} className="flex items-center gap-2 px-3 py-[3px]">
                  <img src={fact.icon} alt="" className="size-[18px]" />
                  <dt className="flex-1 pr-5">{fact.label}</dt>
                  <dd className="font-bold tabular-nums text-[#ff6b5e]">{fact.value}</dd>
                </div>
              ))}
            </m.dl>
          )}

          <div className="absolute inset-x-0 bottom-0 flex flex-col gap-3 px-6 pb-6">
            {!growing && (
              <div className="album-hud no-scrollbar flex max-h-[38vh] w-fit min-w-[260px] max-w-[min(56%,560px)] flex-col gap-1.5 overflow-y-auto bg-black/50 px-3 py-2 text-[15px] leading-snug text-white">
                <p>
                  <span className="text-[#ffe66b]">{card.title}</span>: {caption}
                </p>
                {tally?.mostMined && <p className="text-white/80">Mostly mined {blockName(tally.mostMined)}</p>}
                {tally?.advancements?.map((name) => (
                  <p key={name}>
                    Advancement made: <span className="text-[#7dff72]">[{name}]</span>
                  </p>
                ))}
                <LeftOff card={card} className="text-white/80" />
                <CardNotes card={card} noteClassName="text-[15px]" />
              </div>
            )}

            <div className="flex flex-col items-center gap-2">
              <AnimatePresence mode="wait" initial={false}>
                <m.p key={growing ? caption : card.key} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.16 }} className="album-hud font-display text-[22px] text-white">
                  {growing ? caption : card.title}
                </m.p>
              </AnimatePresence>
              {growing && (
                <div className="album-xp relative h-[13px] w-[min(100%,620px)]">
                  <span className="absolute inset-y-[3px] left-[3px] transition-[width] duration-500" style={{ width: `calc(${((growing.at + 1) / growing.of) * 100}% - 6px)` }} />
                </div>
              )}
              <div ref={strip} onWheel={wheelSideways} className="album-hotbar no-scrollbar flex max-w-full overflow-x-auto p-[5px]">
                {cards.map((one, at) => (
                  <button key={one.key} type="button" aria-current={at === index} aria-label={`${one.title}, ${shortWhen(one.at, now)}`} title={`${one.title}, ${shortWhen(one.at, now)}`} onClick={() => select(at)} className={cn("album-slot group/slot relative size-[66px] shrink-0", at === index && "z-10")}>
                    <CardPicture card={one} path={one.pictures[0]?.path ?? null} width={160} className="absolute inset-[7px] transition-[filter] group-hover/slot:brightness-125" />
                    <span aria-hidden="true" className="absolute inset-x-[7px] bottom-[7px] h-6 bg-linear-to-t from-black/75 to-transparent" />
                    <span className="album-hud absolute bottom-[8px] right-[9px] max-w-[50px] truncate text-[11px] font-bold leading-none text-white">{shortWhen(one.at, now)}</span>
                  </button>
                ))}
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
