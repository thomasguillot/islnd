import { defineConfig } from "astro/config";
import { coastStyles } from "./src/lib/coast-styles";
import { site } from "./src/site";

const stylesId = "virtual:coast.css";

export default defineConfig({
  site: site.url,
  build: { inlineStylesheets: "never" },
  devToolbar: { enabled: false },
  vite: {
    build: { assetsInlineLimit: 0 },
    plugins: [
      {
        name: "coast-styles",
        resolveId: (id) => (id === stylesId ? `\0${stylesId}` : undefined),
        load: (id) => (id === `\0${stylesId}` ? coastStyles() : undefined),
      },
    ],
  },
});
