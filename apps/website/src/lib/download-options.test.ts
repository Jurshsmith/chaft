import { describe, expect, it } from "vitest";

import { currentRelease, type ReleaseManifest } from "../data/releases";
import {
  buildDownloadPlatforms,
  buildLatestDownloadPlatforms,
  formatArtifactLabel,
  formatVariantLabel,
} from "./download-options";

describe("download options", () => {
  it("groups the current release into three real desktop platforms", () => {
    const platforms = buildDownloadPlatforms(currentRelease);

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
    const macos = buildDownloadPlatforms(currentRelease).find(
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
    const windows = currentRelease.assets.find(({ os }) => os === "windows");
    expect(windows).toBeDefined();
    expect(formatVariantLabel(windows!)).toBe("x86_64");
    expect(formatArtifactLabel("appimage")).toBe("AppImage");
    expect(formatArtifactLabel("pkg")).toBe("pkg");
  });

  it("prefers an available macOS artifact when another variant is pending", () => {
    const releaseWithPendingArm = {
      version: currentRelease.version,
      assets: currentRelease.assets.map((asset) =>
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

  it("keeps historical Windows and Linux downloads labeled with their own versions alongside a macOS-only current release", () => {
    const macosOnlyCurrent: ReleaseManifest = {
      ...structuredClone(currentRelease),
      version: "0.1.0-canary.99",
      tag: "v0.1.0-canary.99",
      assets: currentRelease.assets
        .filter((asset) => asset.os === "macos")
        .map((asset) => ({ ...asset, signingStatus: "notarized" as const })),
    };

    const platforms = buildLatestDownloadPlatforms([
      macosOnlyCurrent,
      currentRelease,
    ]);
    expect(platforms.map(({ id }) => id)).toEqual(["windows", "macos", "linux"]);

    const macosOptions = platforms.find(({ id }) => id === "macos")?.options ?? [];
    expect(macosOptions.every((opt) => opt.releaseVersion === "0.1.0-canary.99")).toBe(true);
    expect(macosOptions.every((opt) => opt.isFromCurrentRelease)).toBe(true);
    expect(macosOptions.every((opt) => opt.signingLabel === "Signed and notarized")).toBe(true);

    const windowsOption = platforms.find(({ id }) => id === "windows")?.options[0];
    expect(windowsOption?.releaseVersion).toBe(currentRelease.version);
    expect(windowsOption?.isFromCurrentRelease).toBe(false);

    const linuxOption = platforms.find(({ id }) => id === "linux")?.options[0];
    expect(linuxOption?.releaseVersion).toBe(currentRelease.version);
    expect(linuxOption?.isFromCurrentRelease).toBe(false);
  });
});
