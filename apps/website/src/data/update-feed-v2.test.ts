import { describe, expect, it } from "vitest";

import { allReleases } from "./releases";
import {
  buildUpdateFeedV2,
  buildUpdateIndexV2,
  CURRENT_SYNC_PROTOCOL_VERSION,
  currentUpdatePolicy,
  macosBundleVersion,
  resolvePublishedFeedV2,
  SIGNED_UPDATE_FEED_KIND,
  UPDATE_FEED_V2_TYPE,
  validateUpdatePolicyConfig,
} from "./update-feed-v2";

describe("macosBundleVersion", () => {
  it("computes monotonic CFBundleVersion strings matching the Python release helper", () => {
    expect(macosBundleVersion("0.1.0-canary.7")).toBe("100007");
    expect(macosBundleVersion("0.1.0-beta.1")).toBe("100501");
    expect(macosBundleVersion("0.1.0-rc.2")).toBe("100702");
    expect(macosBundleVersion("0.1.0")).toBe("100900");
    expect(macosBundleVersion("1.2.3")).toBe("100203900");
  });

  it("rejects non-canonical or out-of-range version strings", () => {
    expect(() => macosBundleVersion("invalid")).toThrow(/Invalid macOS release version/);
    expect(() => macosBundleVersion("0.1.0-canary.500")).toThrow(/exceeds 499/);
    expect(() => macosBundleVersion("0.1000.0")).toThrow(/out of CFBundleVersion range/);
  });
});

describe("update-policy v2 config and feed generation", () => {
  it("validates the checked-in update-policy.json config", () => {
    expect(validateUpdatePolicyConfig(currentUpdatePolicy)).toEqual(currentUpdatePolicy);
    expect(() =>
      validateUpdatePolicyConfig({
        ...currentUpdatePolicy,
        channels: {
          ...currentUpdatePolicy.channels,
          stable: { ...currentUpdatePolicy.channels.stable, sequence: 0 },
        },
      }),
    ).toThrow(/sequence must be a positive integer/);
    expect(() =>
      validateUpdatePolicyConfig({
        ...currentUpdatePolicy,
        channels: {
          ...currentUpdatePolicy.channels,
          stable: {
            ...currentUpdatePolicy.channels.stable,
            rollout: { percentage: 101, seed: "v0.1.0" },
          },
        },
      }),
    ).toThrow(/percentage must be integer 0..=100/);
  });

  it("builds deterministic v2 canary and stable feeds with macOS metadata", () => {
    const canary = buildUpdateFeedV2("canary", allReleases, currentUpdatePolicy);
    expect(canary.schemaVersion).toBe(2);
    expect(canary.feedType).toBe(UPDATE_FEED_V2_TYPE);
    expect(canary.channel).toBe("canary");
    expect(canary.protocolVersion).toBe(CURRENT_SYNC_PROTOCOL_VERSION);
    expect(Date.parse(canary.expiresAt)).toBeGreaterThan(Date.parse(canary.publishedAt));

    const macArm = canary.targets["macos-arm64"];
    expect(macArm).toBeDefined();
    expect(macArm?.bundleVersion).toBe(macosBundleVersion(macArm!.version));
    expect(macArm?.minimumOsVersion).toBe("12.0");
    expect(macArm?.minReaderStorageFormatVersion).toBe(1);
    expect(macArm?.protocolVersion).toBe(1);

    const stable = buildUpdateFeedV2("stable", allReleases, currentUpdatePolicy);
    expect(stable.schemaVersion).toBe(2);
    expect(stable.channel).toBe("stable");
    expect(stable.publishedAt).toBe(currentUpdatePolicy.defaultPublishedAt);
    expect(stable.expiresAt).toBe("2026-01-31T00:00:00Z");
  });

  it("passes through checked-in signed envelopes verbatim and builds v2 index metadata", () => {
    const payload = buildUpdateFeedV2("stable", allReleases, currentUpdatePolicy);
    const signedEnvelope = {
      envelopeVersion: 2,
      kind: SIGNED_UPDATE_FEED_KIND,
      payloadBase64: Buffer.from(JSON.stringify(payload), "utf8").toString("base64"),
      keyId: "0123456789abcdef",
      signatureBase64: Buffer.alloc(64, 1).toString("base64"),
      delegation: {
        payloadBase64: Buffer.from("{}", "utf8").toString("base64"),
        signatures: [{ rootKeyId: "fedcba9876543210", signatureBase64: "AA==" }],
      },
    };

    const resolved = resolvePublishedFeedV2(
      "stable",
      allReleases,
      currentUpdatePolicy,
      undefined,
      { "./signed-feeds/stable.v2.json": signedEnvelope },
    );
    expect(resolved.signed).toBe(true);
    expect(resolved.document).toEqual(signedEnvelope);

    const index = buildUpdateIndexV2(
      new URL("https://chaft.ai"),
      (channel) => `/releases/updates/v2/${channel}.json`,
      allReleases,
      currentUpdatePolicy,
      undefined,
      { "./signed-feeds/stable.v2.json": signedEnvelope },
    );
    expect(index.schemaVersion).toBe(2);
    expect(index.channels.stable.signed).toBe(true);
    expect(index.channels.canary.signed).toBe(false);
    expect(index.channels.canary.feedUrl).toBe(
      "https://chaft.ai/releases/updates/v2/canary.json",
    );

    expect(() =>
      resolvePublishedFeedV2("canary", allReleases, currentUpdatePolicy, undefined, {
        "./signed-feeds/canary.v2.json": {
          ...signedEnvelope,
        },
      }),
    ).toThrow(/does not match canary/);
  });
});
