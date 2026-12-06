import rawUpdatePolicy from "./update-policy.json";
import {
  allReleases,
  buildUpdateFeed,
  CURRENT_STORAGE_FORMAT_VERSION,
  type DesktopTargetName,
  type ReleaseChannel,
  type ReleaseManifest,
  type SigningStatus,
} from "./releases";

const rawSignedFeeds = import.meta.glob("./signed-feeds/*.v2.json", {
  eager: true,
  import: "default",
});

export const UPDATE_FEED_V2_TYPE = "chaft.update-feed.v2" as const;
export const SIGNED_UPDATE_FEED_KIND = "chaft.signed-update-feed.v2" as const;
export const CURRENT_SYNC_PROTOCOL_VERSION = 1;
export const DEFAULT_MIN_READER_STORAGE_FORMAT_VERSION = 1;

export interface UpdateDeprecationRuleV2 {
  range: string;
  sunsetAt: string;
  reason: string;
  advisoryUrl?: string;
}

export interface UpdateRevocationRuleV2 {
  version: string;
  severity: string;
  cve?: string;
  reason: string;
  advisoryUrl?: string;
  blockSync: boolean;
}

export interface UpdateRolloutPolicyV2 {
  percentage: number;
  seed: string;
}

export interface UpdateLifecyclePolicyV2 {
  minimumSupportedVersion?: string;
  recommendedVersion?: string;
  deprecatedRanges: UpdateDeprecationRuleV2[];
  revokedVersions: UpdateRevocationRuleV2[];
  rollout?: UpdateRolloutPolicyV2;
}

export interface UpdateFeedTargetV2 {
  version: string;
  bundleVersion?: string;
  tag: string;
  publishedAt: string | null;
  signingStatus: SigningStatus;
  minimumOsVersion?: string;
  filename: string;
  downloadUrl: string;
  releasePageUrl: string;
  sha256: string;
  sizeBytes: number;
  storageFormatVersion: number;
  minReaderStorageFormatVersion: number;
  protocolVersion: number;
}

export interface UpdateFeedV2 {
  schemaVersion: 2;
  feedType: typeof UPDATE_FEED_V2_TYPE;
  channel: ReleaseChannel;
  sequence: number;
  publishedAt: string;
  expiresAt: string;
  storageFormatVersion: number;
  protocolVersion: number;
  policy: UpdateLifecyclePolicyV2;
  targets: Partial<Record<DesktopTargetName, UpdateFeedTargetV2>>;
}

export interface RootKeySignatureV2 {
  rootKeyId: string;
  signatureBase64: string;
}

export interface SignedRootDelegationV2 {
  payloadBase64: string;
  signatures: RootKeySignatureV2[];
}

export interface SignedUpdateFeedEnvelopeV2 {
  envelopeVersion: 2;
  kind: typeof SIGNED_UPDATE_FEED_KIND;
  payloadBase64: string;
  keyId: string;
  signatureBase64: string;
  delegation: SignedRootDelegationV2;
}

export interface UpdateChannelPolicyConfig {
  sequence: number;
  expiresInDays: number;
  publishedAt?: string;
  minimumSupportedVersion: string | null;
  recommendedVersion: string | null;
  deprecatedRanges: UpdateDeprecationRuleV2[];
  revokedVersions: UpdateRevocationRuleV2[];
  rollout: UpdateRolloutPolicyV2 | null;
}

export interface UpdatePolicyConfig {
  schemaVersion: 2;
  storageFormatVersion: number;
  minReaderStorageFormatVersion: number;
  protocolVersion: number;
  defaultMacosMinimumOsVersion: string;
  defaultPublishedAt: string;
  channels: Record<ReleaseChannel, UpdateChannelPolicyConfig>;
}

export interface UpdateIndexChannelV2 {
  feedUrl: string;
  signed: boolean;
  sequence: number;
  publishedAt: string;
  expiresAt: string;
  targets: string[];
}

export interface UpdateIndexV2 {
  schemaVersion: 2;
  storageFormatVersion: number;
  protocolVersion: number;
  channels: Record<ReleaseChannel, UpdateIndexChannelV2>;
}

export type PublishedUpdateFeedResultV2 =
  | {
      signed: true;
      document: SignedUpdateFeedEnvelopeV2;
      feed: UpdateFeedV2;
    }
  | {
      signed: false;
      document: UpdateFeedV2;
      feed: UpdateFeedV2;
    };

const SEMVER_RE =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(canary|beta|rc)\.(0|[1-9]\d*))?$/;
const GENERAL_SEMVER_RE =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const ISO_UTC_RE =
  /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})$/;

function isObjectRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function assertPositiveInteger(value: unknown, label: string): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 1) {
    throw new Error(`${label} must be a positive integer`);
  }
  return value;
}

function assertNonEmptyString(value: unknown, label: string): string {
  if (typeof value !== "string" || value.trim().length === 0) {
    throw new Error(`${label} must be a non-empty string`);
  }
  return value.trim();
}

function assertIsoTimestamp(value: unknown, label: string): string {
  const raw = assertNonEmptyString(value, label);
  if (!ISO_UTC_RE.test(raw) || Number.isNaN(Date.parse(raw))) {
    throw new Error(`${label} must be a valid RFC 3339 timestamp: ${raw}`);
  }
  return raw;
}

function assertSemver(value: unknown, label: string): string {
  const raw = assertNonEmptyString(value, label);
  if (!GENERAL_SEMVER_RE.test(raw)) {
    throw new Error(`${label} must be a valid SemVer string: ${raw}`);
  }
  return raw;
}

function formatUtcRfc3339(epochMs: number): string {
  return new Date(epochMs).toISOString().replace(/\.\d{3}Z$/, "Z");
}

function isMacosTarget(target: DesktopTargetName): boolean {
  return target === "macos-arm64" || target === "macos-x86_64";
}

export function macosBundleVersion(version: string): string {
  const match = SEMVER_RE.exec(version.trim());
  if (!match) {
    throw new Error(`Invalid macOS release version for CFBundleVersion: ${version}`);
  }
  const major = Number(match[1]);
  const minor = Number(match[2]);
  const patch = Number(match[3]);
  const kind = match[4];
  const preNumRaw = match[5];

  if (!Number.isSafeInteger(major) || major < 0 || minor > 999 || patch > 99) {
    throw new Error(`Version components out of CFBundleVersion range: ${version}`);
  }

  let offset = 900;
  if (kind !== undefined) {
    const preNum = Number(preNumRaw);
    if (!Number.isSafeInteger(preNum) || preNum < 1) {
      throw new Error(`Invalid prerelease ordinal in version: ${version}`);
    }
    if (kind === "canary") {
      if (preNum > 499) {
        throw new Error(`Canary ordinal exceeds 499 in version: ${version}`);
      }
      offset = preNum;
    } else if (kind === "beta") {
      if (preNum > 199) {
        throw new Error(`Beta ordinal exceeds 199 in version: ${version}`);
      }
      offset = 500 + preNum;
    } else if (kind === "rc") {
      if (preNum > 199) {
        throw new Error(`RC ordinal exceeds 199 in version: ${version}`);
      }
      offset = 700 + preNum;
    }
  }

  const numeric =
    major * 100_000_000 + minor * 100_000 + patch * 1_000 + offset;
  if (!Number.isSafeInteger(numeric) || numeric < 1) {
    throw new Error(`Computed invalid CFBundleVersion for ${version}`);
  }
  return String(numeric);
}

function validateDeprecationRule(
  value: unknown,
  label: string,
): UpdateDeprecationRuleV2 {
  if (!isObjectRecord(value)) {
    throw new Error(`${label} must be an object`);
  }
  const range = assertNonEmptyString(value.range, `${label}.range`);
  const sunsetAt = assertIsoTimestamp(value.sunsetAt, `${label}.sunsetAt`);
  const reason = assertNonEmptyString(value.reason, `${label}.reason`);
  const out: UpdateDeprecationRuleV2 = { range, sunsetAt, reason };
  if (value.advisoryUrl !== undefined && value.advisoryUrl !== null) {
    out.advisoryUrl = assertNonEmptyString(
      value.advisoryUrl,
      `${label}.advisoryUrl`,
    );
  }
  return out;
}

function validateRevocationRule(
  value: unknown,
  label: string,
): UpdateRevocationRuleV2 {
  if (!isObjectRecord(value)) {
    throw new Error(`${label} must be an object`);
  }
  const version = assertSemver(value.version, `${label}.version`);
  const severity = assertNonEmptyString(value.severity, `${label}.severity`);
  const reason = assertNonEmptyString(value.reason, `${label}.reason`);
  const blockSync = Boolean(value.blockSync);
  const out: UpdateRevocationRuleV2 = { version, severity, reason, blockSync };
  if (value.cve !== undefined && value.cve !== null) {
    out.cve = assertNonEmptyString(value.cve, `${label}.cve`);
  }
  if (value.advisoryUrl !== undefined && value.advisoryUrl !== null) {
    out.advisoryUrl = assertNonEmptyString(
      value.advisoryUrl,
      `${label}.advisoryUrl`,
    );
  }
  return out;
}

