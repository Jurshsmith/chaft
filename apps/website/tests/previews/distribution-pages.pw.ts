import { readdirSync, readFileSync } from "node:fs";

import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

interface ReleaseManifest {
  assets: Array<{
    arch: string;
    available: boolean;
    filename: string | null;
    id: string;
    os: "windows" | "macos" | "linux";
    url: string;
  }>;
  version: string;
}

const release = JSON.parse(
  readFileSync(new URL("../../src/data/release-manifest.json", import.meta.url), "utf8"),
) as ReleaseManifest;
const historyFiles = readdirSync(
  new URL("../../src/data/release-history/", import.meta.url),
).filter((filename) => filename.endsWith(".json"));
const expectedReleaseRowCount = 1 + historyFiles.length;
const availableCurrentAssets = release.assets.filter(({ available }) => available);
const expectedPackageLabel =
  availableCurrentAssets.length === 1
    ? "1 package"
    : `${availableCurrentAssets.length} packages`;
const expectedCurrentPlatformCount = new Set(release.assets.map((asset) => asset.os)).size;
const expectedCurrentMacosArtifactCount = release.assets.filter(
  (asset) => asset.os === "macos",
).length;
const releaseNotePattern = /Independent security audit is not yet complete\./;

test("presents warning-free above-the-fold macOS downloads and compact upcoming platforms", async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(window.navigator, "platform", {
      configurable: true,
      get: () => "MacIntel",
    });
    Object.defineProperty(window.navigator, "userAgentData", {
      configurable: true,
      get: () => ({ mobile: false, platform: "macOS" }),
    });
    Object.defineProperty(window.navigator, "userAgent", {
      configurable: true,
      get: () => "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit Safari",
    });
    Object.defineProperty(window.navigator, "maxTouchPoints", {
      configurable: true,
      get: () => 0,
    });
  });

  const response = await page.goto("/download/", { waitUntil: "domcontentloaded" });
  expect(response?.ok()).toBe(true);

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Download Chaft.");
  await expect(page.locator("[data-release-warning]")).toHaveCount(0);
  await expect(page.locator("main")).not.toContainText(
    "Do not use Chaft canary builds for sensitive or production communication.",
  );

  const grid = page.locator("[data-download-grid]");
  const cards = grid.locator("[data-download-card]");
  await expect(cards).toHaveCount(3);
  await expect(cards.nth(0)).toHaveAttribute("data-os", "macos");
  await expect(cards.nth(1)).toHaveAttribute("data-os", "windows");
  await expect(cards.nth(2)).toHaveAttribute("data-os", "linux");

  const macos = grid.locator('[data-download-card][data-os="macos"]');
  await expect(macos).toHaveAttribute("data-availability", "available");
  await expect(macos.locator("[data-download-option]")).toHaveCount(2);
  await expect(macos.getByRole("heading", { name: "Mac with Apple Silicon" })).toBeVisible();
  await expect(macos.getByRole("heading", { name: "Mac with Intel" })).toBeVisible();
  await expect(macos).toContainText("macOS 12 Monterey or later");
  await expect(macos).toContainText("Apple menu → About This Mac");
  await expect(macos.locator(".macos-install-steps li")).toHaveCount(2);
  await expect(grid.locator('[data-download-card][data-platform-match="true"]')).toHaveCount(1);
  await expect(macos.locator("[data-recommended]")).toBeVisible();
  await expect(grid.locator("[data-recommended]:visible")).toHaveCount(1);

  for (const upcomingOs of ["windows", "linux"] as const) {
    const card = grid.locator(`[data-download-card][data-os="${upcomingOs}"]`);
    await expect(card).toHaveAttribute("data-availability", "coming-soon");
    await expect(card.locator("[data-coming-soon-badge]")).toHaveText("Coming soon");
    await expect(card.locator("[data-download-option]")).toHaveCount(0);
    await expect(card.locator("[data-coming-soon-panel]")).toContainText(/coming soon/i);
  }

  for (const asset of release.assets.filter(
    ({ available, os }) => available && os === "macos",
  )) {
    const option = grid.locator(`[data-download-option="${asset.id}"]`);
    await expect(option).toHaveCount(1);
    await expect(option.locator(`a[href="${asset.url}"]`)).toBeVisible();
    await expect(option.locator(".download-option__chip")).toContainText(asset.arch);
    await expect(option.getByRole("button", { name: /Copy SHA-256/i })).toBeVisible();
    await expect(option.getByText("Verify this package", { exact: true })).toBeVisible();
    if (asset.filename) {
      await expect(page.locator(".verify-commands")).toContainText(
        `shasum -a 256 ${asset.filename}`,
      );
    }
  }

  const viewport = page.viewportSize();
  if (viewport && viewport.width >= 1200) {
    const firstActionBox = await macos.locator("a.download-action").first().boundingBox();
    expect(firstActionBox).not.toBeNull();
    expect((firstActionBox?.y ?? Number.POSITIVE_INFINITY)).toBeLessThan(viewport.height);
  }
});

