import {
  formatSigningStatus,
  resolveLatestDownloadsByTarget,
  type OperatingSystem,
  type ReleaseAsset,
  type ReleaseManifest,
} from "../data/releases";

const platformDetails = {
  windows: {
    code: "win",
    label: "Windows",
  },
  macos: {
    code: "mac",
    label: "macOS",
  },
  linux: {
    code: "linux",
    label: "Linux",
  },
} as const;

const formatLabels: Record<string, string> = {
  appimage: "AppImage",
  dmg: "DMG",
  exe: "EXE",
  msi: "MSI",
  tar: "TAR",
  tgz: "TGZ",
  zip: "ZIP",
};

export interface DownloadOption {
  asset: ReleaseAsset;
  accessibleName: string;
  formatLabel: string;
  variantLabel: string;
  releaseVersion: string;
  isFromCurrentRelease: boolean;
  signingLabel: string;
}

export interface DownloadPlatform {
  code: string;
  id: OperatingSystem;
  label: string;
  availability: "available" | "coming-soon";
  comingSoonNote?: string;
  options: DownloadOption[];
}

export const publicSupportedOperatingSystems: readonly OperatingSystem[] = [
  "macos",
];

const comingSoonNotes: Partial<Record<OperatingSystem, string>> = {
  windows:
    "Windows builds are coming soon. Chaft currently supports macOS (Apple Silicon and Intel) only.",
  linux:
    "Linux builds are coming soon. Chaft currently supports macOS (Apple Silicon and Intel) only.",
};

export function formatArtifactLabel(format: string): string {
  return formatLabels[format.toLowerCase()] ?? format;
}

export function formatVariantLabel(asset: ReleaseAsset): string {
  if (asset.os === "macos") {
    if (asset.arch === "arm64") return "Apple Silicon · arm64";
    if (asset.arch === "x86_64") return "Intel · x86_64";
  }
  return asset.arch;
}

function sortPlatformOptions<T extends { asset: ReleaseAsset }>(
  id: OperatingSystem,
  entries: readonly T[],
): T[] {
  return [...entries].sort((left, right) => {
    if (left.asset.available !== right.asset.available) {
      return left.asset.available ? -1 : 1;
    }
    if (id !== "macos") return left.asset.arch.localeCompare(right.asset.arch);
    if (left.asset.arch === "arm64") return -1;
    if (right.asset.arch === "arm64") return 1;
    return left.asset.arch.localeCompare(right.asset.arch);
  });
}

export function buildDownloadPlatforms(
  release: Pick<ReleaseManifest, "assets" | "version">,
): DownloadPlatform[] {
  const platformOrder: OperatingSystem[] = ["windows", "macos", "linux"];

  return platformOrder
    .map((id) => {
      const details = platformDetails[id];
      const assets = sortPlatformOptions(
        id,
        release.assets
          .filter((asset) => asset.os === id)
          .map((asset) => ({ asset })),
      );

      return {
        ...details,
        id,
        availability: "available" as const,
        options: assets.map(({ asset }) => {
          const formatLabel = formatArtifactLabel(asset.format);
          return {
            asset,
            formatLabel,
            variantLabel: formatVariantLabel(asset),
            accessibleName: `Download Chaft ${release.version} for ${details.label} ${asset.arch} as ${formatLabel}`,
            releaseVersion: release.version,
            isFromCurrentRelease: true,
            signingLabel: formatSigningStatus(asset.signingStatus),
          };
        }),
      };
    })
    .filter((platform) => platform.options.length > 0);
}

export function buildPublicDownloadPlatforms(
  release: Pick<ReleaseManifest, "assets" | "version">,
): DownloadPlatform[] {
  const platformOrder: OperatingSystem[] = ["macos", "windows", "linux"];
  const supported = new Set<OperatingSystem>(publicSupportedOperatingSystems);

  return platformOrder.map((id) => {
    const details = platformDetails[id];
    if (!supported.has(id)) {
      return {
        ...details,
        id,
        availability: "coming-soon",
        comingSoonNote:
          comingSoonNotes[id] ??
          `${details.label} builds are coming soon. Chaft currently supports macOS only.`,
        options: [],
      };
    }

    const assets = sortPlatformOptions(
      id,
      release.assets
        .filter((asset) => asset.os === id)
        .map((asset) => ({ asset })),
    );

    return {
      ...details,
      id,
      availability: assets.some(({ asset }) => asset.available)
        ? "available"
        : "coming-soon",
      ...(assets.some(({ asset }) => asset.available)
        ? {}
        : { comingSoonNote: `${details.label} packages are being prepared.` }),
      options: assets.map(({ asset }) => {
        const formatLabel = formatArtifactLabel(asset.format);
        return {
          asset,
          formatLabel,
          variantLabel: formatVariantLabel(asset),
          accessibleName: `Download Chaft ${release.version} for ${details.label} ${asset.arch} as ${formatLabel}`,
          releaseVersion: release.version,
          isFromCurrentRelease: true,
          signingLabel: formatSigningStatus(asset.signingStatus),
        };
      }),
    };
  });
}

export function buildLatestDownloadPlatforms(
  releases: readonly ReleaseManifest[],
): DownloadPlatform[] {
  const platformOrder: OperatingSystem[] = ["windows", "macos", "linux"];
  const latestTargets = resolveLatestDownloadsByTarget(releases);

  return platformOrder
    .map((id) => {
      const details = platformDetails[id];
      const entries = sortPlatformOptions(
        id,
        latestTargets.filter((entry) => entry.asset.os === id),
      );

      return {
        ...details,
        id,
        availability: "available" as const,
        options: entries.map((entry) => {
          const formatLabel = formatArtifactLabel(entry.asset.format);
          return {
            asset: entry.asset,
            formatLabel,
            variantLabel: formatVariantLabel(entry.asset),
            accessibleName: `Download Chaft ${entry.releaseVersion} for ${details.label} ${entry.asset.arch} as ${formatLabel}`,
            releaseVersion: entry.releaseVersion,
            isFromCurrentRelease: entry.isFromCurrentRelease,
            signingLabel: formatSigningStatus(entry.asset.signingStatus),
          };
        }),
      };
    })
    .filter((platform) => platform.options.length > 0);
}
