import { useEffect, useMemo, useState } from "react";
import { albumPictures, getHostedServers, getJournal } from "../../../data/api";
import type { AlbumPictures, JournalEntry } from "../../../data/types";
import { useAlbumNews } from "../../../state/album";
import { cardsOf, type Card } from "../../../state/albumCards";
import { useApp } from "../../../state/AppContext";

interface Read {
  entries: JournalEntry[];
  drawn: Record<string, AlbumPictures>;
  servers: { id: string; name: string; address?: string | null; pictures?: boolean }[];
}

// What was last read, shown at once when you come back while it's read again.
let last: Read | null = null;

/** The album's cards, newest first, kept up with the journal and the pictures Wisp draws. */
export function useAlbum(): { cards: Card[] | null; failed: boolean; retry: () => void } {
  const { home, journalVersion } = useApp();
  const { version } = useAlbumNews();
  const [read, setRead] = useState<Read | null>(last);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let active = true;
    setFailed(false);
    Promise.all([
      getJournal({ kinds: ["session", "note"], limit: 4000 }),
      albumPictures().catch(() => ({})),
      getHostedServers().catch(() => []),
    ]).then(
      ([entries, drawn, hosted]) => {
        last = { entries, drawn, servers: hosted.map((server) => ({ id: server.id, name: server.name, address: server.publicAddress, pictures: server.pictures })) };
        if (active) setRead(last);
      },
      () => active && setFailed(true),
    );
    return () => {
      active = false;
    };
  }, [journalVersion, version, attempt]);

  const cards = useMemo(() => (read ? cardsOf(read.entries, read.drawn, home, read.servers) : null), [read, home]);
  return { cards, failed, retry: () => setAttempt((count) => count + 1) };
}
