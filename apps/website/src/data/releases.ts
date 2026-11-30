import rawManifest from "./release-manifest.json";

const rawHistoricalManifests = import.meta.glob("./release-history/*.json", {
  eager: true,
  import: "default",
}) as Record<string, unknown>;

export const operatingSystems = ["windows", "macos", "linux"] as const;
export const releaseChannels = ["canary", "stable"] as const;
export const releaseStatuses = ["coming-soon", "published"] as const;
export const signingStatuses = [
  "pending",
  "unsigned-canary",
  "checksummed",
  "signed",
  "notarized",
] as const;
export const unsignedCanaryWarning =
  "Do not use Chaft canary builds for sensitive or production communication.";

export type OperatingSystem = (typeof operatingSystems)[number];
export type ReleaseChannel = (typeof releaseChannels)[number];
export type ReleaseStatus = (typeof releaseStatuses)[number];
export type SigningStatus = (typeof signingStatuses)[number];
export type SignatureFormat = "sig" | "asc";

const artifactFormatExtensions: Record<
  OperatingSystem,
  Readonly<Record<string, readonly string[]>>
> = {
  windows: {
    zip: [".zip"],
    msi: [".msi"],
    exe: [".exe"],
  },
  macos: {
    dmg: [".dmg"],
  },
  linux: {
    tgz: [".tgz", ".tar.gz"],
    "tar.gz": [".tar.gz"],
    appimage: [".appimage"],
  },
};

const desktopTargets = {
  "windows-x86_64": {
    id: "windows-x86_64-zip",
    os: "windows",
    arch: "x86_64",
    format: "zip",
  },
  "macos-x86_64": {
    id: "macos-x86_64-dmg",
    os: "macos",
    arch: "x86_64",
    format: "dmg",
  },
  "macos-arm64": {
    id: "macos-arm64-dmg",
    os: "macos",
    arch: "arm64",
    format: "dmg",
  },
  "linux-x86_64": {
    id: "linux-x86_64-appimage",
    os: "linux",
    arch: "x86_64",
    format: "appimage",
  },
} as const;
export type DesktopTargetName = keyof typeof desktopTargets;
export type DesktopTargetSet =
  | "legacy"
  | "current"
  | "macos-all"
  | "macos-arm64";
const legacyDesktopTargetNames = [
  "windows-x86_64",
  "macos-x86_64",
  "linux-x86_64",
] satisfies readonly DesktopTargetName[];
export const canonicalDesktopTargetNames = Object.keys(
  desktopTargets,
) as DesktopTargetName[];
const currentDesktopTargetNames = canonicalDesktopTargetNames;
const macosAllDesktopTargetNames = [
  "macos-x86_64",
  "macos-arm64",
] satisfies readonly DesktopTargetName[];
const macosArm64DesktopTargetNames = [
  "macos-arm64",
] satisfies readonly DesktopTargetName[];
const immutableLegacyReleases = {
  "0.1.0-canary.1": {
    tag: "v0.1.0-canary.1",
    commit: "d021e7d0ea7b143a32ab49529790abc886f0f06c",
  },
  "0.1.0-canary.2": {
    tag: "v0.1.0-canary.2",
    commit: "f21f308d3be377da78ca2123a66996aa563ba825",
  },
} as const;

export interface ReleaseAsset {
  id: string;
  os: OperatingSystem;
  platformLabel: string;
  arch: string;
  format: string;
  filename: string | null;
  url: string;
  available: boolean;
  sizeBytes: number | null;
  sha256: string | null;
  signingStatus: SigningStatus;
  evidence: ReleaseAssetEvidence;
}

export interface ReleaseEvidenceFile {
  filename: string;
  url: string;
  sizeBytes: number;
  sha256: string;
}

export interface ReleaseSignatureEvidenceFile extends ReleaseEvidenceFile {
  format: SignatureFormat;
}

export interface ReleaseAssetEvidence {
  checksums: ReleaseEvidenceFile | null;
  sbom: ReleaseEvidenceFile | null;
  provenance: ReleaseEvidenceFile | null;
  signature: ReleaseSignatureEvidenceFile | null;
  verification: ReleaseEvidenceFile | null;
}

export interface ReleaseLevelEvidence {
  linuxSigningKey?: ReleaseEvidenceFile;
  qtSource: ReleaseEvidenceFile;
  qtSourceChecksums: ReleaseEvidenceFile;
  inventory: ReleaseEvidenceFile;
  aggregateChecksums: ReleaseEvidenceFile;
}

export interface ReleaseManifest {
  schemaVersion: 2;
  channel: ReleaseChannel;
  status: ReleaseStatus;
  version: string;
  tag: string | null;
  publishedAt: string | null;
  commit: string | null;
  releaseUrl: string;
  sourceUrl: string;
  releaseEvidence: ReleaseLevelEvidence | null;
  assets: ReleaseAsset[];
}

