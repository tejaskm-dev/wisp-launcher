import { Coffee, FolderHeart, Handshake, Lamp, Map as MapIcon, MoonStar, Mail, type LucideIcon } from "lucide-react";
import { useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { LEGAL, legalDocument, type LegalDocument, type LegalId, type NoteGhost } from "../../data/legal";
import { cn } from "../../lib/cn";
import { useLook, useModern } from "../../lib/look";
import { readLegal } from "../../state/legal";
import { useLookArt, type GhostPose } from "../modern/art";
import { Dialog } from "../ui/Dialog";
import { Segmented } from "../ui/Segmented";
import { ContactedList, LinkedText } from "./LegalText";
import "./legal.css";

const DOCUMENTS = LEGAL.documents.map((entry) => ({ value: entry.id, label: entry.title }));

/** Classic draws the notes with line icons, as it does everything. */
const CLASSIC: Record<NoteGhost, LucideIcon> = { crate: FolderHeart, sleep: MoonStar, pair: Handshake, map: MapIcon, wave: Mail, tea: Coffee, lantern: Lamp };
/** The ghost holding up its lantern goes by "search" on this side. */
const poseOf = (ghost: NoteGhost): GhostPose => (ghost === "lantern" ? "search" : ghost);

/** The privacy policy and the terms, to read: five notes that say it all, then every part in full. */
export function LegalReader({ reading, onClose }: { reading: LegalId | null; onClose: () => void }) {
  // What was open stays on the page while it closes.
  const [last, setLast] = useState<LegalId>("privacy");
  if (reading && reading !== last) setLast(reading);
  const shown = legalDocument(reading ?? last);
  return (
    <Dialog open={reading !== null} onClose={onClose} title={shown.title} description={shown.tagline} wide>
      <Reading key={shown.id} shown={shown} />
    </Dialog>
  );
}

function Reading({ shown }: { shown: LegalDocument }) {
  const root = useRef<HTMLDivElement>(null);
  const calm = useReducedMotion();
  const [at, setAt] = useState(shown.sections[0].id);

  // The contents follow along: the part at the top of the page is the one that's lit.
  useEffect(() => {
    const page = root.current?.parentElement;
    if (!page) return;
    page.scrollTop = 0;
    const follow = () => {
      const top = page.getBoundingClientRect().top + 90;
      const parts = [...page.querySelectorAll<HTMLElement>("[data-part]")];
      const ended = page.scrollTop + page.clientHeight >= page.scrollHeight - 4;
      const here = ended ? parts.at(-1) : (parts.findLast((part) => part.getBoundingClientRect().top <= top) ?? parts[0]);
      if (here?.dataset.part) setAt(here.dataset.part);
    };
    page.addEventListener("scroll", follow, { passive: true });
    return () => page.removeEventListener("scroll", follow);
  }, []);

  const goTo = (id: string) => root.current?.querySelector(`[data-part="${id}"]`)?.scrollIntoView({ behavior: calm ? "auto" : "smooth", block: "start" });

  return (
    <div ref={root}>
      <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
        <Segmented label="What to read" value={shown.id} options={DOCUMENTS} onChange={readLegal} />
        <p className="text-[13px] text-mute">Last changed {LEGAL.updated}</p>
      </div>

      <Notes shown={shown} />

      <div className="mt-8 grid items-start gap-x-8 md:grid-cols-[176px_minmax(0,1fr)]">
        <nav aria-label="Parts" className="sticky top-0 hidden md:block">
          <ul className="flex flex-col gap-0.5">
            {shown.sections.map((section) => (
              <li key={section.id}>
                <button
                  type="button"
                  aria-current={section.id === at ? "true" : undefined}
                  onClick={() => goTo(section.id)}
                  className="legal-part w-full rounded-lg px-3 py-1.5 text-left text-[13px] font-semibold leading-snug text-mute transition-colors hover:text-cream aria-[current]:bg-cream/8 aria-[current]:text-cream"
                >
                  {section.title}
                </button>
              </li>
            ))}
          </ul>
        </nav>
        <article className="flex min-w-0 flex-col gap-8 pb-2">
          {shown.sections.map((section) => (
            <section key={section.id} data-part={section.id} className="scroll-mt-4">
              <h3 className="font-display text-[19px] font-bold leading-snug text-cream">{section.title}</h3>
              <div className="mt-2.5 flex flex-col gap-3 text-[14.5px] leading-[1.65] text-cream-300">
                {section.blocks.map((block, index) =>
                  "text" in block ? (
                    <p key={index}>
                      <LinkedText>{block.text}</LinkedText>
                    </p>
                  ) : "list" in block ? (
                    <ul key={index} className="flex flex-col gap-2">
                      {block.list.map((line) => (
                        <li key={line} className="legal-point relative pl-5">
                          <LinkedText>{line}</LinkedText>
                        </li>
                      ))}
                    </ul>
                  ) : (
                    <ContactedList key={index} who={block.who} />
                  ),
                )}
              </div>
            </section>
          ))}
        </article>
      </div>
    </div>
  );
}

/** The short version: parchment pinned to the scroll in Wisp, washi in Azure, frames in Native, cards in Classic. */
function Notes({ shown }: { shown: LegalDocument }) {
  const look = useLook();
  const modern = useModern();
  const art = useLookArt();
  return (
    <section aria-label="The short version" className="mt-6">
      <ul className={cn("legal-notes grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-5", `legal-notes-${look}`)}>
        {shown.short.map((note) => {
          const Icon = CLASSIC[note.ghost];
          return (
            <li key={note.title} className="legal-note relative flex flex-col items-center px-3 pb-4 pt-4 text-center">
              {modern ? <img src={art.poses[poseOf(note.ghost)]} alt="" draggable={false} className="h-[66px] w-auto" /> : <Icon size={26} className="my-2 text-cream" aria-hidden="true" />}
              <p className="legal-note-title mt-2 font-display text-[15px] font-bold leading-tight">{note.title}</p>
              <p className="legal-note-text mt-1.5 text-[12.5px] leading-snug">
                <LinkedText>{note.text}</LinkedText>
              </p>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
