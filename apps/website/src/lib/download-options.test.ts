import { describe, expect, it } from "vitest";

import {
  allReleases,
  type ReleaseAsset,
  type ReleaseManifest,
} from "../data/releases";
import {
  buildDownloadPlatforms,
  buildLatestDownloadPlatforms,
  buildPublicDownloadPlatforms,
  formatArtifactLabel,
  formatVariantLabel,
} from "./download-options";

function makeAsset(
  overrides: Pick<ReleaseAsset, "id" | "os" | "platformLabel" | "arch" | "format" | "filename" | "url"> &
    Partial<ReleaseAsset>,
): ReleaseAsset {
  return {
    available: true,
    sizeBytes: 1024,
    sha256: "a".repeat(64),
    signingStatus: "unsigned-canary",
    evidence: {
      checksums: null,
      sbom: null,
      provenance: null,
      signature: null,
      verification: null,
    },
    ...overrides,
  };
}

function fourTargetReleaseFixture(version = "0.1.0-canary.4"): ReleaseManifest {
  const tag = `v${version}`;
  const base = `https://github.com/Jurshsmith/chaft/releases/download/${tag}`;
  return {
    schemaVersion: 2,
    channel: "canary",
    status: "published",
    version,
    tag,
    publishedAt: "2026-10-18T18:56:34Z",
    commit: "a".repeat(40),
    releaseUrl: `https://github.com/Jurshsmith/chaft/releases/tag/${tag}`,
    sourceUrl: "https://github.com/Jurshsmith/chaft",
    releaseEvidence: null,
    assets: [
      makeAsset({
        id: "windows-x86_64-zip",
        os: "windows",
        platformLabel: "Windows",
        arch: "x86_64",
        format: "zip",
        filename: `Chaft-${version}-Windows-x86_64.zip`,
        url: `${base}/Chaft-${version}-Windows-x86_64.zip`,
      }),
      makeAsset({
        id: "macos-x86_64-dmg",
        os: "macos",
        platformLabel: "macOS Intel",
        arch: "x86_64",
        format: "dmg",
        filename: `Chaft-${version}-macOS-x86_64.dmg`,
        url: `${base}/Chaft-${version}-macOS-x86_64.dmg`,
      }),
      makeAsset({
        id: "macos-arm64-dmg",
        os: "macos",
        platformLabel: "macOS Apple Silicon",
        arch: "arm64",
        format: "dmg",
        filename: `Chaft-${version}-macOS-arm64.dmg`,
        url: `${base}/Chaft-${version}-macOS-arm64.dmg`,
      }),
      makeAsset({
        id: "linux-x86_64-appimage",
        os: "linux",
        platformLabel: "Linux",
        arch: "x86_64",
        format: "appimage",
        filename: `Chaft-${version}-Linux-x86_64.AppImage`,
        url: `${base}/Chaft-${version}-Linux-x86_64.AppImage`,
      }),
    ],
  };
}