const semanticVersionPattern = new RegExp(
  "^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)" +
    "(?:-(?:(?:0|[1-9]\\d*|\\d*[A-Za-z-][0-9A-Za-z-]*)" +
    "(?:\\.(?:0|[1-9]\\d*|\\d*[A-Za-z-][0-9A-Za-z-]*))*))?" +
    "(?:\\+(?:[0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*))?$",
);
const canaryVersionPattern = new RegExp(
  "^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)-canary\\.([1-9]\\d*)$",
);
const stableVersionPattern = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const releaseEvidenceFilenames = {
  qtSource: "Chaft-Qt-6.8.4-corresponding-source.zip",
  qtSourceChecksums: "Chaft-Qt-6.8.4-corresponding-source.zip.sha256",
  inventory: "chaft-desktop-release-inventory.json",
  aggregateChecksums: "chaft-desktop-release-SHA256SUMS",
} as const;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function requireString(
  record: Record<string, unknown>,
  key: string,
  context: string,
): string {
  const value = record[key];
  if (typeof value !== "string" || value.trim().length === 0) {
    throw new Error(`${context}.${key} must be a non-empty string`);
  }
  return value;
}

function nullableString(
  record: Record<string, unknown>,
  key: string,
  context: string,
): string | null {
  const value = record[key];
  if (value === null) return null;
  if (typeof value !== "string" || value.trim().length === 0) {
    throw new Error(`${context}.${key} must be null or a non-empty string`);
  }
  return value;
}

function requireUrl(value: string, context: string): string {
  const parsed = new URL(value);
  if (parsed.protocol !== "https:") {
    throw new Error(`${context} must use https`);
  }
  return value;
}

function parseVersion(value: unknown): string {
  if (typeof value !== "string" || !semanticVersionPattern.test(value)) {
    throw new Error(
      "release.version must be a semantic version without a leading v (for example, 1.2.3 or 1.2.3-beta.1)",
    );
  }
  return value;
}

const numericIdentifierPattern = /^(?:0|[1-9]\d*)$/;

export function compareSemVer(left: string, right: string): number {
  const splitVersion = (raw: string) => {
    const withoutBuild = raw.split("+", 1)[0] ?? raw;
    const dashIndex = withoutBuild.indexOf("-");
    const corePart =
      dashIndex === -1 ? withoutBuild : withoutBuild.slice(0, dashIndex);
    const prereleasePart =
      dashIndex === -1 ? null : withoutBuild.slice(dashIndex + 1);
    const [major = 0, minor = 0, patch = 0] = corePart.split(".").map(Number);
    return {
      major,
      minor,
      patch,
      prerelease: prereleasePart === null ? [] : prereleasePart.split("."),
    };
  };

  const a = splitVersion(left);
  const b = splitVersion(right);
  if (a.major !== b.major) return a.major - b.major;
  if (a.minor !== b.minor) return a.minor - b.minor;
  if (a.patch !== b.patch) return a.patch - b.patch;

  const aHasPre = a.prerelease.length > 0;
  const bHasPre = b.prerelease.length > 0;
  if (!aHasPre && !bHasPre) return 0;
  if (!aHasPre && bHasPre) return 1;
  if (aHasPre && !bHasPre) return -1;

  const length = Math.min(a.prerelease.length, b.prerelease.length);
  for (let index = 0; index < length; index += 1) {
    const leftId = a.prerelease[index]!;
    const rightId = b.prerelease[index]!;
    if (leftId === rightId) continue;
    const leftNumeric = numericIdentifierPattern.test(leftId);
    const rightNumeric = numericIdentifierPattern.test(rightId);
    if (leftNumeric && rightNumeric) {
      return Number(leftId) - Number(rightId);
    }
    if (leftNumeric !== rightNumeric) {
      return leftNumeric ? -1 : 1;
    }
    return leftId < rightId ? -1 : 1;
  }
  return a.prerelease.length - b.prerelease.length;
}

function isRfc3339DateTime(value: string): boolean {
  const match = value.match(
    /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?(?:Z|([+-])(\d{2}):(\d{2}))$/,
  );
  if (!match) return false;

  const [, yearText, monthText, dayText, hourText, minuteText, secondText, , offsetHourText, offsetMinuteText] = match;
  const year = Number(yearText);
  const month = Number(monthText);
  const day = Number(dayText);
  const hour = Number(hourText);
  const minute = Number(minuteText);
  const second = Number(secondText);
  const offsetHour = offsetHourText === undefined ? 0 : Number(offsetHourText);
  const offsetMinute = offsetMinuteText === undefined ? 0 : Number(offsetMinuteText);
  const daysInMonth =
    year > 0 && month >= 1 && month <= 12
      ? new Date(Date.UTC(year, month, 0)).getUTCDate()
      : 0;

  return (
    day >= 1 &&
    day <= daysInMonth &&
    hour <= 23 &&
    minute <= 59 &&
    second <= 59 &&
    offsetHour <= 23 &&
    offsetMinute <= 59 &&
    !Number.isNaN(Date.parse(value))
  );
}

function decodedPathSegments(url: URL, context: string): string[] {
  try {
    return url.pathname
      .split("/")
      .filter(Boolean)
      .map((segment) => decodeURIComponent(segment));
  } catch {
    throw new Error(`${context} contains invalid percent encoding`);
  }
}

