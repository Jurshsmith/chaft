import { describe, expect, it } from "vitest";

import legacyCanaryManifest from "./release-history/0.1.0-canary.1.json";
import rawManifest from "./release-manifest.json";
import {
  allReleases,
  buildReleaseCollection,
  buildUpdateFeed,
  compareSemVer,
  currentRelease,
  describeReleaseTargetCoverage,
  formatBytes,
  formatReleasePlatforms,
  operatingSystems,
  resolveLatestDownloadsByTarget,
  type ReleaseAsset,
  validateReleaseManifest,
} from "./releases";

interface PublishedReleaseOptions {
  version?: string;
  tag?: string | null;
  artifactVersion?: string;
  artifactTag?: string;
  publishedAt?: string;
  channel?: "canary" | "stable";
}

const CANONICAL_SOURCE_URL = "https://github.com/Jurshsmith/chaft";

function canonicalBaseAssets() {
  return [
    {
      id: "windows-x86_64-zip",
      os: "windows" as const,
      platformLabel: "Windows",
      arch: "x86_64",
      format: "zip",
    },
    {
      id: "macos-x86_64-dmg",
      os: "macos" as const,
      platformLabel: "macOS Intel",
      arch: "x86_64",
      format: "dmg",
    },
    {
      id: "macos-arm64-dmg",
      os: "macos" as const,
      platformLabel: "macOS Apple Silicon",
      arch: "arm64",
      format: "dmg",
    },
    {
      id: "linux-x86_64-appimage",
      os: "linux" as const,
      platformLabel: "Linux",
      arch: "x86_64",
      format: "appimage",
    },
  ];
}

function comingSoonCanaryRelease(version = rawManifest.version): any {
  const sourceUrl = CANONICAL_SOURCE_URL;
  const releaseUrl = `${sourceUrl}/releases`;
  const release = {
    schemaVersion: 2,
    channel: "canary",
    status: "coming-soon",
    version,
    tag: null,
    publishedAt: null,
    commit: null,
    releaseUrl,
    sourceUrl,
    releaseEvidence: null,
    assets: canonicalBaseAssets().map((asset) => ({
      ...asset,
      filename: null,
      url: releaseUrl,
      available: false,
      sizeBytes: null,
      sha256: null,
      signingStatus: "pending",
      evidence: {
        checksums: null,
        sbom: null,
        provenance: null,
        signature: null,
        verification: null,
      },
    })),
  };
  return currentTargetRelease(release);
}

function publishedRelease({
  version = "0.1.0",
  tag = `v${version}`,
  artifactVersion = version,
  artifactTag = tag ?? `v${version}`,
  publishedAt = "2026-07-18T10:00:00Z",
  channel = "stable",
}: PublishedReleaseOptions = {}): any {
  const release = {
    schemaVersion: 2,
    channel,
    status: "published",
    version,
    tag,
    publishedAt,
    commit: "a".repeat(40),
    releaseUrl: `${CANONICAL_SOURCE_URL}/releases/tag/${tag ?? "missing"}`,
    sourceUrl: CANONICAL_SOURCE_URL,
    releaseEvidence: null,
    assets: canonicalBaseAssets().map((asset) => {
      const target = `${asset.os}-${asset.arch}`;
      const filename = {
        "windows-x86_64": `Chaft-${artifactVersion}-Windows-x86_64.zip`,
        "macos-x86_64": `Chaft-${artifactVersion}-macOS-x86_64.dmg`,
        "macos-arm64": `Chaft-${artifactVersion}-macOS-arm64.dmg`,
        "linux-x86_64": `Chaft-${artifactVersion}-Linux-x86_64.AppImage`,
      }[target]!;
      const signingStatus = {
        windows: "signed",
        macos: "notarized",
        linux: "checksummed",
      }[asset.os]!;
      const evidenceFile = (evidenceFilename: string) => ({
        filename: evidenceFilename,
        url: `${CANONICAL_SOURCE_URL}/releases/download/${artifactTag}/${evidenceFilename}`,
        sizeBytes: 512,
        sha256: "c".repeat(64),
      });
      return {
        ...asset,
        available: true,
        filename,
        url: `${CANONICAL_SOURCE_URL}/releases/download/${artifactTag}/${filename}`,
        sizeBytes: 1024,
        sha256: "b".repeat(64),
        signingStatus,
        evidence: {
          checksums: evidenceFile(`chaft-desktop-${target}-SHA256SUMS`),
          sbom: evidenceFile(`chaft-desktop-${target}-sbom.cdx.json`),
          provenance: evidenceFile(`chaft-desktop-${target}-provenance.json`),
          signature: null,
          verification:
            asset.os === "linux"
              ? null
              : evidenceFile(`chaft-desktop-${target}-verification.json`),
        },
      };
    }),
  };
  return currentTargetRelease(release);
}

