import { expect, test, type Page } from "@playwright/test";

import { expectedPreviewHero } from "./support";

interface SectionDockState {
  centerInSection: boolean;
  dockDelta: number;
  headerBottom: number;
  scrollY: number;
  sectionTop: number;
  topEdgeInSection: boolean;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

async function openPage(page: Page, path: string) {
  await page.emulateMedia({
    colorScheme: "light",
    reducedMotion: "no-preference",
  });
  const response = await page.goto(path, { waitUntil: "domcontentloaded" });
  expect(response?.ok()).toBe(true);
  await page.evaluate(async () => {
    await document.fonts.ready;
  });
  await expect(page.locator("main")).toBeVisible();
}

async function measureSectionDock(
  page: Page,
  selector: string,
): Promise<SectionDockState | null> {
  return page.evaluate((sectionSelector) => {
    const header = document.querySelector(".site-header");
    const section = document.querySelector(sectionSelector);
    if (!(header instanceof HTMLElement) || !(section instanceof HTMLElement)) {
      return null;
    }

    const headerRect = header.getBoundingClientRect();
    const sectionRect = section.getBoundingClientRect();
    const probeX = Math.round(window.innerWidth / 2);

    const topProbeY = Math.round(
      Math.min(window.innerHeight - 8, headerRect.bottom + 12),
    );
    const topEl = document.elementFromPoint(probeX, topProbeY);
    const topEdgeInSection =
      topEl !== null && (topEl === section || section.contains(topEl));

    const visibleTop = Math.max(headerRect.bottom + 24, sectionRect.top + 24);
    const visibleBottom = Math.min(window.innerHeight - 24, sectionRect.bottom - 24);
    const centerY =
      visibleBottom >= visibleTop
        ? Math.round(
            Math.min(visibleBottom, Math.max(visibleTop, window.innerHeight / 2)),
          )
        : topProbeY;
    const centerEl = document.elementFromPoint(probeX, centerY);
    const centerInSection =
      centerEl !== null && (centerEl === section || section.contains(centerEl));

    return {
      centerInSection,
      dockDelta: Math.abs(sectionRect.top - headerRect.bottom),
      headerBottom: headerRect.bottom,
      scrollY: window.scrollY,
      sectionTop: sectionRect.top,
      topEdgeInSection,
    };
  }, selector);
}

async function expectSectionDockedBelowHeader(
  page: Page,
  selector: string,
): Promise<SectionDockState> {
  let latest: SectionDockState | null = null;
  await expect
    .poll(
      async () => {
        latest = await measureSectionDock(page, selector);
        if (!latest) return false;
        return (
          latest.dockDelta <= 4 &&
          latest.topEdgeInSection &&
          latest.centerInSection
        );
      },
      {
        message: `Expected ${selector} to dock cleanly below .site-header and be visibly topmost`,
        timeout: 6_000,
      },
    )
    .toBe(true);

  expect(latest).not.toBeNull();
  return latest!;
}

async function expectHeadingUnobscured(page: Page, sectionSelector: string) {
  const unobscured = await page.evaluate((selector) => {
    const header = document.querySelector(".site-header");
    const section = document.querySelector(selector);
    const heading = section?.querySelector("h2");
    if (
      !(header instanceof HTMLElement) ||
      !(section instanceof HTMLElement) ||
      !(heading instanceof HTMLElement)
    ) {
      return false;
    }

    const headerRect = header.getBoundingClientRect();
    const headingRect = heading.getBoundingClientRect();
    if (
      headingRect.top < headerRect.bottom - 1 ||
      headingRect.bottom > window.innerHeight + 1
    ) {
      return false;
    }

    const probeX = Math.round(headingRect.left + Math.min(headingRect.width / 2, 40));
    const probeY = Math.round(headingRect.top + headingRect.height / 2);
    const hit = document.elementFromPoint(probeX, probeY);
    return hit !== null && (hit === section || section.contains(hit));
  }, sectionSelector);

  expect(unobscured).toBe(true);
}

async function scrollToFooter(page: Page) {
  await page.evaluate(() => {
    const footer = document.querySelector("footer");
    if (footer instanceof HTMLElement) {
      footer.scrollIntoView({ behavior: "instant", block: "end" });
    } else {
      window.scrollTo({
        top: document.documentElement.scrollHeight,
        behavior: "instant",
      });
    }
  });
}

test.describe("desktop homepage anchor navigation", () => {
  test.skip(
    expectedPreviewHero !== undefined,
    "Preview branches have their own hero contract",
  );

  for (const viewport of [
    { width: 1440, height: 900 },
    { width: 1120, height: 820 },
  ] as const) {
    test(`docks chapter anchors cleanly and scrolls back up at ${viewport.width}x${viewport.height}`, async ({
      page,
    }, testInfo) => {
      test.skip(
        !testInfo.project.name.endsWith("-1440"),
        "Desktop chapter navigation runs on desktop engine projects",
      );

      await page.setViewportSize(viewport);
      await openPage(page, "/");

      const stackStyles = await page.evaluate(() =>
        ["product", "how-it-works", "ownership"].map((id) => {
          const el = document.getElementById(id);
          if (!(el instanceof HTMLElement)) return null;
          const style = getComputedStyle(el);
          return {
            id,
            position: style.position,
            zIndex: Number.parseInt(style.zIndex || "0", 10),
          };
        }),
      );
      expect(stackStyles).toEqual([
        { id: "product", position: "sticky", zIndex: 1 },
        { id: "how-it-works", position: "sticky", zIndex: 2 },
        { id: "ownership", position: "sticky", zIndex: 3 },
      ]);

      const desktopNav = page.locator(".desktop-nav");
      const productLink = desktopNav.getByRole("link", {
        name: "Product",
        exact: true,
      });
      const howItWorksLink = desktopNav.getByRole("link", {
        name: "How it works",
        exact: true,
      });

      await expect(productLink).toHaveAttribute("href", "#product");
      await expect(howItWorksLink).toHaveAttribute("href", "#how-it-works");
      await expect(
        desktopNav.locator('[data-header-fragment][aria-current="location"]'),
      ).toHaveCount(0);

      // 1. Click Hero "See how it works" -> #how-it-works docks cleanly with zero bleed strip
      await page
        .locator("[data-chaft-hero]")
        .getByRole("link", { name: /see how it works/i })
        .click();
      const howItWorksDock = await expectSectionDockedBelowHeader(
        page,
        "#how-it-works",
      );
      await expect(howItWorksLink).toHaveAttribute("aria-current", "location");
      await expect(productLink).not.toHaveAttribute("aria-current", "location");

      // 2. From #how-it-works, click header "Product" -> scrolls UP to #product cleanly
      await productLink.click();
      const productDock = await expectSectionDockedBelowHeader(page, "#product");
      expect(productDock.scrollY).toBeLessThan(howItWorksDock.scrollY);

      const productHeading = page.locator("#product").getByRole("heading", {
        level: 2,
        name: "Everyday team chat, running locally.",
      });
      await expect(productHeading).toBeVisible();
      await expectHeadingUnobscured(page, "#product");
      await expect(productLink).toHaveAttribute("aria-current", "location");
      await expect(howItWorksLink).not.toHaveAttribute("aria-current", "location");

      // 3. Scroll down to footer -> active fragment clears, then click "Product" -> lands on #product (not #ownership)
      await scrollToFooter(page);
      await expect(
        desktopNav.locator('[data-header-fragment][aria-current="location"]'),
      ).toHaveCount(0);

      await productLink.click();
      await expectSectionDockedBelowHeader(page, "#product");
      await expect(productHeading).toBeVisible();
      await expectHeadingUnobscured(page, "#product");

      // 4. Scroll back to footer -> click "How it works" -> lands cleanly on #how-it-works
      await scrollToFooter(page);
      await expect(
        desktopNav.locator('[data-header-fragment][aria-current="location"]'),
      ).toHaveCount(0);

      await howItWorksLink.click();
      await expectSectionDockedBelowHeader(page, "#how-it-works");
      await expect(howItWorksLink).toHaveAttribute("aria-current", "location");

      // 5. Repeat-click deck reset: click Product (#product hash), wait for smooth scroll
      //    to settle, manually jump into #ownership while hash stays #product, then click Product again
      await productLink.click();
      await expectSectionDockedBelowHeader(page, "#product");
      await expect
        .poll(
          () =>
            page.evaluate(() => {
              const stack = document.querySelector(".chapter-stack");
              const header = document.querySelector("[data-site-header]");
              if (!(stack instanceof HTMLElement) || !(header instanceof HTMLElement)) {
                return false;
              }
              const targetY = Math.round(
                stack.getBoundingClientRect().top +
                  window.scrollY -
                  header.getBoundingClientRect().height,
              );
              return Math.abs(window.scrollY - targetY) <= 4;
            }),
          { timeout: 5_000 },
        )
        .toBe(true);
      await page.evaluate(() => {
        const stack = document.querySelector(".chapter-stack");
        const header = document.querySelector("[data-site-header]");
        const ch1 = document.getElementById("product");
        const ch2 = document.getElementById("how-it-works");
        if (
          !(stack instanceof HTMLElement) ||
          !(header instanceof HTMLElement) ||
          !(ch1 instanceof HTMLElement) ||
          !(ch2 instanceof HTMLElement)
        ) {
          return;
        }
        const stackTop = stack.getBoundingClientRect().top + window.scrollY;
        const ownershipStaticTop =
          stackTop +
          ch1.getBoundingClientRect().height +
          ch2.getBoundingClientRect().height;
        window.scrollTo({
          top: Math.round(ownershipStaticTop - header.getBoundingClientRect().height),
          behavior: "instant",
        });
      });
      await expectSectionDockedBelowHeader(page, "#ownership");
      expect(await page.evaluate(() => window.location.hash)).toBe("#product");
      await productLink.click();
      await expectSectionDockedBelowHeader(page, "#product");
      await expectHeadingUnobscured(page, "#product");

      // 6. Keyboard focus reveal: while #how-it-works covers #product, focusing #product CTA
      //    programmatically resets scroll so the focused link is uncovered (WCAG 2.4.11)
      await howItWorksLink.click();
      await expectSectionDockedBelowHeader(page, "#how-it-works");
      const productCta = page.locator("#product .chapter__cta a");
      await productCta.focus();
      await expectSectionDockedBelowHeader(page, "#product");
      await expectHeadingUnobscured(page, "#product");
    });
  }

  test("preserves homepage query parameters without full reload on fragment clicks", async ({
    page,
  }, testInfo) => {
    test.skip(
      !testInfo.project.name.endsWith("-1440"),
      "Desktop fragment link behavior runs on desktop engine projects",
    );

    await openPage(page, "/?utm_source=navcheck");
    await page.evaluate(() => {
      (window as Window & { __chaftNavMarker?: string }).__chaftNavMarker =
        "preserved";
    });

    await page
      .locator(".desktop-nav")
      .getByRole("link", { name: "Product", exact: true })
      .click();
    await expectSectionDockedBelowHeader(page, "#product");

    const navState = await page.evaluate(() => ({
      hash: window.location.hash,
      marker: (window as Window & { __chaftNavMarker?: string }).__chaftNavMarker,
      search: window.location.search,
    }));
    expect(navState).toEqual({
      hash: "#product",
      marker: "preserved",
      search: "?utm_source=navcheck",
    });
  });

  test("navigates across pages from /security/ into homepage chapters and scrolls up cleanly", async ({
    page,
  }, testInfo) => {
    test.skip(
      !testInfo.project.name.endsWith("-1440"),
      "Cross-page desktop header navigation runs on desktop engine projects",
    );

    await openPage(page, "/security/");
    const desktopNav = page.locator(".desktop-nav");
    await expect(
      desktopNav.getByRole("link", { name: "Product", exact: true }),
    ).toHaveAttribute("href", "/#product");
    await expect(
      desktopNav.getByRole("link", { name: "How it works", exact: true }),
    ).toHaveAttribute("href", "/#how-it-works");

    // Start on /security/, click Product -> /#product docked cleanly
    await desktopNav.getByRole("link", { name: "Product", exact: true }).click();
    await expect(page).toHaveURL(/\/#product$/);
    await expectSectionDockedBelowHeader(page, "#product");
    await expect(
      page.locator("#product").getByRole("heading", {
        level: 2,
        name: "Everyday team chat, running locally.",
      }),
    ).toBeVisible();
    await expectHeadingUnobscured(page, "#product");

    // Start on /security/, click How it works -> /#how-it-works docked, then click Product -> scrolls UP
    await openPage(page, "/security/");
    await desktopNav
      .getByRole("link", { name: "How it works", exact: true })
      .click();
    await expect(page).toHaveURL(/\/#how-it-works$/);
    const howItWorksDock = await expectSectionDockedBelowHeader(
      page,
      "#how-it-works",
    );

    await desktopNav.getByRole("link", { name: "Product", exact: true }).click();
    const productDock = await expectSectionDockedBelowHeader(page, "#product");
    expect(productDock.scrollY).toBeLessThan(howItWorksDock.scrollY);
    await expectHeadingUnobscured(page, "#product");
  });
});

test.describe("security page anchor jump", () => {
  test("docks #canary-limits cleanly beneath the sticky header with no bleed strip", async ({
    page,
  }) => {
    await openPage(page, "/security/");

    await page
      .locator("[data-security-trust-hero]")
      .getByRole("link", { name: /Review current limits/i })
      .click();

    await expect(page).toHaveURL(/\/security\/#canary-limits$/);
    await expectSectionDockedBelowHeader(page, "#canary-limits");
  });
});

test.describe("mobile navigation drawer", () => {
  test.skip(
    expectedPreviewHero !== undefined,
    "Preview branches have their own hero contract",
  );

  test("closes drawer and scrolls cleanly between #how-it-works and #product at 390x844", async ({
    page,
  }, testInfo) => {
    test.skip(
      !["chromium-390", "webkit-1440"].includes(testInfo.project.name),
      "Mobile drawer anchor tests run on Chromium mobile and WebKit",
    );

    await page.setViewportSize({ width: 390, height: 844 });
    await openPage(page, "/");

    const mobileNav = page.locator("[data-mobile-nav]");
    const summary = mobileNav.locator("summary");

    // Open Menu -> tap How it works -> drawer closes & docks #how-it-works
    await summary.click();
    await expect(mobileNav).toHaveAttribute("open", "");
    await mobileNav
      .getByRole("link", { name: "How it works", exact: true })
      .click();
    await expect(mobileNav).not.toHaveAttribute("open", "");
    const howItWorksDock = await expectSectionDockedBelowHeader(
      page,
      "#how-it-works",
    );

    // Open Menu -> tap Product -> drawer closes & scrolls UP to #product
    await summary.click();
    await expect(mobileNav).toHaveAttribute("open", "");
    await mobileNav.getByRole("link", { name: "Product", exact: true }).click();
    await expect(mobileNav).not.toHaveAttribute("open", "");
    const productDock = await expectSectionDockedBelowHeader(page, "#product");
    expect(productDock.scrollY).toBeLessThan(howItWorksDock.scrollY);
  });

  test("contains and scrolls mobile menu cleanly in short 667x320 landscape viewports", async ({
    page,
  }, testInfo) => {
    test.skip(
      !["chromium-390", "webkit-1440"].includes(testInfo.project.name),
      "Short landscape drawer test runs on Chromium mobile and WebKit",
    );

    await page.setViewportSize({ width: 667, height: 320 });
    await openPage(page, "/");

    const mobileNav = page.locator("[data-mobile-nav]");
    await mobileNav.locator("summary").click();
    await expect(mobileNav).toHaveAttribute("open", "");

    const drawerMetrics = await mobileNav.locator("nav").evaluate((nav) => {
      const style = getComputedStyle(nav);
      const rect = nav.getBoundingClientRect();
      return {
        bottom: rect.bottom,
        clientHeight: nav.clientHeight,
        overflowY: style.overflowY,
        scrollHeight: nav.scrollHeight,
        viewportHeight: window.innerHeight,
      };
    });
    expect(["auto", "scroll"]).toContain(drawerMetrics.overflowY);
    expect(drawerMetrics.bottom).toBeLessThanOrEqual(
      drawerMetrics.viewportHeight + 1,
    );
    expect(drawerMetrics.scrollHeight).toBeGreaterThan(drawerMetrics.clientHeight);

    const downloadLink = mobileNav.locator("a.mobile-nav__download");
    await expect(downloadLink).toContainText("Download for macOS");
    await downloadLink.scrollIntoViewIfNeeded();

    const linkBox = await downloadLink.boundingBox();
    expect(linkBox).not.toBeNull();
    expect((linkBox?.y ?? Number.POSITIVE_INFINITY) + (linkBox?.height ?? 0)).toBeLessThanOrEqual(
      321,
    );

    await downloadLink.click();
    await expect(page).toHaveURL(/\/download\/$/);
  });
});

test.describe("release artifact deep-link", () => {
  test("navigates from /download/ evidence link and opens the targeted release artifact evidence", async ({
    page,
  }) => {
    await openPage(page, "/download/");

    const firstEvidence = page.locator(".package-evidence").first();
    await firstEvidence.locator("summary").click();
    await expect(firstEvidence).toHaveAttribute("open", "");

    const allEvidenceLink = firstEvidence.getByRole("link", {
      name: /All evidence/i,
    });
    const href = await allEvidenceLink.getAttribute("href");
    expect(href).not.toBeNull();
    const match = /^\/releases\/[^/]+\/#([a-z0-9_-]+)$/i.exec(href ?? "");
    expect(match, `Unexpected All evidence href: ${href}`).not.toBeNull();
    const targetId = match![1]!;

    await allEvidenceLink.click();
    await expect(page).toHaveURL(
      new RegExp(`/releases/[^/]+/#${escapeRegExp(targetId)}$`),
    );
    await expect(page.locator("main")).toBeVisible();

    const artifactRow = page.locator(`[data-release-artifact="${targetId}"]`);
    await expect(artifactRow).toBeVisible();

    await expect
      .poll(
        async () =>
          page.evaluate((id) => {
            const header = document.querySelector(".site-header");
            const row = document.getElementById(id);
            if (!(header instanceof HTMLElement) || !(row instanceof HTMLElement)) {
              return false;
            }
            const headerRect = header.getBoundingClientRect();
            const rowRect = row.getBoundingClientRect();
            return (
              rowRect.top >= headerRect.bottom - 1 &&
              rowRect.top < window.innerHeight
            );
          }, targetId),
        {
          message: `Expected .artifact-row#${targetId} to be in view below .site-header`,
          timeout: 5_000,
        },
      )
      .toBe(true);

    const artifactEvidence = artifactRow.locator("details.artifact-evidence");
    await expect(artifactEvidence).toHaveAttribute("open", "");
    await expect(
      artifactEvidence.getByText("SHA-256", { exact: true }),
    ).toBeVisible();
  });
});
