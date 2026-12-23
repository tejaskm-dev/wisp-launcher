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
</style>
<div id="stage"></div><div id="names"></div>
<script>${code}</script>
</html>
`;
  mkdirSync(at("phone/spectate"), { recursive: true });
  writeFileSync(at("phone/spectate/spectate.html"), page);
  console.log(`phone/spectate/spectate.html, ${Math.round(page.length / 1024)} KB`);
}