function publishedCanaryRelease(version = "0.1.0-canary.1"): any {
  const tag = `v${version}`;
  const release = publishedRelease({
    channel: "canary",
    version,
    artifactVersion: version,
    artifactTag: tag,
  });
  const evidenceFile = (filename: string) => ({
    filename,
    url: `${CANONICAL_SOURCE_URL}/releases/download/${tag}/${filename}`,
    sizeBytes: 512,
    sha256: "d".repeat(64),
  });

  release.assets = release.assets.map((asset: any) => ({
    ...asset,
    signingStatus: "unsigned-canary",
    evidence: {
      ...asset.evidence,
      signature: null,
      verification: evidenceFile(
        `chaft-desktop-${asset.os}-${asset.arch}-verification.json`,
      ),
    },
  }));
  release.releaseEvidence = {
    qtSource: evidenceFile("Chaft-Qt-6.8.4-corresponding-source.zip"),
    qtSourceChecksums: evidenceFile(
      "Chaft-Qt-6.8.4-corresponding-source.zip.sha256",
    ),
    inventory: evidenceFile("chaft-desktop-release-inventory.json"),
    aggregateChecksums: evidenceFile(
      "chaft-desktop-release-SHA256SUMS",
    ),
  };
  return release;
}

function currentTargetRelease(input: any): any {
  const release = structuredClone(input);
  const intelIndex = release.assets.findIndex(
    (asset: any) => asset.os === "macos" && asset.arch === "x86_64",
  );
  const appleSiliconIndex = release.assets.findIndex(
    (asset: any) => asset.os === "macos" && asset.arch === "arm64",
  );
  if (intelIndex !== -1) {
    release.assets[intelIndex].platformLabel = "macOS Intel";
    if (appleSiliconIndex === -1) {
      const appleSilicon = {
        ...structuredClone(release.assets[intelIndex]),
        id: "macos-arm64-dmg",
        arch: "arm64",
        platformLabel: "macOS Apple Silicon",
      };
      release.assets.splice(intelIndex + 1, 0, appleSilicon);
    }
  }

  const packageNames: Record<string, string> = {
    "windows-x86_64": `Chaft-${release.version}-Windows-x86_64.zip`,
    "macos-x86_64": `Chaft-${release.version}-macOS-x86_64.dmg`,
    "macos-arm64": `Chaft-${release.version}-macOS-arm64.dmg`,
    "linux-x86_64": `Chaft-${release.version}-Linux-x86_64.AppImage`,
  };
  const metadataSuffixes: Record<string, string> = {
    checksums: "SHA256SUMS",
    sbom: "sbom.cdx.json",
    provenance: "provenance.json",
    verification: "verification.json",
  };
  for (const asset of release.assets) {
    const target = `${asset.os}-${asset.arch}`;
    const filename = packageNames[target];
    asset.id = `${target}-${asset.format}`;
    if (asset.available) {
      asset.filename = filename;
      asset.url =
        `https://github.com/Jurshsmith/chaft/releases/download/${release.tag}/${filename}`;
    }
    for (const [kind, suffix] of Object.entries(metadataSuffixes)) {
      const evidence = asset.evidence[kind];
      if (evidence === null) continue;
      const evidenceFilename = `chaft-desktop-${target}-${suffix}`;
      evidence.filename = evidenceFilename;
      evidence.url =
        `https://github.com/Jurshsmith/chaft/releases/download/${release.tag}/${evidenceFilename}`;
    }
    if (asset.evidence.signature !== null) {
      const signature = asset.evidence.signature;
      signature.filename = `${filename}.${signature.format}`;
      signature.url =
        `https://github.com/Jurshsmith/chaft/releases/download/${release.tag}/${signature.filename}`;
    }
  }
  return release;
}