function requireExactGitHubUrl(
  value: string,
  expectedOrigin: string,
  expectedSegments: readonly string[],
  context: string,
): void {
  const parsed = new URL(value);
  const actualSegments = decodedPathSegments(parsed, context);
  if (
    parsed.origin !== expectedOrigin ||
    parsed.search !== "" ||
    parsed.hash !== "" ||
    actualSegments.length !== expectedSegments.length ||
    actualSegments.some((segment, index) => segment !== expectedSegments[index])
  ) {
    throw new Error(
      `${context} must be the exact GitHub URL for ${expectedSegments.join("/")}`,
    );
  }
}

function filenameContainsVersion(filename: string, version: string): boolean {
  const escapedVersion = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(
    `(?:^|[^0-9A-Za-z])${escapedVersion}(?:$|[^0-9A-Za-z])`,
  ).test(filename);
}

function validatePublishedReleaseCoherence(release: ReleaseManifest): void {
  if (release.tag === null) {
    throw new Error("release.tag is required for a published release");
  }

  const expectedTag = `v${release.version}`;
  if (release.tag !== expectedTag) {
    throw new Error(`release.tag must equal ${expectedTag}`);
  }

  const source = new URL(release.sourceUrl);
  const repositorySegments = decodedPathSegments(source, "release.sourceUrl");
  if (
    source.hostname.toLowerCase() !== "github.com" ||
    source.search !== "" ||
    source.hash !== "" ||
    repositorySegments.length !== 2
  ) {
    throw new Error("release.sourceUrl must be a GitHub repository root URL");
  }

  requireExactGitHubUrl(
    release.releaseUrl,
    source.origin,
    [...repositorySegments, "releases", "tag", release.tag],
    "release.releaseUrl",
  );

  for (const [index, asset] of release.assets.entries()) {
    if (!asset.available || asset.filename === null) continue;
    const context = `release.assets[${index}]`;
    if (!filenameContainsVersion(asset.filename, release.version)) {
      throw new Error(`${context}.filename must contain release.version ${release.version}`);
    }
    requireExactGitHubUrl(
      asset.url,
      source.origin,
      [...repositorySegments, "releases", "download", release.tag, asset.filename],
      `${context}.url`,
    );

    for (const [kind, evidence] of Object.entries(asset.evidence)) {
      if (evidence === null) continue;
      requireExactGitHubUrl(
        evidence.url,
        source.origin,
        [
          ...repositorySegments,
          "releases",
          "download",
          release.tag,
          evidence.filename,
        ],
        `${context}.evidence.${kind}.url`,
      );
    }
  }

  if (release.releaseEvidence !== null) {
    for (const [kind, evidence] of Object.entries(release.releaseEvidence)) {
      requireExactGitHubUrl(
        evidence.url,
        source.origin,
        [
          ...repositorySegments,
          "releases",
          "download",
          release.tag,
          evidence.filename,
        ],
        `release.releaseEvidence.${kind}.url`,
      );
    }
  }
}

function parseEnum<const T extends readonly string[]>(
  value: unknown,
  values: T,
  context: string,
): T[number] {
  if (typeof value !== "string" || !values.includes(value)) {
    throw new Error(`${context} must be one of: ${values.join(", ")}`);
  }
  return value as T[number];
}

function parseEvidenceFile(
  value: unknown,
  context: string,
): ReleaseEvidenceFile {
  if (!isRecord(value)) throw new Error(`${context} must be an object`);
  const filename = requireString(value, "filename", context);
  if (filename.includes("/") || filename.includes("\\")) {
    throw new Error(`${context}.filename must be a file name, not a path`);
  }
  const sizeBytes = value.sizeBytes;
  if (
    typeof sizeBytes !== "number" ||
    !Number.isSafeInteger(sizeBytes) ||
    sizeBytes <= 0
  ) {
    throw new Error(`${context}.sizeBytes must be a positive integer`);
  }
  const sha256 = requireString(value, "sha256", context);
  if (!/^[a-f0-9]{64}$/i.test(sha256)) {
    throw new Error(`${context}.sha256 must be a 64-character hexadecimal digest`);
  }
  const url = requireUrl(requireString(value, "url", context), `${context}.url`);
  if (decodedPathSegments(new URL(url), `${context}.url`).at(-1) !== filename) {
    throw new Error(`${context}.url must point directly to its final filename`);
  }
  return { filename, url, sizeBytes, sha256 };
}