function validateChannelConfig(
  value: unknown,
  channel: ReleaseChannel,
): UpdateChannelPolicyConfig {
  const prefix = `channels.${channel}`;
  if (!isObjectRecord(value)) {
    throw new Error(`${prefix} must be an object`);
  }
  const sequence = assertPositiveInteger(value.sequence, `${prefix}.sequence`);
  const expiresInDays = assertPositiveInteger(
    value.expiresInDays,
    `${prefix}.expiresInDays`,
  );
  const minimumSupportedVersion =
    value.minimumSupportedVersion === null ||
    value.minimumSupportedVersion === undefined
      ? null
      : assertSemver(
          value.minimumSupportedVersion,
          `${prefix}.minimumSupportedVersion`,
        );
  const recommendedVersion =
    value.recommendedVersion === null || value.recommendedVersion === undefined
      ? null
      : assertSemver(value.recommendedVersion, `${prefix}.recommendedVersion`);

  if (!Array.isArray(value.deprecatedRanges)) {
    throw new Error(`${prefix}.deprecatedRanges must be an array`);
  }
  const deprecatedRanges = value.deprecatedRanges.map((rule, index) =>
    validateDeprecationRule(rule, `${prefix}.deprecatedRanges[${index}]`),
  );

  if (!Array.isArray(value.revokedVersions)) {
    throw new Error(`${prefix}.revokedVersions must be an array`);
  }
  const revokedVersions = value.revokedVersions.map((rule, index) =>
    validateRevocationRule(rule, `${prefix}.revokedVersions[${index}]`),
  );

  let rollout: UpdateRolloutPolicyV2 | null = null;
  if (value.rollout !== null && value.rollout !== undefined) {
    if (!isObjectRecord(value.rollout)) {
      throw new Error(`${prefix}.rollout must be an object or null`);
    }
    const percentage = value.rollout.percentage;
    if (
      typeof percentage !== "number" ||
      !Number.isInteger(percentage) ||
      percentage < 0 ||
      percentage > 100
    ) {
      throw new Error(`${prefix}.rollout.percentage must be integer 0..=100`);
    }
    const seed = assertNonEmptyString(value.rollout.seed, `${prefix}.rollout.seed`);
    rollout = { percentage, seed };
  }

  const config: UpdateChannelPolicyConfig = {
    sequence,
    expiresInDays,
    minimumSupportedVersion,
    recommendedVersion,
    deprecatedRanges,
    revokedVersions,
    rollout,
  };
  if (value.publishedAt !== undefined && value.publishedAt !== null) {
    config.publishedAt = assertIsoTimestamp(
      value.publishedAt,
      `${prefix}.publishedAt`,
    );
  }
  return config;
}

export function validateUpdatePolicyConfig(value: unknown): UpdatePolicyConfig {
  if (!isObjectRecord(value)) {
    throw new Error("Update policy config must be an object");
  }
  if (value.schemaVersion !== 2) {
    throw new Error(
      `Unsupported update policy schemaVersion: ${String(value.schemaVersion)}`,
    );
  }
  const storageFormatVersion = assertPositiveInteger(
    value.storageFormatVersion,
    "storageFormatVersion",
  );
  const minReaderStorageFormatVersion = assertPositiveInteger(
    value.minReaderStorageFormatVersion,
    "minReaderStorageFormatVersion",
  );
  if (minReaderStorageFormatVersion > storageFormatVersion) {
    throw new Error(
      "minReaderStorageFormatVersion must not exceed storageFormatVersion",
    );
  }
  const protocolVersion = assertPositiveInteger(
    value.protocolVersion,
    "protocolVersion",
  );
  const defaultMacosMinimumOsVersion = assertNonEmptyString(
    value.defaultMacosMinimumOsVersion,
    "defaultMacosMinimumOsVersion",
  );
  const defaultPublishedAt = assertIsoTimestamp(
    value.defaultPublishedAt,
    "defaultPublishedAt",
  );

  if (!isObjectRecord(value.channels)) {
    throw new Error("channels must be an object");
  }

  return {
    schemaVersion: 2,
    storageFormatVersion,
    minReaderStorageFormatVersion,
    protocolVersion,
    defaultMacosMinimumOsVersion,
    defaultPublishedAt,
    channels: {
      stable: validateChannelConfig(value.channels.stable, "stable"),
      canary: validateChannelConfig(value.channels.canary, "canary"),
    },
  };
}

