// SPDX-License-Identifier: GPL-3.0-or-later
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";

export default defineConfig({
  site: "https://mattijsf.github.io",
  base: "/walkit",
  integrations: [
    starlight({
      title: "walkit",
      description: "A Winamp skin engine, as a library.",
      favicon: "/favicon.svg",
      logo: {
        src: "./src/assets/logo.svg",
      },
      customCss: ["./src/styles/custom.css"],
      head: [
        { tag: "meta", attrs: { name: "theme-color", content: "#5ce0b8" } },
        { tag: "link", attrs: { rel: "apple-touch-icon", href: "/walkit/icon-192.png" } },
      ],
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/mattijsf/walkit" }],
      editLink: { baseUrl: "https://github.com/mattijsf/walkit/edit/main/docs/" },
      sidebar: [
        { label: "Start", items: ["introduction", "how-it-works", "wasabi-base", "base-skin", "examples"] },
        {
          label: "Skinning Workshop",
          items: [
            { label: "Start Here & Anatomy", link: "/skinning/" },
            {
              label: "Launch walkit-studio ↗",
              link: "https://mattijsf.github.io/walkit-studio/",
              attrs: { target: "_blank", rel: "noopener" },
            },
            { label: "walkit-studio Guide", slug: "skinning/tools/studio" },
            {
              label: "Classic Skins (.wsz)",
              items: [
                "skinning/classic/anatomy",
                "skinning/classic/sprite-sheets",
                "skinning/classic/config-and-regions",
                "skinning/classic/cursors-and-extra-windows",
              ],
            },
            {
              label: "Modern Skins (.wal)",
              items: [
                "skinning/modern/overview",
                "skinning/modern/layout-and-positioning",
                "skinning/modern/controls-and-actions",
                "skinning/modern/themes-and-fonts",
                "skinning/modern/high-density-assets",
                "skinning/modern/multi-window-and-eq",
                "skinning/modern/maki-scripting",
                "skinning/modern/xml-reference",
                "skinning/modern/maki-reference",
                "skinning/modern/gotchas",
              ],
            },
            "skinning/modern/example-skins",
          ],
        },
        { label: "Hosts", items: ["rust", "web", "android"] },
        { label: "Reference", items: ["draw-list", "api-reference"] },
        { label: "Engine", items: ["traces", "contributing"] },
        {
          label: "Links",
          items: [
            {
              label: "Live demo (Web) ↗",
              link: "/demo/",
              attrs: { target: "_blank", rel: "noopener" },
            },
            {
              label: "Rust API (rustdoc) ↗",
              link: "/api/walkit/",
              attrs: { target: "_blank", rel: "noopener" },
            },
            {
              label: "crates.io/crates/walkit ↗",
              link: "https://crates.io/crates/walkit",
              attrs: { target: "_blank", rel: "noopener noreferrer" },
            },
          ],
        },
      ],
    }),
  ],
});