function parseReleaseEvidence(
  value: unknown,
  channel: ReleaseChannel,
  status: ReleaseStatus,
): ReleaseLevelEvidence | null {
  if (value === null) {
    if (channel === "canary" && status === "published") {
      throw new Error(
        "release.releaseEvidence is required for a published canary release",
      );
    }
    return null;
  }
  if (channel !== "canary" || status !== "published") {
    throw new Error(
      "release.releaseEvidence is allowed only for a published canary release",
    );
  }
  if (!isRecord(value)) {
    throw new Error("release.releaseEvidence must be null or an object");
  }

  const filenamesByKey = { ...releaseEvidenceFilenames, ...(value.linuxSigningKey === undefined ? {} : { linuxSigningKey: "chaft-linux-release-signing-key.gpg" }) };
  const expectedKeys = Object.keys(filenamesByKey);
  const actualKeys = Object.keys(value);
  if (
    actualKeys.length !== expectedKeys.length ||
    expectedKeys.some((key) => !actualKeys.includes(key))
  ) {
    throw new Error(
      `release.releaseEvidence must contain exactly: ${expectedKeys.join(", ")}`,
    );
  }

  const parsed = Object.fromEntries(
    Object.entries(filenamesByKey).map(([key, expectedFilename]) => {
      const evidence = parseEvidenceFile(
        value[key],
        `release.releaseEvidence.${key}`,
      );
      if (evidence.filename !== expectedFilename) {
        throw new Error(
          `release.releaseEvidence.${key}.filename must equal ${expectedFilename}`,
        );
      }
      return [key, evidence];
    }),
  ) as unknown as ReleaseLevelEvidence;

  const filenames = Object.values(parsed).map((evidence) => evidence.filename);
  const urls = Object.values(parsed).map((evidence) => evidence.url);
  if (new Set(filenames).size !== filenames.length) {
    throw new Error("release.releaseEvidence filenames must be unique");
  }
  if (new Set(urls).size !== urls.length) {
    throw new Error("release.releaseEvidence URLs must be unique");
  }
  return parsed;
}

function parseAssetEvidence(
  value: unknown,
  context: string,
  os: OperatingSystem,
  targetName: string,
  artifactFilename: string | null,
  available: boolean,
  signingStatus: SigningStatus,
  channel: ReleaseChannel,
): ReleaseAssetEvidence {
  if (!isRecord(value)) throw new Error(`${context} must be an object`);
  const nullableEvidence = (key: string): ReleaseEvidenceFile | null => {
    const evidence = value[key];
    return evidence === null
      ? null
      : parseEvidenceFile(evidence, `${context}.${key}`);
  };

  const checksums = nullableEvidence("checksums");
  const sbom = nullableEvidence("sbom");
  const provenance = nullableEvidence("provenance");
  const verification = nullableEvidence("verification");
  const rawSignature = value.signature;
  let signature: ReleaseSignatureEvidenceFile | null = null;
  if (rawSignature !== null) {
    if (!isRecord(rawSignature)) {
      throw new Error(`${context}.signature must be null or an object`);
    }
    const file = parseEvidenceFile(rawSignature, `${context}.signature`);
    const format = parseEnum(
      rawSignature.format,
      ["sig", "asc"] as const,
      `${context}.signature.format`,
    );
    signature = { ...file, format };
  }

  const allEvidence = [checksums, sbom, provenance, signature, verification];
  if (!available && allEvidence.some((file) => file !== null)) {
    throw new Error(`${context} must remain null while the artifact is unavailable`);
  }
  if (available && (checksums === null || sbom === null || provenance === null)) {
    throw new Error(
      `${context} must include checksums, SBOM, and provenance for an available artifact`,
    );
  }
  if (
    available &&
    (signingStatus === "unsigned-canary" ||
      signingStatus === "signed" ||
      signingStatus === "notarized") &&
    verification === null
  ) {
    throw new Error(
      `${context}.verification is required for ${signingStatus} artifacts`,
    );
  }
  if (available && signingStatus === "checksummed" && verification !== null) {
    throw new Error(
      `${context}.verification must be null for a checksummed-only artifact`,
    );
  }
  if (available && signingStatus === "unsigned-canary" && signature !== null) {
    throw new Error(
      `${context}.signature must be null for an unsigned canary artifact`,
    );
  }
  if (available && os === "macos" && signingStatus === "notarized" && signature !== null) {
    throw new Error(
      `${context}.signature must be null for a notarized macOS artifact`,
    );
  }
  if (
    available &&
    channel === "canary" &&
    verification === null
  ) {
    throw new Error(
      `${context}.verification is required for an unsigned canary artifact`,
    );
  }
  if (available && os === "linux" && signingStatus === "signed" && signature === null) {
    throw new Error(`${context}.signature is required for signed Linux artifacts`);
  }

  const metadataSuffixes = {
    checksums: "SHA256SUMS",
    sbom: "sbom.cdx.json",
    provenance: "provenance.json",
    verification: "verification.json",
  } as const;
  for (const [kind, suffix] of Object.entries(metadataSuffixes)) {
    const file = { checksums, sbom, provenance, verification }[
      kind as keyof typeof metadataSuffixes
    ];
    const acceptedFilenames = [
      `chaft-desktop-${os}-${suffix}`,
      `chaft-desktop-${targetName}-${suffix}`,
    ];
    if (file !== null && !acceptedFilenames.includes(file.filename)) {
      throw new Error(
        `${context}.${kind}.filename must identify the asset's desktop target`,
      );
    }
  }
  if (
    signature !== null &&
    (artifactFilename === null ||
      signature.filename !== `${artifactFilename}.${signature.format}`)
  ) {
    throw new Error(
      `${context}.signature.filename must identify the artifact's detached signature`,
    );
  }

  return { checksums, sbom, provenance, signature, verification };
}

