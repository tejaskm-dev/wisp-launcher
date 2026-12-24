import { expect, test } from "vitest";
import { drawnAt } from "./copyCard";

test("a drawn picture is found from its path, on Windows too", () => {
  const found = { entry: "1a2a33653c2ba952f2c", kind: "spot" };
  expect(drawnAt("journal/album/1a2a33653c2ba952f2c.spot.jpg")).toEqual(found);
  expect(drawnAt("journal\\album\\1a2a33653c2ba952f2c.spot.jpg")).toEqual(found);
  expect(drawnAt("instances/one/minecraft/screenshots/2026-12-24.png")).toBeNull();
});
