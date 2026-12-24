import { FolderInput } from "lucide-react";
import { BringOver } from "../launchers/BringOver";
import { Panel } from "../ui/Page";

/** Bringing instances over from other launchers, any time (Home opens the same thing in a dialog). */
export function LaunchersSection() {
  return (
    <Panel title="Bring your stuff" icon={<FolderInput size={19} aria-hidden="true" />} description="Other Minecraft launchers on this computer. Pick the ones you want, and their worlds, mods and settings become instances in Wisp.">
      <div className="pt-3">
        <BringOver />
      </div>
    </Panel>
  );
}