function parseAsset(
  value: unknown,
  index: number,
  channel: ReleaseChannel,
  status: ReleaseStatus,
): ReleaseAsset {
  const context = `release.assets[${index}]`;
  if (!isRecord(value)) throw new Error(`${context} must be an object`);

  const available = value.available;
  if (typeof available !== "boolean") {
    throw new Error(`${context}.available must be a boolean`);
  }

  const sizeBytes = value.sizeBytes;
  if (
    sizeBytes !== null &&
    (typeof sizeBytes !== "number" || !Number.isSafeInteger(sizeBytes) || sizeBytes <= 0)
  ) {
    throw new Error(`${context}.sizeBytes must be null or a positive integer`);
  }

  const sha256 = nullableString(value, "sha256", context);
  if (sha256 !== null && !/^[a-f0-9]{64}$/i.test(sha256)) {
    throw new Error(`${context}.sha256 must be a 64-character hexadecimal digest`);
  }

  const filename = nullableString(value, "filename", context);
  if (filename !== null && (filename.includes("/") || filename.includes("\\"))) {
    throw new Error(`${context}.filename must be a file name, not a path`);
  }
  if (available && (filename === null || sizeBytes === null || sha256 === null)) {
    throw new Error(`${context} must include filename, sizeBytes, and sha256 when available`);
  }

  const os = parseEnum(value.os, operatingSystems, `${context}.os`);
  const format = requireString(value, "format", context).toLowerCase();
  const allowedExtensions = artifactFormatExtensions[os][format];
  if (!allowedExtensions) {
    throw new Error(
      `${context}.format must be one of: ${Object.keys(artifactFormatExtensions[os]).join(", ")}`,
    );
  }
  if (
    filename !== null &&
    !allowedExtensions.some((extension) =>
      filename.toLowerCase().endsWith(extension),
    )
  ) {
    throw new Error(
      `${context}.filename extension must match ${os} ${format} format`,
    );
  }
  const url = requireUrl(requireString(value, "url", context), `${context}.url`);
  const signingStatus = parseEnum(
    value.signingStatus,
    signingStatuses,
    `${context}.signingStatus`,
  );
  if (available && signingStatus === "pending") {
    throw new Error(`${context}.signingStatus cannot be pending when available`);
  }
  if (!available && signingStatus !== "pending") {
    throw new Error(`${context}.signingStatus must be pending while unavailable`);
  }
  const id = requireString(value, "id", context);
  const platformLabel = requireString(value, "platformLabel", context);
  const arch = requireString(value, "arch", context);
  const targetName = `${os}-${arch}`;
  if (available) {
    if (status !== "published") {
      throw new Error(
        `release.status must be published before ${context}.signingStatus may be final`,
      );
    }
    if (channel === "canary") {
      if (
        signingStatus !== "unsigned-canary" &&
        !(os === "linux" && signingStatus === "signed") &&
        !(os === "macos" && signingStatus === "notarized")
      ) {
        throw new Error(
          `${context}.signingStatus must be unsigned-canary (or signed on Linux, or notarized on macOS) for a canary release`,
        );
      }
    } else {
      const requiredSigningState: Record<
        OperatingSystem,
        readonly SigningStatus[]
      > = {
        windows: ["signed"],
        macos: ["notarized"],
        linux: ["checksummed", "signed"],
      };
      if (!requiredSigningState[os].includes(signingStatus)) {
        throw new Error(
          `${context}.signingStatus is not sufficient for an available stable ${os} artifact`,
        );
      }
    }
    if (decodedPathSegments(new URL(url), `${context}.url`).at(-1) !== filename) {
      throw new Error(`${context}.url must point directly to its final filename`);
    }
  }
  const evidence = parseAssetEvidence(
    value.evidence,
    `${context}.evidence`,
    os,
    targetName,
    filename,
    available,
    signingStatus,
    channel,
  );

  return {
    id,
    os,
    platformLabel,
    arch,
    format,
    filename,
    url,
    available,
    sizeBytes,
    sha256,
    signingStatus,
    evidence,
  };
}

