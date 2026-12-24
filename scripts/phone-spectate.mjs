// Builds the world view the phone apps show into one page they carry with them:
//
//   node scripts/phone-spectate.mjs
//
// The page says which source it was made from; src/spectate/view.test.ts checks it's this one.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const at = (path) => fileURLToPath(new URL(`../${path}`, import.meta.url));

export const madeFrom = (view, phone) => createHash("sha256").update(view).update(phone).digest("hex").slice(0, 16);

if (import.meta.url.startsWith("file:") && process.argv[1] === fileURLToPath(import.meta.url)) {
  const from = madeFrom(readFileSync(at("src/spectate/view.ts"), "utf8"), readFileSync(at("src/spectate/phone.ts"), "utf8"));
  const made = await build({
    configFile: false,
    logLevel: "warn",
    build: { write: false, target: ["safari16.4", "chrome100"], lib: { entry: at("src/spectate/phone.ts"), formats: ["iife"], name: "page" } },
  });
  const code = (Array.isArray(made) ? made[0] : made).output[0].code.replaceAll("</script", "<\\/script");
  const art = (name) => `url(data:image/webp;base64,${readFileSync(at(`phone/ios/Art/${name}.webp`)).toString("base64")})`;
  const page = `<!doctype html>
<!-- Made by scripts/phone-spectate.mjs from ${from}. Change src/spectate instead. -->
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover">
<style>
html, body { margin: 0; height: 100%; overflow: hidden; background: #0d0a09; -webkit-user-select: none; user-select: none; -webkit-touch-callout: none; -webkit-tap-highlight-color: transparent; }
canvas, #stage, #names { position: absolute; inset: 0; width: 100%; height: 100%; }
canvas { display: block; touch-action: none; }
#names { pointer-events: none; overflow: hidden; }
#names span { position: absolute; left: 0; top: 0; padding: 2px 7px; border-radius: 4px; background: rgba(13, 10, 9, .62); color: #f4e9d8; font: 700 12px system-ui, sans-serif; white-space: nowrap; }
html, #steer * { touch-action: none; }
#edge { position: absolute; left: 50%; top: 36%; transform: translateX(-50%); padding: 9px 14px; border-radius: 8px; background: rgba(13, 10, 9, .72); color: #f4e9d8; font: 600 15px system-ui, sans-serif; white-space: nowrap; pointer-events: none; opacity: 0; transition: opacity .3s; }
#edge.on { opacity: 1; }
#steer { --left: 22px; --right: 22px; --bottom: 96px; position: absolute; inset: 0; pointer-events: none; opacity: 0; transition: opacity .25s; }
#steer.on { opacity: 1; }
#steer.on #zone, #steer.on [data-way] { pointer-events: auto; }
#zone { position: absolute; left: 0; bottom: calc(var(--bottom) - 14px); width: calc(var(--left) + 172px); height: 186px; }
#ring { position: absolute; left: var(--left); bottom: 14px; width: 114px; height: 114px; border: 2px solid rgba(244, 176, 78, .5); border-radius: 50%; background: rgba(13, 10, 9, .5); pointer-events: none; }
#knob { position: absolute; left: 27px; top: 27px; width: 60px; height: 60px; border-radius: 50%; background: ${art("lantern-off")} center / 30px auto no-repeat rgba(13, 10, 9, .75); }
#knob::after { content: ""; position: absolute; inset: 0; background: ${art("lantern-on")} center / 30px auto no-repeat; opacity: 0; transition: opacity .3s; }
.flying #knob::after { opacity: 1; }
#steer:not(.flying) #ring, #steer:not(.flying) #knob { transition: transform .22s cubic-bezier(.2, 1.3, .4, 1); }
[data-way] { position: absolute; right: var(--right); bottom: var(--bottom); width: 58px; height: 58px; border-radius: 50%; background: rgba(13, 10, 9, .6); }
[data-way="1"] { margin-bottom: 68px; }
[data-way]::after { content: ""; position: absolute; inset: 0; background: ${art("i-chevron")} center / 20px auto no-repeat; transform: rotate(90deg); }
[data-way="1"]::after { transform: rotate(-90deg); }
[data-way].held { background: rgba(13, 10, 9, .92); }
</style>
<div id="stage"></div><div id="names"></div><div id="edge" role="status">Nobody has explored past here yet</div>
<div id="steer"><div id="zone" aria-label="Fly"><div id="ring"><div id="knob"></div></div></div><div data-way="1" role="button" aria-label="Up"></div><div data-way="-1" role="button" aria-label="Down"></div></div>
<script>${code}</script>
</html>
`;
  mkdirSync(at("phone/spectate"), { recursive: true });
  writeFileSync(at("phone/spectate/spectate.html"), page);
  console.log(`phone/spectate/spectate.html, ${Math.round(page.length / 1024)} KB`);
}