test("presents a current-first release history and preserves JSON records", async ({
  page,
  request,
}) => {
  const response = await page.goto("/releases/", { waitUntil: "domcontentloaded" });
  expect(response?.ok()).toBe(true);

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Releases");
  await expect(page.locator("[data-release-warning]")).toHaveCount(1);
  await expect(page.locator("[data-release-warning]")).toContainText(releaseNotePattern);
  const rows = page.locator("[data-release-row]");
  await expect(rows).toHaveCount(expectedReleaseRowCount);
  await expect(rows.first()).toHaveAttribute("data-current", "true");
  await expect(rows.first()).toContainText(`v${release.version}`);
  await expect(rows.first()).toContainText(expectedPackageLabel);

  const currentJson = await request.get("/releases/current.json");
  expect(currentJson.ok()).toBe(true);
  expect((await currentJson.json()).version).toBe(release.version);

  const versionJson = await request.get(`/releases/${release.version}.json`);
  expect(versionJson.ok()).toBe(true);
  expect((await versionJson.json()).assets).toHaveLength(release.assets.length);
});

test("keeps release detail scannable by system and expands evidence on demand", async ({
  page,
}) => {
  const response = await page.goto(`/releases/${release.version}/`, {
    waitUntil: "domcontentloaded",
  });
  expect(response?.ok()).toBe(true);

  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    `Chaft v${release.version}`,
  );
  await expect(page.locator(".release-summary > div")).toHaveCount(5);
  await expect(page.locator("[data-release-warning]")).toHaveCount(1);
  await expect(page.locator("[data-release-warning]")).toContainText(releaseNotePattern);

  await expect(page.locator("[data-release-platform]")).toHaveCount(
    expectedCurrentPlatformCount,
  );
  await expect(
    page.locator('[data-release-platform="macos"] [data-release-artifact]'),
  ).toHaveCount(expectedCurrentMacosArtifactCount);
  await expect(page.locator("[data-release-artifact]")).toHaveCount(release.assets.length);

  const firstArtifact = page.locator("[data-release-artifact]").first();
  const evidence = firstArtifact.getByText("Checksums and build evidence", {
    exact: true,
  });
  await evidence.click();
  await expect(firstArtifact.getByText("SHA-256", { exact: true })).toBeVisible();
  await expect(firstArtifact.getByRole("link", { name: "SBOM", exact: true })).toBeVisible();
});

test("@accessibility distribution pages have no serious or critical findings", async ({
  page,
}, testInfo) => {
  test.skip(
    testInfo.project.name !== "chromium-1440",
    "One desktop engine is sufficient for the route-level accessibility audit",
  );

  for (const path of ["/download/", "/releases/", `/releases/${release.version}/`]) {
    const response = await page.goto(path, { waitUntil: "domcontentloaded" });
    expect(response?.ok()).toBe(true);
    const results = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    const blockingFindings = results.violations.filter(
      ({ impact }) => impact === "serious" || impact === "critical",
    );
    expect(
      blockingFindings,
      `${path}: ${blockingFindings
        .map(({ id, impact, help }) => `${impact ?? "unknown"} ${id}: ${help}`)
        .join("\n")}`,
    ).toEqual([]);
  }
});