function validateDesktopTargetSet(
  assets: readonly ReleaseAsset[],
  identity: {
    status: ReleaseStatus;
    version: string;
    tag: string | null;
    commit: string | null;
  },
): DesktopTargetSet {
  const targetNames = new Set<DesktopTargetName>();
  const assetIds = new Set<string>();
  for (const [index, asset] of assets.entries()) {
    const context = `release.assets[${index}]`;
    const targetName = `${asset.os}-${asset.arch}` as DesktopTargetName;
    const expected = desktopTargets[targetName];
    if (
      expected === undefined ||
      asset.id !== expected.id ||
      asset.os !== expected.os ||
      asset.arch !== expected.arch ||
      asset.format !== expected.format
    ) {
      throw new Error(
        `${context} must match one canonical desktop target id, OS, architecture, and format`,
      );
    }
    if (targetNames.has(targetName)) {
      throw new Error(`release desktop target ${targetName} is duplicated`);
    }
    if (assetIds.has(asset.id)) {
      throw new Error(`release asset id ${asset.id} is duplicated`);
    }
    targetNames.add(targetName);
    assetIds.add(asset.id);
  }

  const signature = [...targetNames].sort().join("|");
  const legacySignature = [...legacyDesktopTargetNames].sort().join("|");
  const currentSignature = [...currentDesktopTargetNames].sort().join("|");
  const macosAllSignature = [...macosAllDesktopTargetNames].sort().join("|");
  const macosArm64Signature = [...macosArm64DesktopTargetNames].sort().join("|");
  let targetSet: DesktopTargetSet;
  if (signature === legacySignature) {
    targetSet = "legacy";
  } else if (signature === currentSignature) {
    targetSet = "current";
  } else if (signature === macosAllSignature && identity.status === "published") {
    targetSet = "macos-all";
  } else if (signature === macosArm64Signature && identity.status === "published") {
    targetSet = "macos-arm64";
  } else {
    throw new Error(
      "release.assets must contain exactly the legacy three-target set or the current four-target set, or an approved published macOS-only target set (macos-all or macos-arm64)",
    );
  }
  if (targetSet === "legacy") {
    const immutableIdentity =
      immutableLegacyReleases[
        identity.version as keyof typeof immutableLegacyReleases
      ];
    if (
      identity.status !== "published" ||
      immutableIdentity === undefined ||
      identity.tag !== immutableIdentity.tag ||
      identity.commit !== immutableIdentity.commit
    ) {
      throw new Error(
        "the legacy three-target set is accepted only for an exact immutable published legacy release",
      );
    }
  }

  const metadataSuffixes = {
    checksums: "SHA256SUMS",
    sbom: "sbom.cdx.json",
    provenance: "provenance.json",
    verification: "verification.json",
  } as const;
  for (const [index, asset] of assets.entries()) {
    const metadataScope =
      targetSet === "legacy" ? asset.os : `${asset.os}-${asset.arch}`;
    for (const [kind, suffix] of Object.entries(metadataSuffixes)) {
      const file = asset.evidence[kind as keyof typeof metadataSuffixes];
      if (
        file !== null &&
        file.filename !== `chaft-desktop-${metadataScope}-${suffix}`
      ) {
        throw new Error(
          `release.assets[${index}].evidence.${kind}.filename must bind to ${metadataScope}`,
        );
      }
    }
  }
  return targetSet;
}

export function validateReleaseManifest(value: unknown): ReleaseManifest {
  if (!isRecord(value)) throw new Error("release manifest must be an object");
  if (value.schemaVersion !== 2) {
    throw new Error("release.schemaVersion must equal 2");
  }
  if (!Array.isArray(value.assets) || value.assets.length === 0) {
    throw new Error("release.assets must contain at least one asset");
  }

  const channel = parseEnum(value.channel, releaseChannels, "release.channel");
  const status = parseEnum(value.status, releaseStatuses, "release.status");
  const version = parseVersion(value.version);
  if (channel === "canary" && !canaryVersionPattern.test(version)) {
    throw new Error(
      "release.version must be an exact X.Y.Z-canary.N version with N greater than zero for the canary channel",
    );
  }
  if (channel === "stable" && !stableVersionPattern.test(version)) {
    throw new Error(
      "release.version must be an exact X.Y.Z version for the stable channel",
    );
  }

  const tag = nullableString(value, "tag", "release");
  if (tag !== null && tag !== `v${version}`) {
    throw new Error(`release.tag must equal v${version}`);
  }

  const publishedAt = nullableString(value, "publishedAt", "release");
  if (status === "published" && publishedAt === null) {
    throw new Error("release.publishedAt is required for a published release");
  }
  if (status === "coming-soon" && publishedAt !== null) {
    throw new Error("release.publishedAt must be null while a release is coming soon");
  }
  if (publishedAt !== null && !isRfc3339DateTime(publishedAt)) {
    throw new Error(
      "release.publishedAt must be an RFC 3339 date-time with a timezone",
    );
  }

  const commit = nullableString(value, "commit", "release");
  if (commit !== null && !/^[a-f0-9]{40,64}$/i.test(commit)) {
    throw new Error("release.commit must be a 40-to-64-character hexadecimal revision");
  }
  if (status === "published" && commit === null) {
    throw new Error("release.commit is required for a published release");
  }
  if (status === "coming-soon" && (tag !== null || commit !== null)) {
    throw new Error(
      "release.tag and release.commit must be null while a release is coming soon",
    );
  }

  const assets = value.assets.map((asset, index) =>
    parseAsset(asset, index, channel, status),
  );
  const targetSet = validateDesktopTargetSet(assets, {
    status,
    version,
    tag,
    commit,
  });
  if (targetSet === "legacy" || targetSet === "current") {
    for (const os of operatingSystems) {
      if (!assets.some((asset) => asset.os === os)) {
        throw new Error(`release.assets must include a ${os} option`);
      }
    }
  }
  if (new Set(assets.map((asset) => asset.id)).size !== assets.length) {
    throw new Error("release asset ids must be unique");
  }
  const availableAssets = assets.filter((asset) => asset.available);
  const availableFilenames = availableAssets.map((asset) => asset.filename);
  if (new Set(availableFilenames).size !== availableFilenames.length) {
    throw new Error("available release asset filenames must be unique");
  }
  const availableUrls = availableAssets.map((asset) => asset.url);
  if (new Set(availableUrls).size !== availableUrls.length) {
    throw new Error("available release asset URLs must be unique");
  }

  if (status !== "published" && assets.some((asset) => asset.available)) {
    throw new Error("release.status must be published before an asset can be available");
  }
  if (
    status === "published" &&
    assets.some((asset) => !asset.available)
  ) {
    throw new Error(
      "a published release must include an available asset for every platform and canonical desktop target",
    );
  }

  const releaseEvidence = parseReleaseEvidence(
    value.releaseEvidence,
    channel,
    status,
  );
  const hasSignedLinuxCanary = channel === "canary" && assets.some((asset) => asset.os === "linux" && asset.signingStatus === "signed");
  if (hasSignedLinuxCanary !== (releaseEvidence?.linuxSigningKey !== undefined)) {
    throw new Error("release.releaseEvidence.linuxSigningKey is required only for signed Linux canaries");
  }


  const release: ReleaseManifest = {
    schemaVersion: 2,
    channel,
    status,
    version,
    tag,
    publishedAt,
    commit,
    releaseUrl: requireUrl(
      requireString(value, "releaseUrl", "release"),
      "release.releaseUrl",
    ),
    sourceUrl: requireUrl(
      requireString(value, "sourceUrl", "release"),
      "release.sourceUrl",
    ),
    releaseEvidence,
    assets,
  };

  if (release.status === "published") {
    validatePublishedReleaseCoherence(release);
  }

  return release;
}

