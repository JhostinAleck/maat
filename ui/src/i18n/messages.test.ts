import { detectLocale } from "./messages";

test.each([
  [["es-CO", "en"], "es"],
  [["en-US"], "en"],
  [["fr-FR", "es"], "es"],
  [["fr-FR"], "en"],
  [[], "en"],
] as const)("detectLocale(%j) is %s", (preferred, expected) => {
  expect(detectLocale(preferred)).toBe(expected);
});
