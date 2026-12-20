import { readFileSync } from "node:fs";
import { defineCollection } from "astro:content";
import { glob, type Loader } from "astro/loaders";
import { docsSchema } from "@astrojs/starlight/schema";

// Guides stay plain Markdown for GitHub readers; the title comes from each file's first "# " line.
const guides = glob({
  pattern: "*.md",
  base: "../docs/guide",
  generateId: ({ entry }) => (entry === "README.md" ? "docs" : `docs/${entry.replace(/\.md$/, "")}`),
});

const loader: Loader = {
  name: "wick-guides",
  load: (ctx) =>
    guides.load({
      ...ctx,
      parseData: (entry) => {
        const title = /^# (.+)$/m.exec(readFileSync(entry.filePath!, "utf8"))?.[1] ?? entry.id;
        return ctx.parseData({ ...entry, data: { title, ...entry.data } });
      },
    }),
};

export const collections = { docs: defineCollection({ loader, schema: docsSchema() }) };
