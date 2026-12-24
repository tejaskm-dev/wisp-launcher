import { Users } from "lucide-react";
import book from "../../assets/ghosts/book.webp";
import crate from "../../assets/ghosts/crate.webp";
import lantern from "../../assets/ghosts/lantern.webp";
import map from "../../assets/ghosts/map.webp";
import pair from "../../assets/ghosts/pair.webp";
import sleep from "../../assets/ghosts/sleep.webp";
import tea from "../../assets/ghosts/tea.webp";
import wave from "../../assets/ghosts/wave.webp";
import type { PartyMember } from "../../data/types";
import { cn } from "../../lib/cn";

/** The pictures a group can have, by the names every Wisp knows them by. */
export const GROUP_PICTURES: { id: string; src: string; label: string }[] = [
  { id: "wave", src: wave, label: "Waving ghost" },
  { id: "pair", src: pair, label: "Two ghosts" },
  { id: "lantern", src: lantern, label: "Ghost with a lantern" },
  { id: "map", src: map, label: "Ghost with a map" },
  { id: "tea", src: tea, label: "Ghost with tea" },
  { id: "crate", src: crate, label: "Ghost with a crate" },
  { id: "book", src: book, label: "Ghost with a book" },
  { id: "sleep", src: sleep, label: "Sleeping ghost" },
];

const SIZES = {
  md: { box: "size-10", face: "size-[27px] text-xs", icon: 18 },
  lg: { box: "size-12", face: "size-8 text-sm", icon: 21 },
  xl: { box: "size-24", face: "size-16 text-2xl", icon: 38 },
} as const;

/** A group's picture. Without one, the faces of two of its people. */
export function GroupFace({ picture, members = [], faceOf, size = "md", className }: { picture?: string | null; members?: PartyMember[]; faceOf?: (code: string) => string | null; size?: keyof typeof SIZES; className?: string }) {
  const sized = SIZES[size];
  const src = GROUP_PICTURES.find((one) => one.id === picture)?.src;
  if (src) {
    return (
      <span className={cn("ghost-shape grid shrink-0 place-items-center bg-ember/15", sized.box, className)}>
        <img src={src} alt="" draggable={false} className="size-[84%] object-contain" />
      </span>
    );
  }
  const others = members.filter((member) => !member.me).slice(0, 2);
  if (others.length === 0) {
    return (
      <span className={cn("ghost-shape grid shrink-0 place-items-center bg-ember/15 text-ember-soft", sized.box, className)}>
        <Users size={sized.icon} aria-hidden="true" />
      </span>
    );
  }
  const shown = others.length === 1 ? [others[0], members.find((member) => member.me)].filter((member) => member !== undefined) : others;
  return (
    <span aria-hidden="true" className={cn("relative block shrink-0", sized.box, className)}>
      {shown.map((member, index) => {
        const face = member.face ?? faceOf?.(member.code) ?? null;
        const place = cn("ghost-shape absolute", sized.face, index === 0 ? "left-0 top-0" : "bottom-0 right-0");
        return face ? (
          <img key={member.code} src={face} alt="" draggable={false} className={cn(place, "bg-ink-700 object-cover [image-rendering:pixelated]")} />
        ) : (
          <span key={member.code} className={cn(place, "grid place-items-center font-display font-bold", index === 0 ? "bg-ink-700 text-cream-300" : "bg-ember text-ink-900")}>
            {member.name.trim().charAt(0).toUpperCase() || "?"}
          </span>
        );
      })}
    </span>
  );
}
