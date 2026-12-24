import { m } from "motion/react";
import { useEffect, useState } from "react";
import book from "../../../assets/journal/book.webp";
import cardFrame from "../../../assets/journal/card.webp";
import mount from "../../../assets/journal/mount.webp";
import sealArt from "../../../assets/journal/seal.webp";
import stamp from "../../../assets/journal/stamp.webp";
import { cn } from "../../../lib/cn";
import { AlbumBar, CardActions, CardNotes, CardPicture, growLabel, GrowIcon, LeftOff, useKeepInView, wheelSideways, type AlbumProps } from "./parts";
import { blockName, factsOf, shortDate, shortWhen } from "./words";
import "./album.css";

/** Where the pages' picture goes, in shares of the book. */
const PAGES = { left: "4.97%", top: "6.61%", width: "89.94%", height: "83.88%" };
const CORNERS = ["left-[-0.7%] top-[-1.6%]", "right-[-0.7%] top-[-1.6%] -scale-x-100", "left-[-0.7%] bottom-[-1.6%] -scale-y-100", "right-[-0.7%] bottom-[-1.6%] -scale-100"];

/**
 * Wisp's album: a leather book lying open on the shrine's desk, the day's picture across both
 * pages. Turned over, the picture keeps the left page and the right one is written on, like the
 * back of a postcard. The other days wait below in their holder.
 */
