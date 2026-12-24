import { m } from "motion/react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { AzureAlbum } from "../components/journal/album/AzureAlbum";
import { ClassicAlbum } from "../components/journal/album/ClassicAlbum";
import { NativeAlbum } from "../components/journal/album/NativeAlbum";
import { captionOf } from "../components/journal/album/parts";
import { DrawingNow, PictureOffer } from "../components/journal/album/PictureOffer";
import { useAlbum } from "../components/journal/album/useAlbum";
import { WispAlbum } from "../components/journal/album/WispAlbum";
import { whenWords } from "../components/journal/album/words";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { Page } from "../components/ui/Page";
import { PageHeader } from "../components/ui/PageHeader";
import { PageTabs } from "../components/ui/PageTabs";
import { Loading, Skeleton } from "../components/ui/Skeleton";
import { useLook } from "../lib/look";
import { fadeUp } from "../lib/motion";
import { growth } from "../state/albumCards";
import { useApp } from "../state/AppContext";

const ALBUMS = { modern: WispAlbum, azure: AzureAlbum, native: NativeAlbum, classic: ClassicAlbum };
/** How long each moment of a growing world stays. */
const MOMENT_MS = 1100;

/** The Journal: an album of the days you played, one card each. The look decides what kind of album. */
export function JournalPage() {
  const { now } = useApp();
  const look = useLook();
  const Album = ALBUMS[look];
  const { cards, failed, retry } = useAlbum();
  const [chosen, setChosen] = useState<string | null>(null);
  const index = Math.max(0, cards?.findIndex((card) => card.key === chosen) ?? 0);
  const card = cards?.[index];

  // Which of the day's pictures, and its world growing.
  const [picture, setPicture] = useState(0);
  const [moment, setMoment] = useState<number | null>(null);
  const select = useCallback(
    (at: number) => {
      setChosen(cards?.[at]?.key ?? null);
      setPicture(0);
      setMoment(null);
    },
    [cards],
  );
  const moments = useMemo(() => (cards && card ? growth(cards, card.place) : []), [cards, card]);
  useEffect(() => {
    if (moment === null) return;
    const timer = setTimeout(() => setMoment(moment + 1 < moments.length ? moment + 1 : null), moment + 1 < moments.length ? MOMENT_MS : MOMENT_MS * 2);
    return () => clearTimeout(timer);
  }, [moment, moments.length]);

  useEffect(() => {
    if (!cards) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const at = event.target as HTMLElement | null;
      if (event.metaKey || event.ctrlKey || event.altKey || at?.closest("input, textarea, select, [role=dialog], [role=radiogroup], [contenteditable]")) return;
      if (event.key === "ArrowRight" && index + 1 < cards.length) select(index + 1);
      else if (event.key === "ArrowLeft" && index > 0) select(index - 1);
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [cards, index, select]);

  const shown = moment === null ? null : moments[moment];
  const tabs = (
    <PageTabs
      label="Journal"
      current="journal"
      tabs={[
        { id: "journal", label: "Album" },
        { id: "timeline", label: "Timeline" },
        { id: "screenshots", label: "Screenshots" },
      ]}
    />
  );
  return (
    <Page className="relative min-h-full max-w-[1500px] gap-5">
      {look === "modern" && <div aria-hidden="true" className="album-desk pointer-events-none fixed inset-0 -z-10" />}
      <PageHeader title="Journal" actions={<DrawingNow />} />
      {!card && tabs}
      {failed ? (
        <ErrorState title="Couldn't read the journal" body="Something went wrong reading Wisp's journal file." onRetry={retry} />
      ) : !cards ? (
        <Loading label="Opening the album">
          <Skeleton className="aspect-[2.1] w-full rounded-2xl" />
        </Loading>
      ) : !card ? (
        <EmptyState pose="book" title="Your album is empty" body="Play a world or join a server, and the day gets a card here: your screenshots, what you did, and a note if you want to leave one." />
      ) : (
        <>
          <PictureOffer />
          <m.div variants={fadeUp}>
            <Album
              cards={cards}
              card={card}
              index={index}
              select={select}
              path={shown?.path ?? card.pictures[picture % Math.max(1, card.pictures.length)]?.path ?? null}
              caption={shown ? whenWords(shown.at, now) : captionOf(card, now)}
              nextPicture={moment === null && card.pictures.length > 1 ? () => setPicture(picture + 1) : null}
              growing={moment === null ? null : { at: moment, of: moments.length }}
              grow={moments.length > 1 ? () => setMoment(moment === null ? 0 : null) : null}
              now={now}
              tabs={tabs}
            />
          </m.div>
        </>
      )}
    </Page>
  );
}