describe("release manifest", () => {
  it("validates the checked-in canary manifest in its declared state", () => {
    const release = validateReleaseManifest(rawManifest);
    expect(release).toEqual(currentRelease);
    expect(release.channel).toBe("canary");
    if (release.status === "published") {
      expect(release.tag).toBe(`v${release.version}`);
      expect(release.assets.every((asset) => asset.available)).toBe(true);
      const latest = resolveLatestDownloadsByTarget(allReleases);
      expect(
        operatingSystems.every((os) =>
          latest.some((entry) => entry.asset.os === os && entry.asset.available),
        ),
      ).toBe(true);
    } else {
      expect(release.tag).toBeNull();
      expect(release.assets.every((asset) => !asset.available)).toBe(true);
    }
  });

  it("builds a current-only collection when no history files exist", () => {
    expect(
      buildReleaseCollection(rawManifest, {}).map((release) => release.version),
    ).toEqual([currentRelease.version]);
  });

  it("contains a statically rendered option for every supported platform across release history", () => {
    const latest = resolveLatestDownloadsByTarget(allReleases);
    expect(new Set(latest.map((entry) => entry.asset.os))).toEqual(
      new Set(operatingSystems),
    );
  });

  it("accepts the exact current four-target set with both native macOS builds", () => {
    const release = validateReleaseManifest(
      currentTargetRelease(publishedCanaryRelease()),
    );
    expect(release.assets.map((asset) => `${asset.os}-${asset.arch}`)).toEqual([
      "windows-x86_64",
      "macos-x86_64",
      "macos-arm64",
      "linux-x86_64",
    ]);
  });

  it("accepts a published stable macos-all manifest and builds the stable update feed", () => {
    const fullStable = currentTargetRelease(publishedRelease({ version: "0.1.0" }));
    const macosOnlyStable = {
      ...fullStable,
      assets: fullStable.assets.filter((asset: any) => asset.os === "macos"),
    };
    const validated = validateReleaseManifest(macosOnlyStable);
    expect(validated.channel).toBe("stable");
    expect(validated.assets.map((asset) => `${asset.os}-${asset.arch}`)).toEqual([
      "macos-x86_64",
      "macos-arm64",
    ]);
    const feed = buildUpdateFeed("stable", [validated]);
    expect(Object.keys(feed.targets)).toEqual(["macos-x86_64", "macos-arm64"]);
    expect(feed.targets["macos-arm64"]?.version).toBe("0.1.0");
    expect(feed.targets["macos-arm64"]?.signingStatus).toBe("notarized");
  });

  it("rejects a partial current target set that is not the immutable legacy set", () => {
    const invalid = currentTargetRelease(publishedCanaryRelease());
    invalid.assets.pop();
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /legacy three-target set or the current four-target set/,
    );
  });

  it("rejects a partial current release masquerading as immutable legacy", () => {
    const invalid = currentTargetRelease(publishedCanaryRelease());
    invalid.assets.splice(2, 1);
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /exact immutable published legacy release/,
    );
  });

  it("rejects a forged revision for an immutable legacy release", () => {
    const invalid = structuredClone(legacyCanaryManifest);
    invalid.commit = "b".repeat(40);
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /exact immutable published legacy release/,
    );
  });

  it("accepts a current four-target release with immutable legacy history", () => {
    const current = currentTargetRelease(
      publishedCanaryRelease("0.1.0-canary.3"),
    );
    current.commit = "b".repeat(40);
    current.publishedAt = "2026-07-30T04:56:00Z";
    const releases = buildReleaseCollection(current, {
      "./release-history/0.1.0-canary.1.json": legacyCanaryManifest,
    });
    expect(releases.map((release) => release.version)).toEqual([
      "0.1.0-canary.3",
      "0.1.0-canary.1",
    ]);
  });

  it("rejects a duplicated desktop target in place of Apple Silicon", () => {
    const invalid = currentTargetRelease(publishedCanaryRelease());
    invalid.assets[2] = structuredClone(invalid.assets[1]);
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /desktop target macos-x86_64 is duplicated/,
    );
  });

  it("rejects an asset id that contradicts its OS, architecture, and format", () => {
    const invalid = currentTargetRelease(publishedCanaryRelease());
    invalid.assets[2].id = "macos-x86_64-dmg";
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /canonical desktop target id, OS, architecture, and format/,
    );
  });

  it.each(["1", "1.2", "v1.2.3", "01.2.3", "1.02.3", "1.2.3-01"])(
    "rejects invalid semantic version %s",
    (version) => {
      const invalid = { ...structuredClone(rawManifest), version };
      expect(() => validateReleaseManifest(invalid)).toThrow(/semantic version/);
    },
  );

  it("rejects generic prerelease and build identifiers outside the exact channels", () => {
    const valid = {
      ...structuredClone(rawManifest),
      version: "1.2.3-rc.1+build.7",
    };
    expect(() => validateReleaseManifest(valid)).toThrow(/exact X\.Y\.Z-canary\.N/);
  });

  it.each(["0", "2026-07-18", "2026-02-30T10:00:00Z", "2026-07-18T10:00:00"])(
    "rejects non-canonical publication timestamp %s",
    (publishedAt) => {
      const invalid = publishedRelease({ publishedAt });
      expect(() => validateReleaseManifest(invalid)).toThrow(/RFC 3339 date-time/);
    },
  );

  it("rejects an available artifact without final integrity metadata", () => {
    const invalid = comingSoonCanaryRelease();
    invalid.assets[0]!.available = true;
    expect(() => validateReleaseManifest(invalid)).toThrow(/filename, sizeBytes, and sha256/);
  });

  it("rejects an available artifact whose signing state is still pending", () => {
    const invalid = comingSoonCanaryRelease();
    Object.assign(invalid.assets[0]!, {
      available: true,
      filename: "Chaft-0.1.0-canary.1-Windows.zip",
      sizeBytes: 1024,
      sha256: "a".repeat(64),
    });
    expect(() => validateReleaseManifest(invalid)).toThrow(/cannot be pending/);
  });

  it("rejects a generic release-page URL for an available artifact", () => {
    const invalid = publishedCanaryRelease();
    invalid.assets[0]!.url = invalid.releaseUrl;
    expect(() => validateReleaseManifest(invalid)).toThrow(/point directly/);
  });

  it("rejects a package format that is unsupported for its operating system", () => {
    const invalid = publishedCanaryRelease();
    invalid.assets[0]!.format = "dmg";
    expect(() => validateReleaseManifest(invalid)).toThrow(/format must be one of/);
  });

  it("rejects a filename whose extension contradicts its package format", () => {
    const invalid = publishedRelease();
    invalid.assets[0]!.format = "msi";
    expect(() => validateReleaseManifest(invalid)).toThrow(/filename extension must match/);
  });

  it("rejects an artifact reused for multiple published platform entries", () => {
    const invalid = currentTargetRelease(publishedRelease());
    invalid.assets[2].filename = invalid.assets[1].filename;
    invalid.assets[2].url = invalid.assets[1].url;
    expect(() => validateReleaseManifest(invalid)).toThrow(/filenames must be unique/);
  });

  it("requires verification evidence for signed and notarized artifacts", () => {
    const invalid = publishedRelease();
    invalid.assets[0]!.evidence.verification = null;
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /verification is required for signed artifacts/,
    );
  });

  it("requires published evidence URLs to use the exact release tag", () => {
    const invalid = publishedRelease();
    const provenance = invalid.assets[0]!.evidence.provenance!;
    provenance.url = provenance.url.replace("/v0.1.0/", "/v0.1.1/");
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /evidence\.provenance\.url.*exact GitHub URL/,
    );
  });

  it("rejects downloads while the release is still coming soon", () => {
    const invalid = publishedRelease();
    invalid.status = "coming-soon";
    invalid.publishedAt = null;
    invalid.tag = null;
    invalid.commit = null;
    expect(() => validateReleaseManifest(invalid)).toThrow(/status must be published/);
  });

  it("rejects a published release until every platform has an available asset", () => {
    const invalid = publishedCanaryRelease();
    invalid.assets[0] = comingSoonCanaryRelease().assets[0];
    expect(() => validateReleaseManifest(invalid)).toThrow(/every platform/);
  });

  it("requires the published tag to exactly match the advertised version", () => {
    const invalid = publishedRelease({ version: "0.1.0", tag: "v0.1.1" });
    expect(() => validateReleaseManifest(invalid)).toThrow(/tag must equal v0\.1\.0/);
  });

  it("requires the release URL to point at the exact GitHub tag", () => {
    const invalid = {
      ...publishedRelease(),
      releaseUrl: "https://github.com/Jurshsmith/chaft/releases",
    };
    expect(() => validateReleaseManifest(invalid)).toThrow(/release\.releaseUrl.*exact GitHub URL/);
  });

  it("rejects stable-looking artifacts advertised as an exact canary", () => {
    const invalid = publishedCanaryRelease();
    invalid.assets[0]!.filename = "Chaft-0.1.0-Windows.zip";
    invalid.assets[0]!.url =
      "https://github.com/Jurshsmith/chaft/releases/download/v0.1.0-canary.1/Chaft-0.1.0-Windows.zip";
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /filename must contain release\.version 0\.1\.0-canary\.1/,
    );
  });

  it("requires every available asset URL to use the exact release tag", () => {
    const invalid = publishedRelease();
    invalid.assets[0].url = invalid.assets[0].url.replace(
      "/v0.1.0/",
      "/v0.1.1/",
    );
    expect(() => validateReleaseManifest(invalid)).toThrow(/assets\[0\]\.url.*exact GitHub URL/);
  });

  it("accepts a coherent published cross-platform release", () => {
    const release = validateReleaseManifest(publishedRelease());
    expect(release.status).toBe("published");
    expect(release.tag).toBe("v0.1.0");
  });

  it("accepts an exact published unsigned canary with all release evidence", () => {
    const release = validateReleaseManifest(publishedCanaryRelease());
    expect(release.channel).toBe("canary");
    expect(release.version).toBe("0.1.0-canary.1");
    expect(release.assets.every((asset) => asset.signingStatus === "unsigned-canary")).toBe(true);
    expect(release.releaseEvidence?.inventory.filename).toBe(
      "chaft-desktop-release-inventory.json",
    );
  });

  it("accepts signed Linux alongside unsigned Windows and macOS canaries", () => {
    const mixed = publishedCanaryRelease();
    const linux = mixed.assets.find((asset: ReleaseAsset) => asset.os === "linux")!;
    linux.signingStatus = "signed";
    mixed.releaseEvidence.linuxSigningKey = { filename: "chaft-linux-release-signing-key.gpg", url: `${mixed.releaseUrl.replace("/tag/", "/download/")}/chaft-linux-release-signing-key.gpg`, sizeBytes: 512, sha256: "b".repeat(64) };
    linux.evidence.signature = {
      filename: `${linux.filename}.asc`,
      url: `${linux.url}.asc`,
      sizeBytes: 512,
      sha256: "a".repeat(64),
      format: "asc",
    };
    const release = validateReleaseManifest(mixed);
    expect(release.assets.find((asset) => asset.os === "linux")?.signingStatus).toBe("signed");
    expect(release.assets.filter((asset) => asset.os !== "linux").every((asset) => asset.signingStatus === "unsigned-canary")).toBe(true);

    linux.evidence.signature = null;
    expect(() => validateReleaseManifest(mixed)).toThrow(/signature is required for signed Linux/);
  });

  it("accepts macos-all and macos-arm64 notarized canary manifests", () => {
    const macosAll = publishedCanaryRelease("0.1.0-canary.4");
    macosAll.assets = macosAll.assets
      .filter((asset: ReleaseAsset) => asset.os === "macos")
      .map((asset: ReleaseAsset) => ({ ...asset, signingStatus: "notarized" }));
    const parsedAll = validateReleaseManifest(macosAll);
    expect(parsedAll.assets.map((asset) => `${asset.os}-${asset.arch}`)).toEqual([
      "macos-x86_64",
      "macos-arm64",
    ]);
    expect(parsedAll.assets.every((asset) => asset.signingStatus === "notarized")).toBe(true);
    expect(formatReleasePlatforms(parsedAll)).toBe("macOS");

    const macosArm64 = publishedCanaryRelease("0.1.0-canary.5");
    macosArm64.assets = macosArm64.assets
      .filter(
        (asset: ReleaseAsset) => asset.os === "macos" && asset.arch === "arm64",
      )
      .map((asset: ReleaseAsset) => ({ ...asset, signingStatus: "notarized" }));
    const parsedArm64 = validateReleaseManifest(macosArm64);
    expect(parsedArm64.assets.map((asset) => `${asset.os}-${asset.arch}`)).toEqual([
      "macos-arm64",
    ]);
    expect(formatReleasePlatforms(parsedArm64)).toBe("macOS");
  });

  it("merges macOS-only current canary with historical Windows and Linux downloads and feeds", () => {
    const previousFull = publishedCanaryRelease("0.1.0-canary.3");
    previousFull.publishedAt = "2026-07-30T04:56:00Z";
    const currentMacosOnly = publishedCanaryRelease("0.1.0-canary.4");
    currentMacosOnly.publishedAt = "2026-08-05T12:00:00Z";
    currentMacosOnly.assets = currentMacosOnly.assets
      .filter((asset: ReleaseAsset) => asset.os === "macos")
      .map((asset: ReleaseAsset) => ({ ...asset, signingStatus: "notarized" }));

    const releases = buildReleaseCollection(currentMacosOnly, {
      "./release-history/0.1.0-canary.3.json": previousFull,
    });
    const latest = resolveLatestDownloadsByTarget(releases);
    const byTarget = Object.fromEntries(latest.map((item) => [item.target, item]));

    expect(byTarget["macos-arm64"]?.releaseVersion).toBe("0.1.0-canary.4");
    expect(byTarget["macos-arm64"]?.isFromCurrentRelease).toBe(true);
    expect(byTarget["macos-arm64"]?.asset.signingStatus).toBe("notarized");
    expect(byTarget["macos-x86_64"]?.releaseVersion).toBe("0.1.0-canary.4");
    expect(byTarget["windows-x86_64"]?.releaseVersion).toBe("0.1.0-canary.3");
    expect(byTarget["windows-x86_64"]?.isFromCurrentRelease).toBe(false);
    expect(byTarget["linux-x86_64"]?.releaseVersion).toBe("0.1.0-canary.3");
    expect(byTarget["linux-x86_64"]?.isFromCurrentRelease).toBe(false);

    const feed = buildUpdateFeed("canary", releases);
    expect(feed.schemaVersion).toBe(1);
    expect(feed.channel).toBe("canary");
    expect(feed.generatedAt).toBe("2026-08-05T12:00:00Z");
    expect(feed.targets["macos-arm64"]?.version).toBe("0.1.0-canary.4");
    expect(feed.targets["macos-arm64"]?.signingStatus).toBe("notarized");
    expect(feed.targets["macos-arm64"]?.releasePageUrl).toBe(
      "https://chaft.ai/releases/0.1.0-canary.4/",
    );
    expect(feed.targets["macos-arm64"]?.storageFormatVersion).toBe(2);
    expect(feed.targets["windows-x86_64"]?.version).toBe("0.1.0-canary.3");
    expect(feed.targets["linux-x86_64"]?.version).toBe("0.1.0-canary.3");

    const stableFeed = buildUpdateFeed("stable", releases);
    expect(stableFeed.targets).toEqual({});
    expect(stableFeed.generatedAt).toBeNull();
  });

  it("orders update feed candidates by SemVer precedence descending with publishedAt tie-break", () => {
    expect(compareSemVer("0.1.0", "0.1.0-canary.9")).toBeGreaterThan(0);
    expect(compareSemVer("0.1.0-canary.10", "0.1.0-canary.2")).toBeGreaterThan(0);
    expect(compareSemVer("0.1.0-canary.2", "0.1.0-canary.2")).toBe(0);
    expect(compareSemVer("0.2.0-canary.1", "0.1.9")).toBeGreaterThan(0);

    const olderCanaryWithLaterTimestamp = validateReleaseManifest({
      ...publishedCanaryRelease("0.1.0-canary.2"),
      publishedAt: "2026-09-01T12:00:00Z",
    });
    const newerCanaryWithEarlierTimestamp = validateReleaseManifest({
      ...publishedCanaryRelease("0.1.0-canary.10"),
      publishedAt: "2026-08-10T12:00:00Z",
    });
    const feed = buildUpdateFeed("canary", [
      olderCanaryWithLaterTimestamp,
      newerCanaryWithEarlierTimestamp,
    ]);
    expect(feed.targets["macos-arm64"]?.version).toBe("0.1.0-canary.10");
    expect(feed.targets["windows-x86_64"]?.version).toBe("0.1.0-canary.10");

    const olderStable = validateReleaseManifest(
      publishedRelease({ version: "0.1.0", publishedAt: "2026-10-01T00:00:00Z" }),
    );
    const newerStable = validateReleaseManifest(
      publishedRelease({ version: "0.2.0", publishedAt: "2026-09-15T00:00:00Z" }),
    );
    const stableFeed = buildUpdateFeed("stable", [olderStable, newerStable]);
    expect(stableFeed.targets["macos-arm64"]?.version).toBe("0.2.0");
  });

  it("describes selective macOS target coverage accurately", () => {
    const full = validateReleaseManifest(publishedCanaryRelease("0.1.0-canary.4"));
    expect(describeReleaseTargetCoverage(full)).toEqual({
      isPartial: false,
      targetSummary: "Windows · macOS · Linux",
      missingSummary: "",
    });

    const macosAll = publishedCanaryRelease("0.1.0-canary.5");
    macosAll.assets = macosAll.assets
      .filter((asset: ReleaseAsset) => asset.os === "macos")
      .map((asset: ReleaseAsset) => ({ ...asset, signingStatus: "notarized" }));
    expect(describeReleaseTargetCoverage(validateReleaseManifest(macosAll))).toEqual({
      isPartial: true,
      targetSummary: "macOS",
      missingSummary: "Windows and Linux",
    });

    const macosArm64 = publishedCanaryRelease("0.1.0-canary.6");
    macosArm64.assets = macosArm64.assets
      .filter((asset: ReleaseAsset) => asset.os === "macos" && asset.arch === "arm64")
      .map((asset: ReleaseAsset) => ({ ...asset, signingStatus: "notarized" }));
    expect(describeReleaseTargetCoverage(validateReleaseManifest(macosArm64))).toEqual({
      isPartial: true,
      targetSummary: "macOS (Apple Silicon)",
      missingSummary: "macOS Intel, Windows, and Linux",
    });
  });

  it("keeps unsigned-canary outside the stable channel", () => {
    const invalid = publishedRelease();
    invalid.assets[0]!.signingStatus = "unsigned-canary";
    invalid.assets[0]!.evidence.verification = {
      filename: "chaft-desktop-windows-verification.json",
      url: "https://github.com/Jurshsmith/chaft/releases/download/v0.1.0/chaft-desktop-windows-verification.json",
      sizeBytes: 512,
      sha256: "c".repeat(64),
    };
    expect(() => validateReleaseManifest(invalid)).toThrow(
      /not sufficient for an available stable windows artifact/,
    );
  });

  it("requires every unsigned canary smoke receipt and forbids signatures", () => {
    const missingReceipt = publishedCanaryRelease();
    missingReceipt.assets[0]!.evidence.verification = null;
    expect(() => validateReleaseManifest(missingReceipt)).toThrow(
      /verification is required for unsigned-canary artifacts/,
    );

    const signed = publishedCanaryRelease();
    signed.assets[2]!.evidence.signature = {
      filename: `${signed.assets[2]!.filename}.sig`,
      url: `https://github.com/Jurshsmith/chaft/releases/download/v0.1.0-canary.1/${signed.assets[2]!.filename}.sig`,
      sizeBytes: 512,
      sha256: "e".repeat(64),
      format: "sig",
    };
    expect(() => validateReleaseManifest(signed)).toThrow(
      /signature must be null for an unsigned canary/,
    );
  });

  it("requires the exact four release-level evidence files and immutable URLs", () => {
    const missing = publishedCanaryRelease();
    missing.releaseEvidence = null;
    expect(() => validateReleaseManifest(missing)).toThrow(
      /releaseEvidence is required/,
    );

    const wrongFilename = publishedCanaryRelease();
    wrongFilename.releaseEvidence!.inventory.filename = "inventory.json";
    wrongFilename.releaseEvidence!.inventory.url =
      "https://github.com/Jurshsmith/chaft/releases/download/v0.1.0-canary.1/inventory.json";
    expect(() => validateReleaseManifest(wrongFilename)).toThrow(
      /inventory\.filename must equal chaft-desktop-release-inventory\.json/,
    );

    const wrongTag = publishedCanaryRelease();
    wrongTag.releaseEvidence!.aggregateChecksums.url =
      "https://github.com/Jurshsmith/chaft/releases/download/v0.1.0-canary.2/chaft-desktop-release-SHA256SUMS";
    expect(() => validateReleaseManifest(wrongTag)).toThrow(
      /releaseEvidence\.aggregateChecksums\.url.*exact GitHub URL/,
    );
  });
});