export const currentUpdatePolicy = validateUpdatePolicyConfig(rawUpdatePolicy);

function buildLifecyclePolicy(
  channelConfig: UpdateChannelPolicyConfig,
): UpdateLifecyclePolicyV2 {
  const policy: UpdateLifecyclePolicyV2 = {
    deprecatedRanges: channelConfig.deprecatedRanges,
    revokedVersions: channelConfig.revokedVersions,
  };
  if (channelConfig.minimumSupportedVersion !== null) {
    policy.minimumSupportedVersion = channelConfig.minimumSupportedVersion;
  }
  if (channelConfig.recommendedVersion !== null) {
    policy.recommendedVersion = channelConfig.recommendedVersion;
  }
  if (channelConfig.rollout !== null) {
    policy.rollout = channelConfig.rollout;
  }
  return policy;
}

export function buildUpdateFeedV2(
  channel: ReleaseChannel,
  releases: readonly ReleaseManifest[] = allReleases,
  policyConfig: UpdatePolicyConfig = currentUpdatePolicy,
  resolveReleasePageUrl: (version: string) => string = (version) =>
    `https://chaft.ai/releases/${version}/`,
): UpdateFeedV2 {
  const channelConfig = policyConfig.channels[channel];
  const v1 = buildUpdateFeed(channel, releases, resolveReleasePageUrl);
  const publishedAt =
    channelConfig.publishedAt ?? v1.generatedAt ?? policyConfig.defaultPublishedAt;
  const publishedMs = Date.parse(publishedAt);
  const expiresAt = formatUtcRfc3339(
    publishedMs + channelConfig.expiresInDays * 86_400_000,
  );

  const targets: Partial<Record<DesktopTargetName, UpdateFeedTargetV2>> = {};
  for (const [targetKey, entry] of Object.entries(v1.targets) as [
    DesktopTargetName,
    NonNullable<(typeof v1.targets)[DesktopTargetName]>,
  ][]) {
    if (!entry) {
      continue;
    }
    const targetV2: UpdateFeedTargetV2 = {
      version: entry.version,
      tag: entry.tag,
      publishedAt: entry.publishedAt,
      signingStatus: entry.signingStatus,
      filename: entry.filename,
      downloadUrl: entry.downloadUrl,
      releasePageUrl: entry.releasePageUrl,
      sha256: entry.sha256,
      sizeBytes: entry.sizeBytes,
      storageFormatVersion:
        policyConfig.storageFormatVersion ?? CURRENT_STORAGE_FORMAT_VERSION,
      minReaderStorageFormatVersion: policyConfig.minReaderStorageFormatVersion,
      protocolVersion: policyConfig.protocolVersion,
    };
    if (isMacosTarget(targetKey)) {
      targetV2.bundleVersion = macosBundleVersion(entry.version);
      targetV2.minimumOsVersion = policyConfig.defaultMacosMinimumOsVersion;
    }
    targets[targetKey] = targetV2;
  }

  return {
    schemaVersion: 2,
    feedType: UPDATE_FEED_V2_TYPE,
    channel,
    sequence: channelConfig.sequence,
    publishedAt,
    expiresAt,
    storageFormatVersion: policyConfig.storageFormatVersion,
    protocolVersion: policyConfig.protocolVersion,
    policy: buildLifecyclePolicy(channelConfig),
    targets,
  };
}

function decodeBase64Json(rawBase64: string, label: string): unknown {
  const bytes = Buffer.from(rawBase64, "base64");
  if (bytes.length === 0) {
    throw new Error(`${label} decoded to empty payload`);
  }
  return JSON.parse(bytes.toString("utf8")) as unknown;
}

function validateFeedPayload(value: unknown, channel: ReleaseChannel): UpdateFeedV2 {
  if (!isObjectRecord(value)) {
    throw new Error("Signed update feed payload must be an object");
  }
  if (value.schemaVersion !== 2) {
    throw new Error(
      `Signed update feed payload schemaVersion must equal 2, got ${String(value.schemaVersion)}`,
    );
  }
  if (value.feedType !== UPDATE_FEED_V2_TYPE) {
    throw new Error(
      `Signed update feed payload feedType must equal ${UPDATE_FEED_V2_TYPE}`,
    );
  }
  if (value.channel !== channel) {
    throw new Error(
      `Signed update feed payload channel ${String(value.channel)} does not match ${channel}`,
    );
  }
  if (!isObjectRecord(value.targets)) {
    throw new Error("Signed update feed payload targets must be an object");
  }
  assertPositiveInteger(value.sequence, "signedFeed.sequence");
  assertIsoTimestamp(value.publishedAt, "signedFeed.publishedAt");
  assertIsoTimestamp(value.expiresAt, "signedFeed.expiresAt");
  return value as unknown as UpdateFeedV2;
}

