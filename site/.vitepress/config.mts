import { defineConfig } from "vitepress";

const url = "https://huulanka.github.io/roastmcp/";
const repo = "https://github.com/huulanka/roastmcp";
const description =
  "Open-source coffee roasting software for home roasters: live curves, profiles, a roast archive and an AI interface over MCP. Try it in the simulator.";

export default defineConfig({
  title: "RoastMCP",
  description,
  lang: "en",
  base: "/roastmcp/",
  cleanUrls: true,
  lastUpdated: true,
  sitemap: { hostname: url },
  head: [["link", { rel: "icon", type: "image/svg+xml", href: "/roastmcp/logo.svg" }]],
  transformPageData(page) {
    const path = page.relativePath.replace(/(^|\/)index\.md$/, "$1").replace(/\.md$/, "");
    const title = page.frontmatter.layout === "home" ? "RoastMCP" : `${page.title} | RoastMCP`;
    page.frontmatter.head ??= [];
    page.frontmatter.head.push(
      ["link", { rel: "canonical", href: url + path }],
      ["meta", { property: "og:type", content: "website" }],
      ["meta", { property: "og:title", content: title }],
      ["meta", { property: "og:description", content: page.description || description }],
      ["meta", { property: "og:url", content: url + path }],
      ["meta", { property: "og:image", content: `${url}images/social.png` }],
      ["meta", { name: "twitter:card", content: "summary_large_image" }],
    );
  },
  themeConfig: {
    logo: "/logo.svg",
    nav: [
      { text: "Guide", link: "/install" },
      { text: "Safety", link: "/safety" },
      { text: "Releases", link: `${repo}/releases` },
    ],
    sidebar: [
      {
        text: "Start",
        items: [
          { text: "Install", link: "/install" },
          { text: "First roast in the simulator", link: "/simulator" },
          { text: "What it can do", link: "/tour" },
        ],
      },
      {
        text: "Use it",
        items: [
          { text: "Roast with an AI", link: "/ai" },
          { text: "Safety", link: "/safety" },
          { text: "Roasters", link: "/roasters" },
        ],
      },
      {
        text: "Good to know",
        items: [
          { text: "RoastMCP and Artisan", link: "/artisan" },
          { text: "Questions", link: "/faq" },
        ],
      },
    ],
    socialLinks: [{ icon: "github", link: repo }],
    search: { provider: "local" },
    editLink: { pattern: `${repo}/edit/main/site/:path`, text: "Suggest a change to this page" },
    footer: {
      message:
        "Apache License 2.0, without warranty. Never leave a roast unattended. Not affiliated with Artisan.",
    },
  },
});
