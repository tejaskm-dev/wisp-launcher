import { X } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useState } from "react";
import { useModern } from "../../../lib/look";
import { fadeUp } from "../../../lib/motion";
import { drawSoon, useAlbumNews } from "../../../state/album";
import { useApp } from "../../../state/AppContext";
import { useLookArt } from "../../modern/art";
import { Button } from "../../ui/Button";

const DECLINED = "wisp.album.pictures.declined";

/** Says so while Wisp is drawing. */
export function DrawingNow() {
  const { drawing } = useAlbumNews();
  return drawing ? (
    <p role="status" className="text-[13px] font-medium text-mute">
      Drawing your worlds…
    </p>
  ) : null;
}

/** Asks, once, whether Wisp may draw pictures of the player's worlds. */
export function PictureOffer() {
  const { settings, updateSettings } = useApp();
  const modern = useModern();
  const { poses } = useLookArt();
  const [declined, setDeclined] = useState(() => localStorage.getItem(DECLINED) !== null);
  const on = settings?.journal.pictures ?? true;
  return (
    <AnimatePresence initial={false}>
      {!on && !declined && (
        <m.section key="offer" variants={fadeUp} exit={{ opacity: 0, transition: { duration: 0.2 } }} className="wisp-surface relative flex flex-wrap items-center gap-x-5 gap-y-3 rounded-[22px] py-3.5 pl-5 pr-14">
          {modern && <img src={poses.search} alt="" draggable={false} className="h-[62px] w-auto" />}
          <div className="min-w-[260px] flex-1">
            <h2 className="font-display text-lg font-bold">Let Wisp draw your worlds?</h2>
            <p className="mt-0.5 max-w-[96ch] text-[13.5px] leading-snug text-mute">
              After you play, Wisp draws where you stopped, and your home from the same spot each time so you can watch it grow. The pictures stay on this computer, and players are never in them.
            </p>
          </div>
          <Button
            onClick={() => {
              updateSettings((current) => ({ journal: { ...current.journal, pictures: true } }));
              drawSoon(300);
            }}
          >
            Draw my worlds
          </Button>
          <button
            type="button"
            aria-label="No thanks"
            title="No thanks. It's in Settings, Journal, if you change your mind."
            onClick={() => {
              localStorage.setItem(DECLINED, "1");
              setDeclined(true);
            }}
            className="absolute right-3 top-3 grid size-9 place-items-center rounded-xl text-mute hover:bg-cream/8 hover:text-cream"
          >
            <X size={16} aria-hidden="true" />
          </button>
        </m.section>
      )}
    </AnimatePresence>
  );
}
