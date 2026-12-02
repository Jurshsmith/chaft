import { readFileSync } from "node:fs";

import { expect, test } from "@playwright/test";

import { expectedPreviewHero, openLandingPage } from "./support";

interface ReleaseManifest {
  assets: Array<{
    arch: string;
    available: boolean;
    id: string;
    os: "windows" | "macos" | "linux";
    url: string;
  }>;
  version: string;
}

const release = JSON.parse(
  readFileSync(new URL("../../src/data/release-manifest.json", import.meta.url), "utf8"),
) as ReleaseManifest;

test.describe("production landing-page product story", () => {
  test.skip(
    expectedPreviewHero !== undefined,
    "Preview branches have their own hero contract",
  );

  test.beforeEach(async ({ page }) => {
    await openLandingPage(page);
  });

  test("leads with editorial hero artwork, interactive macOS showcase, chapters, and direct downloads", async ({
    page,
  }) => {
    const hero = page.locator(".hero[data-chaft-hero='baseline']");
    await expect(hero).toBeVisible();
    await expect(hero.getByRole("heading", { level: 1 })).toHaveText(
      "Team chat without a central server.",
    );

    await expect(
      hero.getByRole("link", { name: /(?:download for macos|view the early build)/i }),
    ).toHaveAttribute("href", "/download/");
    await expect(hero.locator(".hero__note")).toContainText(
      /available now for macos.*windows and linux coming soon/i,
    );
    await expect(hero.getByRole("link", { name: /see how it works/i })).toHaveAttribute(
      "href",
      "#how-it-works",
    );

    await expect(hero.locator(".hero__img")).toBeVisible();

    const tabs = page.locator("[data-product-tabs]");
    await expect(tabs).toBeVisible();
    await expect(tabs.locator("#panel-rooms")).toContainText("release-note.md");
    await tabs.getByRole("tab", { name: /Local Search/i }).click();
    await expect(tabs.locator("#panel-search")).toBeVisible();
    await expect(tabs.locator("#panel-search")).toContainText("3 local hits");
    await tabs.getByRole("tab", { name: /Direct Peer Sync/i }).click();
    await expect(tabs.locator("#panel-sync")).toBeVisible();
    await expect(tabs.locator("#panel-sync")).toContainText("Optional replica");

    const workspace = page.locator("#product");
    await expect(workspace.getByRole("heading", { level: 2 })).toHaveText(
      "Everyday team chat, running locally.",
    );
    await expect(workspace.locator(".chapter__list > li")).toHaveCount(3);
    await expect(workspace.locator(".chapter__plate img")).toBeVisible();

    const operatingModel = page.locator("#how-it-works");
    await expect(operatingModel.getByRole("heading", { level: 2 })).toHaveText(
      "Create, invite, then sync.",
    );
    await expect(operatingModel.locator(".sync-steps > li")).toHaveCount(3);
    await expect(operatingModel.locator(".sync-steps h3")).toHaveText([
      "Create",
      "Invite",
      "Sync",
    ]);

    const ownership = page.locator("#ownership");
    await expect(ownership.getByRole("heading", { level: 2 })).toHaveText(
      "Your keys. Your devices. Clear boundaries.",
    );

    const community = page.locator("[data-community-story]");
    await expect(community).toHaveCount(1);
    await expect(community.getByRole("heading", { level: 2 })).toHaveText(
      /Built in the open\.\s*Strengthened by every contribution\./,
    );
    await expect(community.locator(".community-story__plate img")).toBeVisible();
    await expect(
      community.getByRole("link", { name: /Open a public issue/i }),
    ).toHaveAttribute("href", "https://github.com/Jurshsmith/chaft/issues");
    await expect(
      community.getByRole("link", { name: /Private vulnerability reporting/i }),
    ).toHaveAttribute(
      "href",
      "https://github.com/Jurshsmith/chaft/blob/main/SECURITY.md",
    );

    const downloadBand = page.locator("[data-direct-download]");
    await expect(downloadBand).toBeVisible();
    await expect(downloadBand.getByRole("heading", { level: 2 })).toHaveText(
      "Ready for your Mac.",
    );
    for (const asset of release.assets.filter(
      ({ available, os }) => available && os === "macos",
    )) {
      await expect(
        downloadBand.locator(`[data-home-download="${asset.id}"]`),
      ).toHaveAttribute("href", asset.url);
    }
  });

  test("omits alarmist warning banners on the homepage and stays responsive", async ({
    page,
  }) => {
    await expect(page.locator("main .canary-notice__warning")).toHaveCount(0);
    await expect(page.locator("main [data-release-warning]")).toHaveCount(0);
    await expect(page.locator("main")).not.toContainText(
      "Do not use Chaft canary builds for sensitive or production communication.",
    );

    const layout = await page.evaluate(() => ({
      documentWidth: document.documentElement.scrollWidth,
      viewportWidth: document.documentElement.clientWidth,
    }));
    expect(layout.documentWidth).toBeLessThanOrEqual(layout.viewportWidth);

    const viewport = page.viewportSize();
    if (viewport && viewport.width >= 980) {
      const drawer = page.locator("[data-header-drawer]");
      await drawer.locator("summary").click();
      await expect(drawer).toHaveAttribute("open", "");
      await expect(drawer.locator(".header-drawer__item")).toHaveCount(2);
      await page.keyboard.press("Escape");
      await expect(drawer).not.toHaveAttribute("open", "");
    }

    if (viewport && viewport.width <= 680) {
      const mobileMenu = page.locator("[data-mobile-nav]");
      await mobileMenu.locator("summary").click();
      await expect(mobileMenu).toHaveAttribute("open", "");
      await expect(mobileMenu.locator("nav")).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(mobileMenu).not.toHaveAttribute("open", "");

      const heroButtonHeights = await page
        .locator(".hero__actions .button")
        .evaluateAll((buttons) =>
          buttons.map((button) => button.getBoundingClientRect().height),
        );
      expect(Math.max(...heroButtonHeights)).toBeLessThanOrEqual(64);
    }
  });
});