export function resolveSignedEnvelopeV2(
  channel: ReleaseChannel,
  signedFeedMap: Record<string, unknown> = rawSignedFeeds,
): { envelope: SignedUpdateFeedEnvelopeV2; feed: UpdateFeedV2 } | null {
  const key = `./signed-feeds/${channel}.v2.json`;
  const raw = signedFeedMap[key];
  if (raw === undefined) {
    return null;
  }
  if (!isObjectRecord(raw)) {
    throw new Error(`${key} must be a JSON object`);
  }
  if (raw.envelopeVersion !== 2) {
    throw new Error(`${key} envelopeVersion must equal 2`);
  }
  if (raw.kind !== SIGNED_UPDATE_FEED_KIND) {
    throw new Error(`${key} kind must equal ${SIGNED_UPDATE_FEED_KIND}`);
  }
  const payloadBase64 = assertNonEmptyString(
    raw.payloadBase64,
    `${key}.payloadBase64`,
  );
  assertNonEmptyString(raw.keyId, `${key}.keyId`);
  assertNonEmptyString(raw.signatureBase64, `${key}.signatureBase64`);
  if (!isObjectRecord(raw.delegation)) {
    throw new Error(`${key}.delegation must be an object`);
  }
  assertNonEmptyString(raw.delegation.payloadBase64, `${key}.delegation.payloadBase64`);
  if (!Array.isArray(raw.delegation.signatures) || raw.delegation.signatures.length === 0) {
    throw new Error(`${key}.delegation.signatures must be a non-empty array`);
  }
  const feed = validateFeedPayload(
    decodeBase64Json(payloadBase64, `${key}.payloadBase64`),
    channel,
  );
  return {
    envelope: raw as unknown as SignedUpdateFeedEnvelopeV2,
    feed,
  };
}

export function resolvePublishedFeedV2(
  channel: ReleaseChannel,
  releases: readonly ReleaseManifest[] = allReleases,
  policyConfig: UpdatePolicyConfig = currentUpdatePolicy,
  resolveReleasePageUrl: (version: string) => string = (version) =>
    `https://chaft.ai/releases/${version}/`,
  signedFeedMap: Record<string, unknown> = rawSignedFeeds,
): PublishedUpdateFeedResultV2 {
  const signed = resolveSignedEnvelopeV2(channel, signedFeedMap);
  if (signed !== null) {
    return {
      signed: true,
      document: signed.envelope,
      feed: signed.feed,
    };
  }
  const unsigned = buildUpdateFeedV2(
    channel,
    releases,
    policyConfig,
    resolveReleasePageUrl,
  );
  return {
    signed: false,
    document: unsigned,
    feed: unsigned,
  };
}

export function buildUpdateIndexV2(
  baseUrl: URL,
  resolveFeedPath: (channel: ReleaseChannel) => string,
  releases: readonly ReleaseManifest[] = allReleases,
  policyConfig: UpdatePolicyConfig = currentUpdatePolicy,
  resolveReleasePageUrl: (version: string) => string = (version) =>
    `https://chaft.ai/releases/${version}/`,
  signedFeedMap: Record<string, unknown> = rawSignedFeeds,
): UpdateIndexV2 {
  const canary = resolvePublishedFeedV2(
    "canary",
    releases,
    policyConfig,
    resolveReleasePageUrl,
    signedFeedMap,
  );
  const stable = resolvePublishedFeedV2(
    "stable",
    releases,
    policyConfig,
    resolveReleasePageUrl,
    signedFeedMap,
  );
  return {
    schemaVersion: 2,
    storageFormatVersion: policyConfig.storageFormatVersion,
    protocolVersion: policyConfig.protocolVersion,
    channels: {
      canary: {
        feedUrl: new URL(resolveFeedPath("canary"), baseUrl).href,
        signed: canary.signed,
        sequence: canary.feed.sequence,
        publishedAt: canary.feed.publishedAt,
        expiresAt: canary.feed.expiresAt,
        targets: Object.keys(canary.feed.targets),
      },
      stable: {
        feedUrl: new URL(resolveFeedPath("stable"), baseUrl).href,
        signed: stable.signed,
        sequence: stable.feed.sequence,
        publishedAt: stable.feed.publishedAt,
        expiresAt: stable.feed.expiresAt,
        targets: Object.keys(stable.feed.targets),
      },
    },
  };
}