function historyFilename(path: string): string {
  return path.split(/[\\/]/).at(-1) ?? path;
}

export function buildReleaseCollection(
  currentValue: unknown,
  historicalValues: Readonly<Record<string, unknown>> = {},
): readonly ReleaseManifest[] {
  const current = validateReleaseManifest(currentValue);
  const historical = Object.entries(historicalValues).map(([path, value]) => {
    let release: ReleaseManifest;
    try {
      release = validateReleaseManifest(value);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new Error(`invalid historical release manifest ${path}: ${message}`);
    }

    if (release.status !== "published") {
      throw new Error(`historical release manifest ${path} must be published`);
    }
    if (historyFilename(path) !== `${release.version}.json`) {
      throw new Error(
        `historical release manifest ${path} must be named ${release.version}.json`,
      );
    }
    return release;
  });

  const releases = [current, ...historical];
  const versions = new Set<string>();
  for (const release of releases) {
    if (versions.has(release.version)) {
      throw new Error(`release version ${release.version} appears more than once`);
    }
    versions.add(release.version);
  }

  historical.sort((left, right) => {
    const publishedDifference =
      Date.parse(right.publishedAt ?? "") - Date.parse(left.publishedAt ?? "");
    return publishedDifference || compareSemVer(right.version, left.version);
  });

  return Object.freeze([current, ...historical]);
}

