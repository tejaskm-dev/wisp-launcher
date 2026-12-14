import { Box, Download, Globe, Palette, Plus, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import { Choice, Divider, Row } from "../settings/parts";
import { Button } from "../ui/Button";
import { Chips } from "../ui/Chips";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { ErrorState } from "../ui/ErrorState";
import { Page, Panel } from "../ui/Page";
import { PageHeader } from "../ui/PageHeader";
import { MenuItem, Popover } from "../ui/Popover";
import { ProgressBar } from "../ui/ProgressBar";
import { Segmented } from "../ui/Segmented";
import { Select } from "../ui/Select";
import { Slider } from "../ui/Slider";
import { Toggle } from "../ui/Toggle";

/**
 * Every shared control on one page, for checking a look in the browser preview: open the dev
 * server with ?kit. Never part of the app.
 */
export function KitSheet() {
  const [on, setOn] = useState(true);
  const [off, setOff] = useState(false);
  const [mode, setMode] = useState<"full" | "quick" | "off">("full");
  const [sort, setSort] = useState<"recent" | "name" | "size">("recent");
  const [version, setVersion] = useState<"26.3" | "26.2" | "1.21.4">("26.3");
  const [memory, setMemory] = useState(6);
  const [dialog, setDialog] = useState(false);
  const [menu, setMenu] = useState(false);
  const menuRef = useRef<HTMLButtonElement>(null);
  return (
    <Page>
      <PageHeader title="Kit" subtitle="Every shared control, in the look that's on. For checking the Modern kit against Classic." actions={<Button icon={Plus}>New instance</Button>} />
      <div className="grid grid-cols-1 gap-6 xl:grid-cols-2">
        <Panel title="Buttons and choices" icon={<Palette size={19} aria-hidden="true" />} description="Primary, secondary, chips and segmented choices.">
          <div className="flex flex-wrap items-center gap-3 py-3">
            <Button icon={Download}>Install</Button>
            <Button variant="secondary" icon={Globe}>
              Open folder
            </Button>
            <Button size="lg">Create world</Button>
            <Button disabled>Disabled</Button>
          </div>
          <Divider />
          <Row label="Startup animation" description="A segmented choice.">
            <Segmented label="Startup" value={mode} options={[{ value: "full", label: "Full" }, { value: "quick", label: "Quick" }, { value: "off", label: "Off" }]} onChange={setMode} />
          </Row>
          <Divider />
          <Row label="Sort" description="Filter chips.">
            <Chips label="Sort" value={sort} options={[{ value: "recent", label: "Last played" }, { value: "name", label: "Name" }, { value: "size", label: "Size" }]} onChange={setSort} />
          </Row>
          <Divider />
          <Row label="Motion" description="Settings choice chips.">
            <Choice label="Motion" value={sort} options={[{ value: "recent", label: "Match my computer" }, { value: "name", label: "Reduced" }, { value: "size", label: "Full" }]} onChange={setSort} />
          </Row>
        </Panel>
        <Panel title="Switches and fields" icon={<Box size={19} aria-hidden="true" />} description="Toggles, a dropdown, a slider and progress.">
          <Toggle label="Keep worlds in sync" description="Switched on." checked={on} onChange={setOn} />
          <Divider />
          <Toggle label="Show snapshots" description="Switched off." checked={off} onChange={setOff} />
          <Divider />
          <Row label="Version" description="A dropdown.">
            <Select label="Version" value={version} options={[{ value: "26.3", label: "26.3", note: "Latest" }, { value: "26.2", label: "26.2" }, { value: "1.21.4", label: "1.21.4" }]} onChange={setVersion} className="w-40" />
          </Row>
          <Divider />
          <Slider label="Memory" value={memory} min={2} max={16} step={1} onChange={setMemory} format={(value) => `${value} GB`} />
          <Divider />
          <div className="flex flex-col gap-4 py-4">
            <ProgressBar value={0.62} label="Downloading" />
            <ProgressBar value={null} label="Waiting" />
          </div>
          <Divider />
          <div className="flex flex-wrap gap-3 py-3">
            <button ref={menuRef} type="button" onClick={() => setMenu(true)} className="rounded-full border border-cream/15 px-4 py-2 text-sm font-semibold">
              Open a menu
            </button>
            <Button variant="secondary" onClick={() => setDialog(true)}>
              Open a dialog
            </Button>
          </div>
        </Panel>
      </div>
      <div className="grid grid-cols-1 gap-6 xl:grid-cols-3">
        {["Lantern Hollow", "Frostpeak", "Sakura Vale"].map((name) => (
          <div key={name} className="wisp-card lift p-5">
            <p className="font-display text-2xl">{name}</p>
            <p className="mt-1 text-sm text-mute">A card (wisp-card), as world and modpack cards use.</p>
          </div>
        ))}
      </div>
      <ErrorState title="Couldn't reach Modrinth" body="Check your connection, then try again." onRetry={() => {}} />
      <EmptyState pose="map" title="No worlds yet" body="Bring them over from another launcher, or start a new one." actions={<Button icon={Download}>Import worlds</Button>} />
      <Popover open={menu} anchorRef={menuRef} placement="bottom-start" onClose={() => setMenu(false)} label="Menu" className="w-[260px]">
        <MenuItem icon={<Globe size={16} />} label="Lantern Hollow" hint="Vanilla Survival" checked onSelect={() => setMenu(false)} />
        <MenuItem icon={<Globe size={16} />} label="Frostpeak" hint="Vanilla Survival" checked={false} onSelect={() => setMenu(false)} />
        <MenuItem icon={<Trash2 size={16} />} label="Delete" onSelect={() => setMenu(false)} />
      </Popover>
      <Dialog
        open={dialog}
        onClose={() => setDialog(false)}
        title="Create an instance"
        description="Pick a version to play."
        footer={
          <>
            <Button variant="secondary" onClick={() => setDialog(false)}>
              Cancel
            </Button>
            <Button onClick={() => setDialog(false)}>Create</Button>
          </>
        }
      >
        <Toggle label="Add Fabric" description="Lets you add mods later." checked={on} onChange={setOn} />
        <Divider />
        <Row label="Version">
          <Select label="Version" value={version} options={[{ value: "26.3", label: "26.3", note: "Latest" }, { value: "26.2", label: "26.2" }, { value: "1.21.4", label: "1.21.4" }]} onChange={setVersion} className="w-40" />
        </Row>
      </Dialog>
    </Page>
  );
}