describe("download options", () => {
  it("groups a four-target release into three real desktop platforms", () => {
    const release = fourTargetReleaseFixture();
    const platforms = buildDownloadPlatforms(release);

    expect(platforms.map(({ id }) => id)).toEqual([
      "windows",
      "macos",
      "linux",
    ]);
    expect(platforms.find(({ id }) => id === "windows")?.options).toHaveLength(1);
    expect(platforms.find(({ id }) => id === "macos")?.options).toHaveLength(2);
    expect(platforms.find(({ id }) => id === "linux")?.options).toHaveLength(1);
  });

  it("orders and labels the two published macOS architectures explicitly", () => {
    const release = fourTargetReleaseFixture();
    const macos = buildDownloadPlatforms(release).find(
      ({ id }) => id === "macos",
    );

    expect(macos?.options.map(({ variantLabel }) => variantLabel)).toEqual([
      "Apple Silicon · arm64",
      "Intel · x86_64",
    ]);
    expect(macos?.options.every(({ formatLabel }) => formatLabel === "DMG")).toBe(
      true,
    );
  });

  it("keeps architecture and format labels honest for unknown values", () => {
    const release = fourTargetReleaseFixture();
    const windows = release.assets.find(({ os }) => os === "windows");
    expect(windows).toBeDefined();
    expect(formatVariantLabel(windows!)).toBe("x86_64");
    expect(formatArtifactLabel("appimage")).toBe("AppImage");
    expect(formatArtifactLabel("pkg")).toBe("pkg");
  });

  it("prefers an available macOS artifact when another variant is pending", () => {
    const release = fourTargetReleaseFixture();
    const releaseWithPendingArm = {
      version: release.version,
      assets: release.assets.map((asset) =>
        asset.id === "macos-arm64-dmg"
          ? { ...asset, available: false }
          : asset,
      ),
    };

    const macos = buildDownloadPlatforms(releaseWithPendingArm).find(
      ({ id }) => id === "macos",
    );
    expect(macos?.options.map(({ asset }) => [asset.arch, asset.available])).toEqual([
      ["x86_64", true],
      ["arm64", false],
    ]);
  });

  it("covers all three operating systems from the checked-in release collection", () => {
    const platforms = buildLatestDownloadPlatforms(allReleases);
    expect(platforms.map(({ id }) => id)).toEqual(["windows", "macos", "linux"]);
    expect(platforms.find(({ id }) => id === "macos")?.options).toHaveLength(2);
  });

  it("keeps historical Windows and Linux downloads labeled with their own versions alongside a macos-all current release", () => {
    const historicalFull = fourTargetReleaseFixture("0.1.0-canary.4");
    const macosOnlyCurrent: ReleaseManifest = {
      ...structuredClone(historicalFull),
      version: "0.1.0-canary.99",
      tag: "v0.1.0-canary.99",
      assets: historicalFull.assets
        .filter((asset) => asset.os === "macos")
        .map((asset) => ({ ...asset, signingStatus: "notarized" as const })),
    };

    const platforms = buildLatestDownloadPlatforms([
      macosOnlyCurrent,
      historicalFull,
    ]);
    expect(platforms.map(({ id }) => id)).toEqual(["windows", "macos", "linux"]);

    const macosOptions = platforms.find(({ id }) => id === "macos")?.options ?? [];
    expect(macosOptions.every((opt) => opt.releaseVersion === "0.1.0-canary.99")).toBe(true);
    expect(macosOptions.every((opt) => opt.isFromCurrentRelease)).toBe(true);
    expect(macosOptions.every((opt) => opt.signingLabel === "Signed and notarized")).toBe(true);

    const windowsOption = platforms.find(({ id }) => id === "windows")?.options[0];
    expect(windowsOption?.releaseVersion).toBe(historicalFull.version);
    expect(windowsOption?.isFromCurrentRelease).toBe(false);

    const linuxOption = platforms.find(({ id }) => id === "linux")?.options[0];
    expect(linuxOption?.releaseVersion).toBe(historicalFull.version);
    expect(linuxOption?.isFromCurrentRelease).toBe(false);
  });

  it("covers all three operating systems and both macOS arches when current release is macos-arm64 only", () => {
    const historicalFull = fourTargetReleaseFixture("0.1.0-canary.4");
    const macosArm64Current: ReleaseManifest = {
      ...structuredClone(historicalFull),
      version: "0.1.0-canary.100",
      tag: "v0.1.0-canary.100",
      assets: historicalFull.assets
        .filter((asset) => asset.os === "macos" && asset.arch === "arm64")
        .map((asset) => ({ ...asset, signingStatus: "notarized" as const })),
    };

    const platforms = buildLatestDownloadPlatforms([
      macosArm64Current,
      historicalFull,
    ]);
    expect(platforms.map(({ id }) => id)).toEqual(["windows", "macos", "linux"]);

    const macosOptions = platforms.find(({ id }) => id === "macos")?.options ?? [];
    expect(macosOptions).toHaveLength(2);
    expect(macosOptions[0]?.asset.arch).toBe("arm64");
    expect(macosOptions[0]?.releaseVersion).toBe("0.1.0-canary.100");
    expect(macosOptions[0]?.isFromCurrentRelease).toBe(true);
    expect(macosOptions[0]?.signingLabel).toBe("Signed and notarized");

    expect(macosOptions[1]?.asset.arch).toBe("x86_64");
    expect(macosOptions[1]?.releaseVersion).toBe(historicalFull.version);
    expect(macosOptions[1]?.isFromCurrentRelease).toBe(false);
  });

  it("leads public downloads with macOS and marks Windows and Linux as coming soon", () => {
    const fullRelease = fourTargetReleaseFixture("0.1.0-canary.4");
    const platforms = buildPublicDownloadPlatforms(fullRelease);

    expect(platforms.map(({ id }) => id)).toEqual(["macos", "windows", "linux"]);

    const macos = platforms[0];
    expect(macos?.availability).toBe("available");
    expect(macos?.options.map(({ variantLabel }) => variantLabel)).toEqual([
      "Apple Silicon · arm64",
      "Intel · x86_64",
    ]);

    for (const upcoming of platforms.slice(1)) {
      expect(upcoming.availability).toBe("coming-soon");
      expect(upcoming.options).toEqual([]);
      expect(upcoming.comingSoonNote).toMatch(/coming soon/i);
    }
  });

  it("handles a macos-all signed and notarized release identically for public downloads", () => {
    const historicalFull = fourTargetReleaseFixture("0.1.0-canary.4");
    const macosNotarized: ReleaseManifest = {
      ...structuredClone(historicalFull),
      version: "0.1.0-canary.5",
      tag: "v0.1.0-canary.5",
      assets: historicalFull.assets
        .filter((asset) => asset.os === "macos")
        .map((asset) => ({ ...asset, signingStatus: "notarized" as const })),
    };

    const platforms = buildPublicDownloadPlatforms(macosNotarized);
    expect(platforms.map(({ id }) => id)).toEqual(["macos", "windows", "linux"]);
    expect(platforms[0]?.availability).toBe("available");
    expect(platforms[0]?.options.every((opt) => opt.signingLabel === "Signed and notarized")).toBe(true);
    expect(platforms[1]?.availability).toBe("coming-soon");
    expect(platforms[2]?.availability).toBe("coming-soon");
  });
});