export function formatBytes(bytes: number | null): string {
  if (bytes === null) return "Size pending";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)} ${units[unitIndex]}`;
}

export function formatSigningStatus(status: SigningStatus): string {
  return {
    pending: "Signing pending",
    "unsigned-canary": "Unsigned canary",
    checksummed: "Checksummed",
    signed: "Signed",
    notarized: "Signed and notarized",
  }[status];
}

const operatingSystemLabels: Record<OperatingSystem, string> = {
  windows: "Windows",
  macos: "macOS",
  linux: "Linux",
};

export function releaseOperatingSystems(
  release: Pick<ReleaseManifest, "assets">,
): OperatingSystem[] {
  const present = new Set(release.assets.map((asset) => asset.os));
  return operatingSystems.filter((os) => present.has(os));
}

export function formatReleasePlatforms(
  release: Pick<ReleaseManifest, "assets">,
): string {
  return releaseOperatingSystems(release)
    .map((os) => operatingSystemLabels[os])
    .join(" · ");
}

function formatEnglishList(items: readonly string[]): string {
  if (items.length <= 1) return items[0] ?? "";
  if (items.length === 2) return `${items[0]} and ${items[1]}`;
  return `${items.slice(0, -1).join(", ")}, and ${items[items.length - 1]}`;
}

export function describeReleaseTargetCoverage(
  release: Pick<ReleaseManifest, "assets">,
): {
  isPartial: boolean;
  targetSummary: string;
  missingSummary: string;
} {
  const includedTargets = new Set(
    release.assets.map((asset) => `${asset.os}-${asset.arch}` as DesktopTargetName),
  );
  if (includedTargets.size >= canonicalDesktopTargetNames.length) {
    return {
      isPartial: false,
      targetSummary: formatReleasePlatforms(release),
      missingSummary: "",
    };
  }

  const targetLabels: Record<DesktopTargetName, string> = {
    "windows-x86_64": "Windows",
    "macos-x86_64": "macOS Intel",
    "macos-arm64": "macOS (Apple Silicon)",
    "linux-x86_64": "Linux",
  };
  const bothMacosIncluded =
    includedTargets.has("macos-x86_64") && includedTargets.has("macos-arm64");
  const includedParts: string[] = [];
  if (includedTargets.has("windows-x86_64")) includedParts.push("Windows");
  if (bothMacosIncluded) {
    includedParts.push("macOS");
  } else {
    if (includedTargets.has("macos-arm64")) {
      includedParts.push(targetLabels["macos-arm64"]);
    }
    if (includedTargets.has("macos-x86_64")) {
      includedParts.push(targetLabels["macos-x86_64"]);
    }
  }
  if (includedTargets.has("linux-x86_64")) includedParts.push("Linux");

  const bothMacosMissing =
    !includedTargets.has("macos-x86_64") && !includedTargets.has("macos-arm64");
  const missingParts: string[] = [];
  if (bothMacosMissing) {
    missingParts.push("macOS");
  } else {
    if (!includedTargets.has("macos-x86_64")) {
      missingParts.push(targetLabels["macos-x86_64"]);
    }
    if (!includedTargets.has("macos-arm64")) {
      missingParts.push(targetLabels["macos-arm64"]);
    }
  }
  if (!includedTargets.has("windows-x86_64")) missingParts.push("Windows");
  if (!includedTargets.has("linux-x86_64")) missingParts.push("Linux");

  return {
    isPartial: true,
    targetSummary: formatEnglishList(includedParts),
    missingSummary: formatEnglishList(missingParts),
  };
}

export interface ResolvedTargetDownload {
  target: DesktopTargetName;
  asset: ReleaseAsset;
  releaseVersion: string;
  releaseTag: string | null;
  releaseChannel: ReleaseChannel;
  publishedAt: string | null;
  isFromCurrentRelease: boolean;
}

export function resolveLatestDownloadsByTarget(
  releases: readonly ReleaseManifest[],
): ResolvedTargetDownload[] {
  const currentVersion = releases[0]?.version ?? null;
  const resolved: ResolvedTargetDownload[] = [];

  for (const target of canonicalDesktopTargetNames) {
    let fallback: ResolvedTargetDownload | null = null;
    for (const release of releases) {
      const asset = release.assets.find(
        (candidate) => `${candidate.os}-${candidate.arch}` === target,
      );
      if (!asset) continue;
      const entry: ResolvedTargetDownload = {
        target,
        asset,
        releaseVersion: release.version,
        releaseTag: release.tag,
        releaseChannel: release.channel,
        publishedAt: release.publishedAt,
        isFromCurrentRelease: release.version === currentVersion,
      };
      if (asset.available) {
        resolved.push(entry);
        fallback = null;
        break;
      }
      if (fallback === null) {
        fallback = entry;
      }
    }
    if (fallback !== null) {
      resolved.push(fallback);
    }
  }

  return resolved;
}

export interface UpdateFeedTargetEntry {
  version: string;
  tag: string;
  publishedAt: string | null;
  signingStatus: SigningStatus;
  filename: string;
  downloadUrl: string;
  releasePageUrl: string;
  sha256: string;
  sizeBytes: number;
  storageFormatVersion: number;
}

export interface UpdateFeedDocument {
  schemaVersion: 1;
  channel: ReleaseChannel;
  generatedAt: string | null;
  storageFormatVersion: number;
  targets: Partial<Record<DesktopTargetName, UpdateFeedTargetEntry>>;
}

export const CURRENT_STORAGE_FORMAT_VERSION = 2;

export function buildUpdateFeed(
  channel: ReleaseChannel,
  releases: readonly ReleaseManifest[],
  resolveReleasePageUrl: (version: string) => string = (version) =>
    `https://chaft.ai/releases/${version}/`,
): UpdateFeedDocument {
  const channelReleases = releases
    .filter(
      (release) => release.status === "published" && release.channel === channel,
    )
    .sort((left, right) => {
      const semverDifference = compareSemVer(right.version, left.version);
      if (semverDifference !== 0) return semverDifference;
      return (
        Date.parse(right.publishedAt ?? "") - Date.parse(left.publishedAt ?? "")
      );
    });
  const targets: Partial<Record<DesktopTargetName, UpdateFeedTargetEntry>> = {};
  let latestPublishedAt: string | null = null;

  for (const target of canonicalDesktopTargetNames) {
    for (const release of channelReleases) {
      const asset = release.assets.find(
        (candidate) =>
          `${candidate.os}-${candidate.arch}` === target && candidate.available,
      );
      if (
        !asset ||
        release.tag === null ||
        asset.filename === null ||
        asset.sha256 === null ||
        asset.sizeBytes === null
      ) {
        continue;
      }
      targets[target] = {
        version: release.version,
        tag: release.tag,
        publishedAt: release.publishedAt,
        signingStatus: asset.signingStatus,
        filename: asset.filename,
        downloadUrl: asset.url,
        releasePageUrl: resolveReleasePageUrl(release.version),
        sha256: asset.sha256,
        sizeBytes: asset.sizeBytes,
        storageFormatVersion: CURRENT_STORAGE_FORMAT_VERSION,
      };
      if (
        release.publishedAt !== null &&
        (latestPublishedAt === null ||
          Date.parse(release.publishedAt) > Date.parse(latestPublishedAt))
      ) {
        latestPublishedAt = release.publishedAt;
      }
      break;
    }
  }

  return {
    schemaVersion: 1,
    channel,
    generatedAt: latestPublishedAt,
    storageFormatVersion: CURRENT_STORAGE_FORMAT_VERSION,
    targets,
  };
}

export const currentRelease = validateReleaseManifest(rawManifest);
export const allReleases = buildReleaseCollection(
  rawManifest,
  rawHistoricalManifests,
);
