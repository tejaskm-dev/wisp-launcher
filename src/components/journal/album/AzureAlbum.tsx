import { m } from "motion/react";
import flameOff from "../../../assets/azure/kit/flame-off.webp";
import flameOn from "../../../assets/azure/kit/flame-on.webp";
import knot from "../../../assets/azure/kit/knot.webp";
import { cn } from "../../../lib/cn";
import { easeOutExpo } from "../../../lib/motion";
import { Button } from "../../ui/Button";
import { AlbumBar, CardActions, CardNotes, CardPicture, growLabel, LeftOff, useKeepInView, wheelSideways, type AlbumProps } from "./parts";
import { blockName, factsOf, shortWhen } from "./words";
import "./album.css";

/** At most this many flames for a growing world; more moments share them. */
const FLAMES = 14;

/**
 * Azure's album: a hanging scroll, unrolled from its rod. The day's picture is mounted in indigo
 * cloth with a panel of moon paper beside it, where the writing goes. The other days are plaques
 * hung along a cord, as at a shrine, with a spirit flame at the one you're looking at.
 */
export function AzureAlbum({ cards, card, index, select, path, caption, nextPicture, growing, grow, now, tabs }: AlbumProps) {
  const strip = useKeepInView(index);
  const facts = factsOf(card);
  const { tally } = card;
  const flames = growing ? Math.min(FLAMES, growing.of) : 0;
  const lit = growing ? Math.round(((growing.at + 1) / growing.of) * flames) : 0;
  return (
    <div className="flex flex-col gap-5">
      <AlbumBar tabs={tabs}>
        <CardActions card={card} path={path} caption={caption}>
          {grow && (
            <Button variant="secondary" onClick={grow}>
              {growLabel(growing)}
            </Button>
          )}
        </CardActions>
      </AlbumBar>

      <div className="album-scroll relative mx-auto mt-[42px] w-full">
        <span aria-hidden="true" className="ui-rod-top" />
        <m.div initial={{ clipPath: "inset(0% -40px 96% -40px)" }} animate={{ clipPath: "inset(0% -40px 0% -40px)" }} transition={{ duration: 1, ease: easeOutExpo, delay: 0.1 }} className="album-mount flex h-full gap-3">
          <div className="relative min-w-0 flex-[1.9] ring-1 ring-[#c9d6ff]/35">
            <CardPicture card={card} path={path} width={1600} className="absolute inset-0" />
            {nextPicture && <button type="button" aria-label="Next picture of that day" onClick={nextPicture} className="absolute inset-0" />}
            {growing && (
              <div aria-hidden="true" className="absolute inset-x-0 bottom-0 flex justify-center gap-2 bg-linear-to-t from-[#070a24]/80 to-transparent pb-3 pt-10">
                {Array.from({ length: flames }, (_, at) => (
                  <img key={at} src={at < lit ? flameOn : flameOff} alt="" className="h-7 w-auto" />
                ))}
              </div>
            )}
          </div>
          <div className="album-washi relative min-w-[250px] flex-1">
            <m.div key={card.key} initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.6 }} className="no-scrollbar absolute inset-0 flex flex-col gap-4 overflow-y-auto px-6 py-6 text-[#1b2154] [@media(max-height:800px)]:gap-2.5 [@media(max-height:800px)]:py-4">
              <header>
                <h2 className="break-words font-display text-[clamp(22px,2vw,32px)] font-bold leading-[1.12]">{card.title}</h2>
                <p className="mt-1 text-sm font-medium text-[#4a5490]">{caption}</p>
              </header>
              {facts.length > 0 && (
                <ul className="grid gap-2 border-y border-[#1b2154]/20 py-3.5 text-[15px] [@media(max-height:800px)]:grid-cols-2 [@media(max-height:800px)]:gap-x-3 [@media(max-height:800px)]:py-2.5 [@media(max-height:800px)]:text-[12.5px]">
                  {facts.map((fact) => (
                    <li key={fact.line} className="flex min-w-0 items-center gap-2 font-semibold leading-tight">
                      <img src={fact.icon} alt="" className="size-[1.6em]" />
                      {fact.line}
                    </li>
                  ))}
                </ul>
              )}
              <CardNotes card={card} noteClassName="font-serif text-[22px] italic leading-[1.25]" />
              <div className="mt-auto flex flex-col gap-1 text-[13px] leading-snug text-[#4a5490]">
                {tally?.mostMined && <p>Mostly {blockName(tally.mostMined)}.</p>}
                {(tally?.advancements?.length ?? 0) > 0 && <p>Earned {tally?.advancements?.join(", ")}.</p>}
                <LeftOff card={card} />
              </div>
            </m.div>
          </div>
        </m.div>
        <m.span aria-hidden="true" initial={{ top: "4%" }} animate={{ top: "100%" }} transition={{ duration: 1, ease: easeOutExpo, delay: 0.1 }} className="absolute inset-x-0 block h-0">
          <span className="ui-rod-bottom" />
        </m.span>
      </div>

      <div className="relative mt-4">
        <span aria-hidden="true" className="album-cord absolute inset-x-0 top-[9px] h-[9px]" />
        <div ref={strip} onWheel={wheelSideways} className="no-scrollbar relative flex gap-5 overflow-x-auto px-3 pb-3">
          {cards.map((one, at) => {
            const chosen = at === index;
            return (
              <button key={one.key} type="button" aria-current={chosen} aria-label={`${one.title}, ${shortWhen(one.at, now)}`} title={one.title} onClick={() => select(at)} className="album-plaque relative w-[142px] shrink-0 pt-[34px]">
                <img src={knot} alt="" draggable={false} className="absolute left-1/2 top-0 z-10 w-[26px] -translate-x-1/2" />
                <span aria-hidden="true" className="absolute left-1/2 top-[20px] h-[18px] w-[3px] -translate-x-1/2 bg-[#8fa2ea]" />
                <span className={cn("album-plank relative block transition-[filter] duration-300", !chosen && "brightness-[0.78] hover:brightness-100")}>
                  <CardPicture card={one} path={one.pictures[0]?.path ?? null} width={320} className="relative aspect-[1.5] w-full" />
                  <span className="block truncate pt-1.5 text-center text-[12.5px] font-bold text-[#dfe6ff]">{shortWhen(one.at, now)}</span>
                </span>
                {chosen && <m.img layoutId="album-flame" src={flameOn} alt="" className="absolute -right-1.5 bottom-0 z-10 h-10 w-auto drop-shadow-[0_0_12px_rgba(90,220,255,0.75)]" />}
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}