describe("release history", () => {
  it("loads published history behind the current release in newest-first order", () => {
    const releases = buildReleaseCollection(rawManifest, {
      "./release-history/0.0.8.json": publishedRelease({
        version: "0.0.8",
        publishedAt: "2026-05-01T10:00:00Z",
      }),
      "./release-history/0.0.9.json": publishedRelease({
        version: "0.0.9",
        publishedAt: "2026-06-01T10:00:00Z",
      }),
    });

    expect(releases.map((release) => release.version)).toEqual([
      currentRelease.version,
      "0.0.9",
      "0.0.8",
    ]);
  });

  it("rejects duplicate versions across current and historical manifests", () => {
    const duplicate = publishedCanaryRelease(rawManifest.version);
    expect(() =>
      buildReleaseCollection(rawManifest, {
        [`./release-history/${rawManifest.version}.json`]: duplicate,
      }),
    ).toThrow(/appears more than once/);
  });

  it("rejects a historical manifest that has not been published", () => {
    const historical = comingSoonCanaryRelease("0.0.1-canary.1");
    expect(() =>
      buildReleaseCollection(rawManifest, {
        "./release-history/0.0.1-canary.1.json": historical,
      }),
    ).toThrow(/must be published/);
  });

  it("requires historical filenames to match their immutable version", () => {
    expect(() =>
      buildReleaseCollection(rawManifest, {
        "./release-history/latest.json": publishedRelease({ version: "0.0.9" }),
      }),
    ).toThrow(/must be named 0\.0\.9\.json/);
  });
});

describe("formatBytes", () => {
  it("uses readable binary units", () => {
    expect(formatBytes(null)).toBe("Size pending");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
  });
});
