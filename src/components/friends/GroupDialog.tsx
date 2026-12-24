import { useEffect, useState } from "react";
import { createParty, editParty } from "../../data/api";
import type { PartyView, SocialView } from "../../data/types";
import { cn } from "../../lib/cn";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Toggle } from "../ui/Toggle";
import { GROUP_PICTURES, GroupFace } from "./GroupFace";
import type { Act } from "./useSocial";

/** A new group, or changing one you lead. */
export type Grouping = { kind: "new" } | { kind: "edit"; id: string };

/** The group you made last. */
export const newestOwn = (social: SocialView): PartyView | null => social.groups.filter((group) => group.leading).reduce<PartyView | null>((newest, group) => (!newest || group.created >= newest.created ? group : newest), null);

interface GroupDialogProps {
  grouping: Grouping | null;
  onClose: () => void;
  social: SocialView | null;
  busy: string | null;
  act: Act;
  faceOf: (code: string) => string | null;
  /** A new one is there. */
  onMade: (id: string) => void;
}

/** A group's name and picture, and who can bring friends into it. */
export function GroupDialog({ grouping, onClose, social, busy, act, faceOf, onMade }: GroupDialogProps) {
  // It keeps what it showed while it closes.
  const [shown, setShown] = useState(grouping);
  if (grouping && grouping !== shown) setShown(grouping);
  const group = shown?.kind === "edit" ? (social?.groups.find((one) => one.id === shown.id) ?? null) : null;
  const [name, setName] = useState("");
  const [picture, setPicture] = useState<string | null>(null);
  const [open, setOpen] = useState(true);
  // What's there now, once, as it opens.
  useEffect(() => {
    if (!grouping) return;
    const now = grouping.kind === "edit" ? social?.groups.find((one) => one.id === grouping.id) : null;
    setName(now?.name ?? "");
    setPicture(now?.picture ?? null);
    setOpen(now ? (now.open ?? false) : true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [grouping]);

  const isNew = shown?.kind === "new";
  const save = async () => {
    const called = name.trim();
    if (!called) return;
    let made: string | null = null;
    const done = await act(
      "group",
      async () => {
        if (group) return editParty(group.id, called, picture, open);
        const next = await createParty(called);
        made = newestOwn(next)?.id ?? null;
        return made && (picture || !open) ? editParty(made, called, picture, open) : next;
      },
      group ? "Couldn't save the group" : "Couldn't make the group",
    );
    if (!done) return;
    onClose();
    if (made) onMade(made);
  };

  return (
    <Dialog
      open={grouping !== null}
      onClose={onClose}
      title={isNew ? "New group" : "Edit group"}
      description={isNew ? "One chat for all of you. You pick who's in it next." : undefined}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={!name.trim() || busy === "group"} onClick={() => void save()}>
            {isNew ? "Make the group" : "Save"}
          </Button>
        </>
      }
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
        className="flex flex-col gap-5"
      >
        <label className="flex flex-col gap-1.5">
          <span className="text-[13px] font-bold">Name</span>
          <span className="ui-field flex h-11 items-center rounded-xl border border-cream/12 bg-ink-900/60 px-3.5 focus-within:border-cream/35">
            <input autoFocus value={name} maxLength={32} onChange={(event) => setName(event.target.value)} placeholder="Build night" className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2" />
          </span>
        </label>
        <fieldset>
          <legend className="mb-2 text-[13px] font-bold">Picture</legend>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(64px,1fr))] gap-2">
            {[null, ...GROUP_PICTURES].map((one) => {
              const chosen = (one?.id ?? null) === picture;
              const label = one?.label ?? "Everyone's faces";
              return (
                <button
                  key={one?.id ?? "faces"}
                  type="button"
                  aria-pressed={chosen}
                  aria-label={label}
                  title={label}
                  onClick={() => setPicture(one?.id ?? null)}
                  className={cn("grid aspect-square place-items-center rounded-2xl border-2 transition-colors", chosen ? "border-ember bg-ember/15" : "border-transparent bg-cream/[0.05] hover:bg-cream/10")}
                >
                  {one ? <img src={one.src} alt="" draggable={false} className="size-[80%] object-contain" /> : <GroupFace members={group?.membersShown} faceOf={faceOf} />}
                </button>
              );
            })}
          </div>
        </fieldset>
        <Toggle checked={open} onChange={setOpen} label="Everyone can invite friends" description="Off: only you can." />
      </form>
    </Dialog>
  );
}
