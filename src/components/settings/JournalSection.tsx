import { Image, NotebookPen, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { albumForget, albumPictures, getHostedServers, getRestorePointUsage, updateHostedServer } from "../../data/api";
import type { HostedView } from "../../data/types";
import { formatBytes } from "../../lib/format";
import { drawSoon, picturesChanged, useAlbumNews } from "../../state/album";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Panel } from "../ui/Page";
import { Toggle } from "../ui/Toggle";
import { Divider, Note, NumberField, Row, type SectionProps } from "./parts";

export function JournalSection({ settings, update }: SectionProps) {
  const { journalVersion } = useApp();
  const journal = settings.journal;
  const set = (patch: Partial<typeof journal>) => update((current) => ({ journal: { ...current.journal, ...patch } }));
  const [usage, setUsage] = useState<number | null>(null);
  useEffect(() => {
    let active = true;
    getRestorePointUsage().then((bytes) => active && setUsage(bytes), () => {});
    return () => {
      active = false;
    };
  }, [journalVersion]);

  return (
    <>
      <Pictures on={journal.pictures} onChange={(pictures) => set({ pictures })} />

      <Panel
        title="Restore points"
        icon={<RotateCcw size={19} aria-hidden="true" />}
        description="Copies of a world you can go back to, kept like commits: a file that didn't change since the last one isn't stored again."
      >
        <Toggle
          label="Keep a restore point after playing"
          description="When the game closes, Wisp keeps a copy of each world you played. Worlds you didn't open are left alone."
          checked={journal.autoRestorePoints}
          onChange={(autoRestorePoints) => set({ autoRestorePoints })}
        />
        <Divider />
        <Row label="Automatic restore points per world" description="Older ones are deleted. The ones you make yourself are always kept.">
          <NumberField label="Automatic restore points per world" value={journal.keepRestorePoints} min={1} max={100} onCommit={(keepRestorePoints) => set({ keepRestorePoints })} />
        </Row>
        <Note>Restore points use {usage === null ? "…" : formatBytes(usage)} in Wisp's data folder. Delete single ones from a world's page.</Note>
      </Panel>

      <Panel title="Notes" icon={<NotebookPen size={19} aria-hidden="true" />}>
        <Toggle
          label="Ask for a note when the game closes"
          description="A small card asks how it went; what you write shows on Home the next time you pick that world."
          checked={journal.askForNote}
          onChange={(askForNote) => set({ askForNote })}
        />
      </Panel>
    </>
  );
}

/** Pictures of the player's worlds for the album: off until they're asked for, and for each hosted server on its own. */
function Pictures({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  const { notify, journalVersion } = useApp();
  const { version, drawing } = useAlbumNews();
  const [count, setCount] = useState(0);
  const [servers, setServers] = useState<HostedView[]>([]);
  const [confirming, setConfirming] = useState(false);
  useEffect(() => {
    let active = true;
    albumPictures().then((found) => active && setCount(Object.values(found).flatMap((one) => [one.spot, one.home]).filter(Boolean).length), () => {});
    getHostedServers().then((found) => active && setServers(found), () => {});
    return () => {
      active = false;
    };
  }, [journalVersion, version]);
  const fail = (title: string) => (failure: unknown) => notify({ tone: "info", title, body: failure instanceof Error ? failure.message : String(failure) });

  const forget = () => {
    setConfirming(false);
    // Off first, or they'd all be drawn again.
    onChange(false);
    albumForget().then(() => {
      picturesChanged();
      notify({ tone: "success", title: "Pictures deleted", body: "Your own screenshots are still there." });
    }, fail("Couldn't delete the pictures"));
  };

  return (
    <Panel
      title="Pictures of your worlds"
      icon={<Image size={19} aria-hidden="true" />}
      description="For the Journal's album. They stay on this computer: they aren't synced or shared, and players are never in them."
    >
      <Toggle
        label="Draw my worlds after I play"
        description="Where you stopped, and your home from the same spot each time, so you can watch it grow."
        checked={on}
        onChange={(next) => {
          onChange(next);
          if (next) drawSoon(300);
        }}
      />
      {on &&
        servers.map((server) => (
          <div key={server.id}>
            <Divider />
            <Toggle
              label={`Draw ${server.name} too`}
              description="A server on this computer. Others may live there, so it's only drawn if you say so here."
              checked={server.pictures ?? false}
              onChange={(pictures) => {
                setServers((list) => list.map((one) => (one.id === server.id ? { ...one, pictures } : one)));
                updateHostedServer(server.id, { pictures }).then(() => pictures && void drawSoon(300), fail("Couldn't change that"));
              }}
            />
          </div>
        ))}
      {count > 0 && (
        <>
          <Divider />
          <Row label={count === 1 ? "1 picture so far" : `${count} pictures so far`} description={drawing ? "Drawing more right now." : confirming ? "This can't be undone. Your own screenshots are kept." : undefined}>
            {confirming ? (
              <div className="flex gap-2">
                <Button variant="secondary" onClick={() => setConfirming(false)}>
                  Keep them
                </Button>
                <Button icon={Trash2} onClick={forget}>
                  Delete them
                </Button>
              </div>
            ) : (
              <Button variant="secondary" icon={Trash2} onClick={() => setConfirming(true)}>
                Delete the pictures
              </Button>
            )}
          </Row>
        </>
      )}
    </Panel>
  );
}
