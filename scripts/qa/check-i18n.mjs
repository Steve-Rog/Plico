// Fails when the it-IT / en-US / zh-CN locale files do not have exactly the same keys.
// Usage (repo root): node scripts/qa/check-i18n.mjs
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "..", "..", "src", "locales");
const languages = ["it-IT", "en-US", "zh-CN"];

const flatten = (value, prefix = "") => {
  return Object.entries(value).flatMap(([key, child]) => {
    return child && typeof child === "object"
      ? flatten(child, `${prefix}${key}.`)
      : [`${prefix}${key}`];
  });
};

let failed = false;
for (const file of readdirSync(join(root, "en-US"))) {
  const keys = Object.fromEntries(
    languages.map((language) => {
      const json = JSON.parse(readFileSync(join(root, language, file), "utf8"));

      return [language, new Set(flatten(json))];
    }),
  );
  for (const language of languages) {
    const missing = [...keys["en-US"]].filter((key) => {
      return !keys[language].has(key);
    });
    const extra = [...keys[language]].filter((key) => {
      return !keys["en-US"].has(key);
    });
    if (missing.length || extra.length) {
      failed = true;
      console.log(`${language}/${file}`, { extra, missing });
    }
  }
}

console.log(failed ? "i18n: MISMATCH" : "i18n: all locales in sync");
process.exit(failed ? 1 : 0);
