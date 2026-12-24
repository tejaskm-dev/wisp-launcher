import { FileUp } from "lucide-react";
import { useApp } from "../../state/AppContext";
import { Dialog } from "../ui/Dialog";
import { BringOver } from "./BringOver";

/** "Bring your stuff", over any page. */
export function BringOverDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { importFiles } = useApp();
  return (
    <Dialog
      wide
      open={open}
      onClose={onClose}
      title="Bring your stuff"
      description="Pick the launchers you used before. Their worlds, mods and settings become instances in Wisp."
    >
      <BringOver onDone={onClose} />
      <button
        type="button"
        onClick={() => {
          onClose();
          importFiles();
        }}
        className="mt-6 inline-flex items-center gap-2 text-[13px] font-semibold text-mute transition-colors hover:text-cream"
      >
        <FileUp size={15} aria-hidden="true" />
        Have a file instead? A modpack, a world zip or a mod
      </button>
    </Dialog>
  );
}
