import { fileURLToPath } from "node:url";
import {
  defineConfig,
  presetIcons,
  presetWind4,
  transformerDirectives,
  transformerVariantGroup,
} from "unocss";
import { presetAntdColors } from "./src/unocss/presetAntdColors";
import { presetMotion } from "./src/unocss/presetMotion";

/** `src/` of this checkout, as a regex prefix (Vite module ids use forward slashes). */
const SRC_DIR = fileURLToPath(new URL("./src/", import.meta.url))
  .replaceAll("\\", "/")
  .replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export default defineConfig({
  content: {
    pipeline: {
      // UnoCSS's default list plus the plain `.ts` modules under this checkout's `src/`: a class
      // that appeared only in a `.ts` file (option lists with icons, shared class constants) was
      // dropped from the build unless the file carried `/* @unocss-include */`.
      include: [
        /\.(vue|svelte|[jt]sx|vine.ts|mdx?|astro|elm|php|phtml|marko|html)($|\?)/,
        new RegExp(`^${SRC_DIR}.+\\.ts($|\\?)`),
      ],
    },
  },
  presets: [presetWind4(), presetAntdColors(), presetMotion(), presetIcons()],
  transformers: [
    transformerVariantGroup(),
    transformerDirectives({
      applyVariable: ["--uno"],
    }),
  ],
});
