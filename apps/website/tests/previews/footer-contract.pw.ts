import { expect, test } from "@playwright/test";

import { openLandingPage } from "./support";

test.describe("shared footer contract", () => {
  test.beforeEach(async ({ page }) => {
    await openLandingPage(page);
  });

  test("keeps the product message, destinations, and typography explicit", async ({
    page,
  }) => {
    const footer = page.locator(".site-footer");
    await footer.scrollIntoViewIfNeeded();
    await expect(footer).toBeVisible();

    const wordmark = footer.getByRole("link", { name: "Chaft home" });
    await expect(wordmark).toHaveText(/chaft/);
    await expect(wordmark).toHaveAttribute("href", "/");
    const footerMarkImg = wordmark.locator("img");
    await expect(footerMarkImg).toBeVisible();
    expect(
      await footerMarkImg.evaluate(
        (img) => img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0,
      ),
    ).toBe(true);
    await expect(footer.locator(".site-footer__lead > p").first()).toHaveText(
      "Open-source desktop chat for small teams.",
    );

    const navigation = footer.getByRole("navigation", { name: "Footer navigation" });
    await expect(navigation.locator(".footer-nav__group")).toHaveCount(4);
    await expect(navigation.locator(".footer-nav__group > p")).toHaveText([
      "Product",
      "Learn",
      "Project",
      "Legal",
    ]);
    await expect(footer.locator(".site-footer__status")).toContainText(
      "macOS Apple Developer ID signed & notarized",
    );

    for (const [label, href] of [
      ["Download", "/download/"],
      ["Documentation", "/docs/"],
      ["Releases", "/releases/"],
      ["Security", "/security/"],
      ["Source", "https://github.com/Jurshsmith/chaft"],
      [
        "AGPL-3.0-or-later",
        "https://github.com/Jurshsmith/chaft/blob/main/LICENSE",
      ],
      ["Font license", "/licenses/OFL-Geist.txt"],
    ] as const) {
      await expect(footer.getByRole("link", { name: label, exact: true })).toHaveAttribute(
        "href",
        href,
      );
    }

    const [bodyFont, wordmarkFont, navigationFont] = await Promise.all([
      footer
        .locator(".site-footer__lead > p")
        .first()
        .evaluate((element) => getComputedStyle(element).fontFamily),
      wordmark.evaluate((element) => getComputedStyle(element).fontFamily),
      navigation.evaluate((element) => getComputedStyle(element).fontFamily),
    ]);
    expect(bodyFont).toContain("Geist");
    expect(wordmarkFont).toContain("Geist");
    expect(navigationFont).toContain("Geist");
  });
});
