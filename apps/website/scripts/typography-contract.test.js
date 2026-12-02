import { existsSync, readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

const websiteRoot = new URL("../", import.meta.url);

function read(pathname) {
  return readFileSync(new URL(pathname, websiteRoot), "utf8");
}

describe("website typography contract", () => {
  it("does not depend on a remote font stylesheet", () => {
    const layout = read("src/layouts/BaseLayout.astro");

    expect(layout).not.toContain("fontshare.com");
    expect(layout).not.toContain("fonts.googleapis.com");
    expect(layout).not.toMatch(/<link[^>]+rel=["']stylesheet["']/);
  });

  it("uses self-hosted Geist across UI and body copy and Geist Mono for technical metadata", () => {
    const stylesheet = read("src/styles/global.css");

    expect(stylesheet).toContain(
      '--font-ui: "Geist", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;',
    );
    expect(stylesheet).toContain("--font-body: var(--font-ui);");
    expect(stylesheet).toContain("--font-editorial: var(--font-ui);");
    expect(stylesheet).toContain(
      '--font-mono: "Geist Mono", ui-monospace, "SFMono-Regular", Menlo, monospace;',
    );
    expect(stylesheet).not.toContain("Chillax");
    expect(stylesheet).toMatch(/body\s*\{[\s\S]*?font-family:\s*var\(--font-ui\);/);
    expect(stylesheet).toMatch(
      /h1,\s*h2,\s*h3\s*\{[\s\S]*?font-family:\s*var\(--font-ui\);/,
    );
    expect(stylesheet).toMatch(
      /\.body-copy,[\s\S]*?font-family:\s*var\(--font-body\);/,
    );
  });

  it("bundles the licensed Geist, Geist Mono, and preview Space Grotesk font files", () => {
    for (const pathname of [
      "src/assets/fonts/Geist-Regular-latin.woff2",
      "src/assets/fonts/Geist-Medium-latin.woff2",
      "src/assets/fonts/Geist-SemiBold-latin.woff2",
      "src/assets/fonts/GeistMono-Regular-latin.woff2",
      "src/assets/fonts/GeistMono-Medium-latin.woff2",
      "public/licenses/OFL-Geist.txt",
      "src/assets/fonts/SpaceGrotesk-Regular-latin.woff2",
      "src/assets/fonts/SpaceGrotesk-Medium-latin.woff2",
      "public/licenses/OFL-SpaceGrotesk.txt",
    ]) {
      expect(existsSync(new URL(pathname, websiteRoot))).toBe(true);
    }
  });
});
