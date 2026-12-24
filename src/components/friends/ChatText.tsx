import { openExternal } from "../../data/api";
import { inviteIn, linkify } from "../../lib/links";
import { askAboutLink, openInvite } from "../../state/invites";

/** Opens a link from a message: Wisp's own invites in Wisp, the rest in the browser. */
function follow(url: string, stranger: boolean) {
  const invite = inviteIn(url);
  if (invite) openInvite(invite);
  else if (stranger) askAboutLink(url);
  else void openExternal(url).catch(() => {});
}

/** What a message says, its links ready to press. A stranger's show where they go first. */
export function ChatText({ text, stranger = false }: { text: string; stranger?: boolean }) {
  return linkify(text).map((piece, index) =>
    typeof piece === "string" ? (
      piece
    ) : (
      <a
        key={index}
        href={piece.url}
        title={piece.url}
        onClick={(event) => {
          event.preventDefault();
          follow(piece.url, stranger);
        }}
        // The middle button would open it past the look first.
        onAuxClick={(event) => event.preventDefault()}
        className="[overflow-wrap:anywhere] font-semibold underline decoration-current/40 underline-offset-[3px] transition-colors hover:decoration-current"
      >
        {piece.text}
      </a>
    ),
  );
}
