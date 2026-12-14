import type { Material, NativeView } from "../../data/types";
import { cn } from "../../lib/cn";
import { NATIVE_VIEWS, nativeView } from "../modern/NativeWorld";

const BUTTONS = import.meta.glob<string>("../../assets/native/*/btn.webp", { eager: true, import: "default" });

/** Native's button styles, in the order the picker shows them; Moss is the default. */
const MATERIALS: { value: Material; label: string }[] = [
  { value: "moss", label: "Moss" },
  { value: "oak", label: "Oak" },
  { value: "birch", label: "Birch" },
  { value: "sakura", label: "Cherry" },
  { value: "sandstone", label: "Sandstone" },
  { value: "snow", label: "Snow" },
  { value: "copper", label: "Copper" },
  { value: "verdigris", label: "Verdigris" },
  { value: "amethyst", label: "Amethyst" },
  { value: "crimson", label: "Crimson" },
  { value: "deepslate", label: "Deepslate" },
];

/** Settings → Appearance, in Native: the button style, each shown as its own button. */
export function MaterialPicker({ value, onChange }: { value: Material; onChange: (material: Material) => void }) {
  return (
    <div role="radiogroup" aria-label="Button style" className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-2.5">
      {MATERIALS.map((material) => {
        const chosen = material.value === value;
        return (
          <button
            key={material.value}
            type="button"
            role="radio"
            aria-checked={chosen}
            onClick={() => onChange(material.value)}
            className={cn(
              "native-pick group flex flex-col items-center gap-1.5 p-2 pb-1.5 text-[12.5px] font-semibold transition-transform duration-300 ease-out-expo",
              chosen ? "text-cream" : "text-mute hover:-translate-y-0.5 hover:text-cream",
            )}
          >
            <img src={BUTTONS[`../../assets/native/${material.value}/btn.webp`]} alt="" draggable={false} className="block h-[30px] w-full object-fill" />
            {material.label}
          </button>
        );
      })}
    </div>
  );
}

/** Settings → Appearance, in Native: the world picture behind the window. */
export function ViewPicker({ value, onChange }: { value: NativeView; onChange: (view: NativeView) => void }) {
  return (
    <div role="radiogroup" aria-label="World" className="grid grid-cols-[repeat(auto-fill,minmax(140px,1fr))] gap-2.5">
      {NATIVE_VIEWS.map((view) => {
        const chosen = view.value === value;
        return (
          <button
            key={view.value}
            type="button"
            role="radio"
            aria-checked={chosen}
            onClick={() => onChange(view.value)}
            className={cn("native-pick group flex flex-col gap-1.5 p-1.5 pb-1.5 text-left text-[12.5px] font-semibold", chosen ? "text-cream" : "text-mute hover:text-cream")}
          >
            <span className="relative block aspect-[2/1] overflow-hidden">
              <img
                src={nativeView(view.value).thumb}
                alt=""
                draggable={false}
                className="absolute inset-0 size-full object-cover transition-transform duration-500 ease-out-expo group-hover:scale-105"
              />
            </span>
            <span className="px-0.5">{view.label}</span>
          </button>
        );
      })}
    </div>
  );
}