export function WispAlbum({ cards, card, index, select, path, caption, nextPicture, growing, grow, now, tabs }: AlbumProps) {
  const [turned, setTurned] = useState(false);
  const strip = useKeepInView(index);
  const facts = factsOf(card);
  // While a world grows, its pictures have both pages.
  useEffect(() => {
    if (growing) setTurned(false);
  }, [growing !== null]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="flex flex-col items-center gap-5">
      <AlbumBar tabs={tabs}>
        <CardActions card={card} path={path} caption={caption}>
          <button type="button" onClick={() => setTurned(!turned)} className="ui-btn-secondary group relative inline-flex h-11 items-center rounded-full border border-cream/20 bg-ink-900/40 px-5 text-sm font-bold text-cream">
            <span className="relative">{turned ? "Back to the picture" : card.notes.length ? "Read the back" : "Write on the back"}</span>
          </button>
        </CardActions>
      </AlbumBar>
      <div className="album-book relative w-full [container-type:inline-size]">
        <img src={book} alt="" draggable={false} className="album-lying absolute inset-0 size-full" />
        <div className="absolute [perspective:2400px]" style={PAGES}>
          {/* The left page, until the leaf comes over it. */}
          <div className="absolute inset-y-0 left-0 w-1/2 overflow-hidden">
            <CardPicture card={card} path={path} width={1920} className="absolute inset-y-0 left-0 w-[200%]" />
          </div>
          <div className="absolute inset-y-0 left-0 w-1/2">
            <div className="album-label absolute bottom-0 left-0 flex min-w-[42%] max-w-[88%] flex-col pb-[3.2cqw] pl-[2.6cqw] pr-[6cqw] pt-[1.3cqw] text-[#2f1d14]">
              <h2 className="truncate font-display text-[clamp(17px,2.5cqw,38px)] font-bold leading-[1.15]">{card.title}</h2>
              <p className="text-[clamp(12px,1.25cqw,19px)] text-[#5d4331]">{caption}</p>
            </div>
          </div>

          {/* The right page, as it is under the leaf. */}
          <div inert={!turned} className="absolute inset-y-0 right-0 w-1/2">
            <Back card={card} />
          </div>

          {/* The leaf: the picture's right half, and the whole picture on its back. */}
          <m.div
            className="absolute inset-y-0 left-1/2 w-1/2 origin-left [transform-style:preserve-3d]"
            initial={false}
            animate={{ rotateY: turned ? -180 : 0 }}
            transition={{ duration: 0.9, ease: [0.45, 0.05, 0.25, 1] }}
            style={{ pointerEvents: "none" }}
          >
            <div className="absolute inset-0 overflow-hidden [backface-visibility:hidden]">
              <CardPicture card={card} path={path} width={1920} className="absolute inset-y-0 right-0 w-[200%]" />
              {facts.length > 0 && !growing && (
                <ul className="absolute inset-x-0 bottom-0 flex flex-wrap justify-end gap-x-[1.5cqw] gap-y-1 bg-linear-to-t from-[#140c07]/85 to-transparent pb-[1.5cqw] pl-[2cqw] pr-[3.6cqw] pt-[5cqw]">
                  {facts.slice(0, 3).map((fact) => (
                    <li key={fact.line} className="flex items-center gap-[0.6cqw] text-[clamp(11px,1.16cqw,19px)] font-medium text-[#f6ead3]">
                      <img src={fact.icon} alt="" className="size-[clamp(15px,1.7cqw,26px)]" />
                      {fact.line}
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <div className="album-paper absolute inset-0 [backface-visibility:hidden] [transform:rotateY(180deg)]">
              <div className="absolute inset-[4%_5%_4%_2%] -rotate-1 bg-[#f7ecd6] p-[0.9cqw] shadow-[0_0.4cqw_1.1cqw_rgba(62,38,20,0.45)]">
                <div className="relative size-full">
                  <CardPicture card={card} path={path} width={1200} className="absolute inset-0" />
                </div>
              </div>
            </div>
          </m.div>

          <span aria-hidden="true" className="album-spine pointer-events-none absolute inset-y-0 left-1/2 w-[16%] -translate-x-1/2" />
          {CORNERS.map((corner) => (
            <img key={corner} src={mount} alt="" draggable={false} className={cn("pointer-events-none absolute w-[4%] transition-opacity duration-300", corner, turned && "opacity-0")} />
          ))}
          {nextPicture && !turned && (
            <button type="button" aria-label="Next picture of that day" onClick={nextPicture} className="absolute inset-x-[4%] bottom-[24%] top-[4%] cursor-pointer" />
          )}
        </div>
      </div>

      <div className="album-holder relative flex w-full items-center">
        <div ref={strip} onWheel={wheelSideways} className="no-scrollbar relative flex min-w-0 flex-1 gap-4 overflow-x-auto px-[26px] pb-[24px] pt-[26px]">
          {cards.map((one, at) => (
            <button
              key={one.key}
              type="button"
              aria-current={at === index}
              aria-label={`${one.title}, ${shortWhen(one.at, now)}`}
              title={one.title}
              onClick={() => select(at)}
              className={cn("album-card relative aspect-[291/274] w-[132px] shrink-0 transition-transform duration-300 ease-out-expo", at === index ? "-rotate-[3deg] -translate-y-2" : "hover:-translate-y-1 hover:rotate-1")}
            >
              <CardPicture card={one} path={one.pictures[0]?.path ?? null} width={320} className="absolute left-[6%] top-[6.3%] h-[71.6%] w-[87.8%]" />
              <img src={cardFrame} alt="" draggable={false} className="absolute inset-0 size-full" />
              <span className="absolute inset-x-[14%] bottom-[6%] truncate text-center text-[13px] font-semibold leading-[1.35] text-[#3a2519]">{shortWhen(one.at, now)}</span>
            </button>
          ))}
        </div>
        <button
          type="button"
          disabled={!grow}
          onClick={grow ?? undefined}
          title={grow ? undefined : "Once there are pictures of this place from two days, you can watch it change"}
          className="group relative aspect-[277/350] h-[174px] shrink-0 disabled:cursor-default"
        >
          <img src={sealArt} alt="" draggable={false} className={cn("absolute inset-0 size-full transition-[filter] duration-300", !grow && "brightness-[0.62] saturate-[0.6]")} />
          <span className="absolute left-[16%] top-[23.5%] flex h-[52%] w-[66%] flex-col items-center justify-center gap-0.5 text-center text-[13px] font-bold leading-[1.1] text-[#3d2410] transition-transform duration-200 group-enabled:group-hover:scale-105 group-enabled:group-active:scale-95">
            <GrowIcon growing={growing} size={19} />
            {growing ? growLabel(growing) : (
              <>
                Watch it
                <br />
                grow
              </>
            )}
          </span>
        </button>
      </div>
    </div>
  );
}

/** The right page, written on. */
function Back({ card }: { card: AlbumProps["card"] }) {
  const facts = factsOf(card);
  const { tally } = card;
  return (
    <div className="album-ink no-scrollbar absolute inset-0 flex flex-col gap-[2cqw] overflow-y-auto py-[2.6cqw] pl-[4.4cqw] pr-[3cqw] text-[#35221a]">
      <div className="flex items-start gap-[2cqw]">
        <CardNotes card={card} className="min-w-0 flex-1 pt-[0.6cqw]" noteClassName="font-serif text-[clamp(17px,2.05cqw,31px)] italic leading-[1.25]" />
        <div className="relative w-[34%] shrink-0">
          <img src={stamp} alt="" draggable={false} className="w-full" />
          <span className="absolute left-[23%] top-[63.6%] w-[24%] -translate-x-1/2 -translate-y-1/2 -rotate-6 text-center text-[clamp(8px,1cqw,15px)] font-bold uppercase leading-[1.05] text-[#4a3a32]">{shortDate(card.at, card.at)}</span>
        </div>
      </div>
      {facts.length > 0 && (
        <ul className="flex justify-between gap-2 pr-[1cqw]">
          {facts.map((fact) => (
            <li key={fact.line} className="flex min-w-0 flex-col items-center text-center">
              <img src={fact.icon} alt="" className="size-[clamp(24px,3.3cqw,50px)]" />
              <span className="text-[clamp(17px,2.2cqw,33px)] font-extrabold tabular-nums leading-[1.2]">{fact.value}</span>
              <span className="text-[clamp(11px,1.1cqw,16px)] text-[#6b4f3c]">{fact.label}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="flex flex-col gap-[0.7cqw] text-[clamp(12px,1.2cqw,18px)] leading-snug text-[#5d4331]">
        {tally?.mostMined && <p>Mostly {blockName(tally.mostMined)}.</p>}
        {(tally?.advancements?.length ?? 0) > 0 && <p>Earned {tally?.advancements?.join(", ")}.</p>}
        <LeftOff card={card} />
      </div>
    </div>
  );
}
