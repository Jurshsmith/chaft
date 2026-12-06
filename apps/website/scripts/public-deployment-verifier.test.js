import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";

import { describe, expect, it } from "vitest";

import { productionRobotsText } from "../src/lib/preview-contract.mjs";
import { verifyPublicDeployment } from "./public-deployment-verifier.mjs";

const commit = "04cf7c01900335545d55ed8878cdc37dea1d6e88";
const origin = "https://chaft.ai";
const repository = "Jurshsmith/chaft";
const version = "0.1.0-canary.1";
const tag = `v${version}`;
const auditDisclosureNote =
  "Independent security audit is not yet complete.";
const commonHeaders = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Permissions-Policy": "camera=(), geolocation=(), microphone=(), payment=(), usb=()",
  "Referrer-Policy": "strict-origin-when-cross-origin",
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "DENY",
};

function response(body, { headers = {}, status = 200 } = {}) {
  return new Response(body, {
    status,
    headers: { ...commonHeaders, ...headers },
  });
}

function html(pathname, { asset = false, warnings = false, displayTag = tag } = {}) {
  return `<!doctype html><html><head><link rel="canonical" href="${origin}${pathname}"></head>
    <body>
      ${pathname === "/" ? '<section class="hero" data-chaft-hero="baseline"></section>' : ""}
      ${asset ? '<script src="/_astro/site.hash.js"></script>' : ""}
      ${warnings ? `<strong>Early release.</strong><p>${auditDisclosureNote}</p>` : ""}
      <span>${displayTag}</span>
    </body></html>`;
}

function digest(payload) {
  return createHash("sha256").update(payload).digest("hex");
}

function trackedFile(payloads, filename, contents, fileTag = tag) {
  const payload = new TextEncoder().encode(contents);
  const url = `https://github.com/${repository}/releases/download/${fileTag}/${filename}`;
  payloads.set(url, payload);
  return {
    filename,
    url,
    sizeBytes: payload.byteLength,
    sha256: digest(payload),
  };
}

function asset(payloads, { arch, filename, format, os, platformLabel }) {
  const target = `${os}-${arch}`;
  const packageFile = trackedFile(payloads, filename, `package:${target}:${version}`);
  return {
    id: `${target}-${format}`,
    os,
    platformLabel,
    arch,
    format,
    ...packageFile,
    available: true,
    signingStatus: "unsigned-canary",
    evidence: {
      checksums: trackedFile(
        payloads,
        `chaft-desktop-${target}-SHA256SUMS`,
        `checksums:${target}:${packageFile.sha256}`,
      ),
      sbom: trackedFile(
        payloads,
        `chaft-desktop-${target}-sbom.cdx.json`,
        `{"bomFormat":"CycloneDX","target":"${target}"}`,
      ),
      provenance: trackedFile(
        payloads,
        `chaft-desktop-${target}-provenance.json`,
        `{"target":"${target}","tag":"${tag}"}`,
      ),
      signature: null,
      verification: trackedFile(
        payloads,
        `chaft-desktop-${target}-verification.json`,
        `{"target":"${target}","state":"unsigned-canary"}`,
      ),
    },
  };
}

function releaseFixture(mutator) {
  const payloads = new Map();
  const manifest = {
    schemaVersion: 2,
    channel: "canary",
    status: "published",
    version,
    tag,
    publishedAt: "2026-07-26T20:00:00Z",
    commit: "b".repeat(40),
    releaseUrl: `https://github.com/${repository}/releases/tag/${tag}`,
    sourceUrl: `https://github.com/${repository}`,
    releaseEvidence: {
      qtSource: trackedFile(
        payloads,
        "Chaft-Qt-6.8.4-corresponding-source.zip",
        "verified Qt corresponding source",
      ),
      qtSourceChecksums: trackedFile(
        payloads,
        "Chaft-Qt-6.8.4-corresponding-source.zip.sha256",
        "Qt source checksum sidecar",
      ),
      inventory: trackedFile(
        payloads,
        "chaft-desktop-release-inventory.json",
        '{"release":"canary","targets":4}',
      ),
      aggregateChecksums: trackedFile(
        payloads,
        "chaft-desktop-release-SHA256SUMS",
        "aggregate release checksums",
      ),
    },
    assets: [
      asset(payloads, {
        arch: "x86_64",
        filename: `Chaft-${version}-Windows-x86_64.zip`,
        format: "zip",
        os: "windows",
        platformLabel: "Windows",
      }),
      asset(payloads, {
        arch: "x86_64",
        filename: `Chaft-${version}-macOS-x86_64.dmg`,
        format: "dmg",
        os: "macos",
        platformLabel: "macOS Intel",
      }),
      asset(payloads, {
        arch: "arm64",
        filename: `Chaft-${version}-macOS-arm64.dmg`,
        format: "dmg",
        os: "macos",
        platformLabel: "macOS Apple Silicon",
      }),
      asset(payloads, {
        arch: "x86_64",
        filename: `Chaft-${version}-Linux-x86_64.AppImage`,
        format: "appimage",
        os: "linux",
        platformLabel: "Linux",
      }),
    ],
  };
  mutator?.(manifest, payloads);

  const fileRequests = new Map();
  const fetchImpl = async (input, options = {}) => {
    const url = new URL(input);
    const payload = payloads.get(url.href);
    if (payload) {
      fileRequests.set(url.href, {
        count: (fileRequests.get(url.href)?.count ?? 0) + 1,
        redirect: options.redirect,
      });
      const midpoint = Math.max(1, Math.floor(payload.byteLength / 2));
      return response(
        new ReadableStream({
          start(controller) {
            controller.enqueue(payload.subarray(0, midpoint));
            controller.enqueue(payload.subarray(midpoint));
            controller.close();
          },
        }),
      );
    }

    const { pathname } = url;
    if (pathname === "/.well-known/chaft-deployment.json") {
      return response(
        JSON.stringify({
          schemaVersion: 1,
          artifactKind: "chaft-website",
          sourceRepository: repository,
          sourceCommit: commit,
          siteUrl: origin,
        }),
        { headers: { "Cache-Control": "no-store" } },
      );
    }
    if (pathname === "/") return response(html("/", { asset: true }));
    if (pathname === "/download/") {
      return response(html("/download/"));
    }
    if (pathname === "/security/") return response(html("/security/"));
    if (pathname === "/releases/") {
      return response(html("/releases/", { warnings: true }));
    }
    if (pathname === `/releases/${version}/`) {
      return response(html(`/releases/${version}/`, { warnings: true }));
    }
    if (pathname === "/definitely-not-a-page-chaft-verification") {
      return response(html(pathname), { status: 404 });
    }
    if (pathname === "/downloads") {
      return response("", { status: 301, headers: { Location: "/download/" } });
    }
    if (pathname === "/source") {
      return response("", {
        status: 302,
        headers: { Location: `https://github.com/${repository}` },
      });
    }
    if (
      pathname === "/releases/current.json" ||
      pathname === `/releases/${manifest.version}.json`
    ) {
      return response(JSON.stringify(manifest), {
        headers: {
          "Cache-Control": "public, max-age=0, must-revalidate",
          "Content-Type": "application/json; charset=utf-8",
        },
      });
    }
    if (pathname === "/releases/updates/v1/index.json") {
      return response(
        JSON.stringify({
          schemaVersion: 1,
          storageFormatVersion: 2,
          channels: {
            canary: {
              feedUrl: `${origin}/releases/updates/v1/canary.json`,
              generatedAt: manifest.channel === "canary" ? manifest.publishedAt : null,
              targets: [],
            },
            stable: {
              feedUrl: `${origin}/releases/updates/v1/stable.json`,
              generatedAt: manifest.channel === "stable" ? manifest.publishedAt : null,
              targets: [],
            },
          },
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    }
    if (pathname === "/releases/updates/v1/canary.json") {
      return response(
        JSON.stringify({
          schemaVersion: 1,
          channel: "canary",
          generatedAt: manifest.channel === "canary" ? manifest.publishedAt : null,
          storageFormatVersion: 2,
          targets: {},
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    }
    if (pathname === "/releases/updates/v1/stable.json") {
      return response(
        JSON.stringify({
          schemaVersion: 1,
          channel: "stable",
          generatedAt: manifest.channel === "stable" ? manifest.publishedAt : null,
          storageFormatVersion: 2,
          targets: {},
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    }
    if (pathname === "/releases/updates/v2/index.json") {
      return response(
        JSON.stringify({
          schemaVersion: 2,
          storageFormatVersion: 2,
          protocolVersion: 1,
          channels: {
            canary: {
              feedUrl: `${origin}/releases/updates/v2/canary.json`,
              signed: false,
              sequence: 1,
              publishedAt: manifest.publishedAt ?? "2026-01-01T00:00:00Z",
              expiresAt: "2026-02-01T00:00:00Z",
              targets: [],
            },
            stable: {
              feedUrl: `${origin}/releases/updates/v2/stable.json`,
              signed: false,
              sequence: 1,
              publishedAt: "2026-01-01T00:00:00Z",
              expiresAt: "2026-01-31T00:00:00Z",
              targets: [],
            },
          },
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    }
    if (pathname === "/releases/updates/v2/canary.json") {
      return response(
        JSON.stringify({
          schemaVersion: 2,
          feedType: "chaft.update-feed.v2",
          channel: "canary",
          sequence: 1,
          publishedAt: manifest.publishedAt ?? "2026-01-01T00:00:00Z",
          expiresAt: "2026-02-01T00:00:00Z",
          storageFormatVersion: 2,
          protocolVersion: 1,
          policy: { deprecatedRanges: [], revokedVersions: [] },
          targets: {},
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    }
    if (pathname === "/releases/updates/v2/stable.json") {
      return response(
        JSON.stringify({
          schemaVersion: 2,
          feedType: "chaft.update-feed.v2",
          channel: "stable",
          sequence: 1,
          publishedAt: "2026-01-01T00:00:00Z",
          expiresAt: "2026-01-31T00:00:00Z",
          storageFormatVersion: 2,
          protocolVersion: 1,
          policy: { deprecatedRanges: [], revokedVersions: [] },
          targets: {},
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    }
    if (pathname === "/robots.txt") {
      return response(productionRobotsText(`${origin}/sitemap-index.xml`), {
        headers: { "Content-Type": "text/plain; charset=utf-8" },
      });
    }
    if (pathname === "/sitemap-index.xml") {
      return response(`<loc>${origin}/sitemap-0.xml</loc>`);
    }
    if (pathname === "/_astro/site.hash.js") {
      return response("export {}", {
        headers: { "Cache-Control": "public, max-age=31536000, immutable" },
      });
    }
    throw new Error(`unexpected request ${url.href}`);
  };

  return {
    fetchImpl,
    fileRequests,
    manifest,
    manifestSha256: digest(JSON.stringify(manifest)),
    payloads,
  };
}

function immutableLegacyReleaseFixture() {
  return releaseFixture((manifest, payloads) => {
    manifest.assets.splice(2, 1);
    manifest.commit = "d021e7d0ea7b143a32ab49529790abc886f0f06c";
    for (const releaseAsset of manifest.assets) {
      const target = `${releaseAsset.os}-${releaseAsset.arch}`;
      for (const evidence of Object.values(releaseAsset.evidence)) {
        if (evidence === null) continue;
        const payload = payloads.get(evidence.url);
        expect(payload).toBeDefined();
        payloads.delete(evidence.url);
        evidence.filename = evidence.filename.replace(
          `chaft-desktop-${target}-`,
          `chaft-desktop-${releaseAsset.os}-`,
        );
        evidence.url =
          `https://github.com/${repository}/releases/download/${tag}/${evidence.filename}`;
        payloads.set(evidence.url, payload);
      }
    }
  });
}

function verificationOptions(fixture, fetchImpl = fixture.fetchImpl) {
  return {
    alternateSiteUrl: "https://www.chaft.ai",
    expectedCommit: commit,
    expectedReleaseManifestSha256: fixture.manifestSha256,
    expectedReleaseStatus: fixture.manifest.status,
    expectedReleaseTag: fixture.manifest.tag,
    expectedReleaseVersion: version,
    fetchImpl,
    repository,
    siteUrl: origin,
  };
}

describe("public deployment verifier", () => {
  it("verifies signed Linux signature and public key alongside unsigned native packages", async () => {
    const fixture = releaseFixture((manifest, payloads) => {
      const linux = manifest.assets.find((asset) => asset.os === "linux");
      linux.signingStatus = "signed";
      linux.evidence.signature = { ...trackedFile(payloads, `${linux.filename}.asc`, "Linux signature"), format: "asc" };
      manifest.releaseEvidence.linuxSigningKey = trackedFile(payloads, "chaft-linux-release-signing-key.gpg", "public key");
    });
    const report = await verifyPublicDeployment(verificationOptions(fixture));
    expect(report.releaseFilesVerified).toBe(26);
    expect(report.releaseFilesVerified).toBe(fixture.payloads.size);
  });

  it("proves the complete canary production HTTP and release-file contract", async () => {
    const fixture = releaseFixture();
    const report = await verifyPublicDeployment(
      verificationOptions(fixture),
    );

    expect(report.result).toBe("passed");
    expect(report.expectedReleaseTag).toBe(tag);
    expect(report.expectedReleaseVersion).toBe(version);
    expect(report.releaseFilesVerified).toBe(24);
    expect(report.releaseFilesVerified).toBe(fixture.payloads.size);
    expect(report.checks.map((check) => check.name)).toEqual(
      expect.arrayContaining([
        "deployment-marker",
        "home",
        "download",
        "security",
        "releases",
        "release-version",
        "not-found",
        "downloads-redirect",
        "source-redirect",
        "current-release",
        "version-release",
        "update-feed-index",
        "update-feed-canary",
        "update-feed-stable",
        "robots",
        "sitemap",
        "hashed-asset",
        "alternate-home",
      ]),
    );
    expect(
      report.checks.filter((check) => check.name.startsWith("release-file:")),
    ).toHaveLength(fixture.payloads.size);
    expect([...fixture.fileRequests.values()]).toEqual(
      [...fixture.payloads].map(() => ({ count: 1, redirect: "follow" })),
    );
  });

  it("rejects a Preview hero on the production origin", async () => {
    const fixture = releaseFixture();
    const fetchImpl = async (input, options) => {
      const result = await fixture.fetchImpl(input, options);
      const url = new URL(input);
      if (url.origin !== origin || url.pathname !== "/") return result;
      return new Response(
        (await result.text()).replace(
          'data-chaft-hero="baseline"',
          'data-chaft-hero="hero-1"',
        ),
        {
          status: result.status,
          headers: result.headers,
        },
      );
    };

    await expect(
      verifyPublicDeployment(verificationOptions(fixture, fetchImpl)),
    ).rejects.toThrow(/production home must render the baseline hero/);
  });

  it("rejects zone-level managed robots content prepended at the edge", async () => {
    const fixture = releaseFixture();
    const fetchImpl = async (input, options) => {
      const result = await fixture.fetchImpl(input, options);
      const url = new URL(input);
      if (url.origin !== origin || url.pathname !== "/robots.txt") return result;
      return response(
        `# BEGIN Cloudflare Managed content\nUser-agent: *\nAllow: /\n# END Cloudflare Managed Content\n\n${await result.text()}`,
        { headers: { "Content-Type": "text/plain; charset=utf-8" } },
      );
    };

    await expect(
      verifyPublicDeployment(verificationOptions(fixture, fetchImpl)),
    ).rejects.toThrow(/exact source-controlled production policy/);
  });

  it("accepts the exact immutable legacy three-target canary set", async () => {
    const fixture = immutableLegacyReleaseFixture();

    const report = await verifyPublicDeployment(verificationOptions(fixture));

    expect(report.result).toBe("passed");
    expect(report.releaseFilesVerified).toBe(19);
  });

  it("accepts macos-all and macos-arm64 notarized canary releases", async () => {
    const macosAllFixture = releaseFixture((manifest) => {
      manifest.assets = manifest.assets
        .filter((asset) => asset.os === "macos")
        .map((asset) => ({ ...asset, signingStatus: "notarized" }));
    });
    const macosAllReport = await verifyPublicDeployment(
      verificationOptions(macosAllFixture),
    );
    expect(macosAllReport.result).toBe("passed");
    expect(macosAllReport.releaseFilesVerified).toBe(14);

    const macosArm64Fixture = releaseFixture((manifest) => {
      manifest.assets = manifest.assets
        .filter((asset) => asset.os === "macos" && asset.arch === "arm64")
        .map((asset) => ({ ...asset, signingStatus: "notarized" }));
    });
    const macosArm64Report = await verifyPublicDeployment(
      verificationOptions(macosArm64Fixture),
    );
    expect(macosArm64Report.result).toBe("passed");
    expect(macosArm64Report.releaseFilesVerified).toBe(9);
  });

  it("rejects current target-qualified evidence masquerading as legacy", async () => {
    const fixture = releaseFixture((manifest) => {
      manifest.assets.splice(2, 1);
    });

    await expect(
      verifyPublicDeployment(verificationOptions(fixture)),
    ).rejects.toThrow(/exact immutable published legacy release/);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("rejects a three-target release with a forged legacy revision", async () => {
    const fixture = immutableLegacyReleaseFixture();
    fixture.manifest.commit = "b".repeat(40);
    fixture.manifestSha256 = digest(JSON.stringify(fixture.manifest));

    await expect(
      verifyPublicDeployment(verificationOptions(fixture)),
    ).rejects.toThrow(/exact immutable published legacy release/);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("rejects a duplicated target in place of one canonical target", async () => {
    const fixture = releaseFixture((manifest) => {
      manifest.assets[2] = structuredClone(manifest.assets[1]);
    });

    await expect(
      verifyPublicDeployment(verificationOptions(fixture)),
    ).rejects.toThrow(/target macos-x86_64 is duplicated/);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("rejects a partial current target set that is not the legacy set", async () => {
    const fixture = releaseFixture((manifest) => {
      manifest.assets.pop();
    });

    await expect(
      verifyPublicDeployment(verificationOptions(fixture)),
    ).rejects.toThrow(/legacy three-target set or the current four-target set/);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("verifies the exact coming-soon manifest without pretending downloads exist", async () => {
    const fixture = releaseFixture((manifest) => {
      manifest.status = "coming-soon";
      manifest.tag = null;
      manifest.publishedAt = null;
      manifest.commit = null;
      manifest.releaseUrl = `https://github.com/${repository}/releases`;
      manifest.releaseEvidence = null;
      manifest.assets = manifest.assets.map((releaseAsset) => ({
        ...releaseAsset,
        filename: null,
        url: `https://github.com/${repository}/releases`,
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
      }));
    });
    fixture.payloads.clear();

    const report = await verifyPublicDeployment(verificationOptions(fixture));

    expect(report.result).toBe("passed");
    expect(report.expectedReleaseStatus).toBe("coming-soon");
    expect(report.expectedReleaseTag).toBeNull();
    expect(report.releaseFilesVerified).toBe(0);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("rejects a marker from a different commit", async () => {
    const fixture = releaseFixture();
    const fetchImpl = async (input, options) => {
      const value = await fixture.fetchImpl(input, options);
      if (new URL(input).pathname !== "/.well-known/chaft-deployment.json") {
        return value;
      }
      const marker = await value.json();
      marker.sourceCommit = "a".repeat(40);
      return response(JSON.stringify(marker), {
        headers: { "Cache-Control": "no-store" },
      });
    };

    await expect(
      verifyPublicDeployment(verificationOptions(fixture, fetchImpl)),
    ).rejects.toThrow(/commit/);
  });

  it("rejects version JSON that differs from the current release JSON", async () => {
    const fixture = releaseFixture();
    const fetchImpl = async (input, options) => {
      if (new URL(input).pathname !== `/releases/${version}.json`) {
        return fixture.fetchImpl(input, options);
      }
      return response(
        JSON.stringify({
          ...fixture.manifest,
          publishedAt: "2026-07-26T21:00:00Z",
        }),
        {
          headers: {
            "Cache-Control": "public, max-age=0, must-revalidate",
            "Content-Type": "application/json; charset=utf-8",
          },
        },
      );
    };

    await expect(
      verifyPublicDeployment(verificationOptions(fixture, fetchImpl)),
    ).rejects.toThrow(/current and version release JSON must be identical/);
  });

  it("rejects a release JSON body that differs from the deployed artifact", async () => {
    const fixture = releaseFixture();
    await expect(
      verifyPublicDeployment({
        ...verificationOptions(fixture),
        expectedReleaseManifestSha256: "0".repeat(64),
      }),
    ).rejects.toThrow(/deployment artifact SHA-256/);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("rejects a release archive surface without the audit status disclosure", async () => {
    const fixture = releaseFixture();
    const fetchImpl = async (input, options) => {
      if (new URL(input).pathname !== "/releases/") {
        return fixture.fetchImpl(input, options);
      }
      return response(html("/releases/"));
    };

    await expect(
      verifyPublicDeployment(verificationOptions(fixture, fetchImpl)),
    ).rejects.toThrow(/early release status|audit status disclosure/);
  });

  it.each([
    [
      "size",
      (manifest) => {
        manifest.assets[0].sizeBytes -= 1;
      },
      /exceeds manifest size|size .* does not match manifest size/,
    ],
    [
      "SHA-256",
      (manifest) => {
        manifest.assets[0].sha256 = "0".repeat(64);
      },
      /SHA-256 .* does not match manifest/,
    ],
  ])(
    "rejects a release package with the wrong manifest %s",
    async (_, mutator, error) => {
      const fixture = releaseFixture(mutator);
      await expect(
        verifyPublicDeployment(verificationOptions(fixture)),
      ).rejects.toThrow(error);
    },
  );

  it("requires the caller to bind verification to one exact canary tag", async () => {
    const fixture = releaseFixture();
    await expect(
      verifyPublicDeployment({
        ...verificationOptions(fixture),
        expectedReleaseTag: "v0.1.0-canary.2",
      }),
    ).rejects.toThrow(/must equal/);
    expect(fixture.fileRequests.size).toBe(0);
  });

  it("plumbs release tag and version through the CLI", () => {
    const result = spawnSync(
      process.execPath,
      [
        "scripts/verify-public-deployment.mjs",
        "--site-url",
        origin,
        "--repository",
        repository,
        "--commit",
        commit,
        "--release-version",
        version,
        "--release-status",
        "published",
        "--release-manifest-sha256",
        "a".repeat(64),
        "--release-tag",
        "v0.1.0-canary.2",
        "--attempts",
        "1",
      ],
      { encoding: "utf8" },
    );
    expect(result.status).toBe(1);
    expect(result.stderr).toContain(`expected release tag must equal v${version}`);
  });

  it("verifies published stable releases without canary warnings and with checksummed or signed Linux", async () => {
    const stableVersion = "1.0.0";
    const stableTag = `v${stableVersion}`;
    const makeStableFixture = ({ signedLinux = false } = {}) => {
      const payloads = new Map();
      const makeStableAsset = ({ arch, filename, format, os, platformLabel, signingStatus }) => {
        const target = `${os}-${arch}`;
        const pkg = trackedFile(payloads, filename, `stable:${target}:${stableVersion}`, stableTag);
        return {
          id: `${target}-${format}`,
          os,
          platformLabel,
          arch,
          format,
          ...pkg,
          available: true,
          signingStatus,
          evidence: {
            checksums: trackedFile(payloads, `chaft-desktop-${target}-SHA256SUMS`, `sha:${target}`, stableTag),
            sbom: trackedFile(payloads, `chaft-desktop-${target}-sbom.cdx.json`, `{"target":"${target}"}`, stableTag),
            provenance: trackedFile(payloads, `chaft-desktop-${target}-provenance.json`, `{"target":"${target}"}`, stableTag),
            signature:
              os === "linux" && signingStatus === "signed"
                ? {
                    ...trackedFile(payloads, `${filename}.asc`, "linux-sig", stableTag),
                    format: "asc",
                  }
                : null,
            verification:
              signingStatus === "checksummed"
                ? null
                : trackedFile(payloads, `chaft-desktop-${target}-verification.json`, `{"state":"${signingStatus}"}`, stableTag),
          },
        };
      };
      const manifest = {
        schemaVersion: 2,
        channel: "stable",
        status: "published",
        version: stableVersion,
        tag: stableTag,
        publishedAt: "2026-11-01T10:00:00Z",
        commit: "c".repeat(40),
        releaseUrl: `https://github.com/${repository}/releases/tag/${stableTag}`,
        sourceUrl: `https://github.com/${repository}`,
        releaseEvidence: null,
        assets: [
          makeStableAsset({
            arch: "x86_64",
            filename: `Chaft-${stableVersion}-Windows-x86_64.zip`,
            format: "zip",
            os: "windows",
            platformLabel: "Windows",
            signingStatus: "signed",
          }),
          makeStableAsset({
            arch: "x86_64",
            filename: `Chaft-${stableVersion}-macOS-x86_64.dmg`,
            format: "dmg",
            os: "macos",
            platformLabel: "macOS Intel",
            signingStatus: "notarized",
          }),
          makeStableAsset({
            arch: "arm64",
            filename: `Chaft-${stableVersion}-macOS-arm64.dmg`,
            format: "dmg",
            os: "macos",
            platformLabel: "macOS Apple Silicon",
            signingStatus: "notarized",
          }),
          makeStableAsset({
            arch: "x86_64",
            filename: `Chaft-${stableVersion}-Linux-x86_64.AppImage`,
            format: "appimage",
            os: "linux",
            platformLabel: "Linux",
            signingStatus: signedLinux ? "signed" : "checksummed",
          }),
        ],
      };

      const baseFixture = releaseFixture();
      const fetchImpl = async (input, options = {}) => {
        const url = new URL(input);
        const payload = payloads.get(url.href);
        if (payload) {
          return response(payload);
        }
        const { pathname } = url;
        if (
          pathname === "/download/" ||
          pathname === "/releases/" ||
          pathname === `/releases/${stableVersion}/`
        ) {
          // Stable pages do NOT include canary warning banners.
          return response(html(pathname, { warnings: false, displayTag: stableTag }));
        }
        if (
          pathname === "/releases/current.json" ||
          pathname === `/releases/${stableVersion}.json`
        ) {
          return response(JSON.stringify(manifest), {
            headers: {
              "Cache-Control": "public, max-age=0, must-revalidate",
              "Content-Type": "application/json; charset=utf-8",
            },
          });
        }
        return baseFixture.fetchImpl(input, options);
      };
      return {
        fetchImpl,
        manifest,
        manifestSha256: digest(JSON.stringify(manifest)),
        payloads,
      };
    };

    const checksummed = makeStableFixture({ signedLinux: false });
    const checksummedReport = await verifyPublicDeployment({
      alternateSiteUrl: "https://www.chaft.ai",
      expectedCommit: commit,
      expectedReleaseManifestSha256: checksummed.manifestSha256,
      expectedReleaseStatus: "published",
      expectedReleaseTag: stableTag,
      expectedReleaseVersion: stableVersion,
      fetchImpl: checksummed.fetchImpl,
      repository,
      siteUrl: origin,
    });
    expect(checksummedReport.result).toBe("passed");
    expect(checksummedReport.releaseFilesVerified).toBe(19);
    expect(checksummedReport.releaseFilesVerified).toBe(checksummed.payloads.size);

    const signed = makeStableFixture({ signedLinux: true });
    const signedReport = await verifyPublicDeployment({
      alternateSiteUrl: "https://www.chaft.ai",
      expectedCommit: commit,
      expectedReleaseManifestSha256: signed.manifestSha256,
      expectedReleaseStatus: "published",
      expectedReleaseTag: stableTag,
      expectedReleaseVersion: stableVersion,
      fetchImpl: signed.fetchImpl,
      repository,
      siteUrl: origin,
    });
    expect(signedReport.result).toBe("passed");
    expect(signedReport.releaseFilesVerified).toBe(21);
    expect(signedReport.releaseFilesVerified).toBe(signed.payloads.size);
  });

  it("rejects live update feed endpoints with stale caching or invalid schemaVersion", async () => {
    const fixture = releaseFixture();
    const badCacheFetch = async (input, options) => {
      if (new URL(input).pathname === "/releases/updates/v1/canary.json") {
        return response(
          JSON.stringify({
            schemaVersion: 1,
            channel: "canary",
            generatedAt: null,
            storageFormatVersion: 2,
            targets: {},
          }),
          {
            headers: {
              "Cache-Control": "public, max-age=3600",
              "Content-Type": "application/json; charset=utf-8",
            },
          },
        );
      }
      return fixture.fetchImpl(input, options);
    };
    await expect(
      verifyPublicDeployment(verificationOptions(fixture, badCacheFetch)),
    ).rejects.toThrow(/update-feed-canary must revalidate/);

    const badSchemaFetch = async (input, options) => {
      if (new URL(input).pathname === "/releases/updates/v1/index.json") {
        return response(
          JSON.stringify({ schemaVersion: 2, channels: {} }),
          {
            headers: {
              "Cache-Control": "public, max-age=0, must-revalidate",
              "Content-Type": "application/json; charset=utf-8",
            },
          },
        );
      }
      return fixture.fetchImpl(input, options);
    };
    await expect(
      verifyPublicDeployment(verificationOptions(fixture, badSchemaFetch)),
    ).rejects.toThrow(/update-feed-index schemaVersion must equal 1/);
  });

  it("verifies signed v2 update feeds and rejects invalid v2 caching or channel mismatch", async () => {
    const fixture = releaseFixture();
    const signedPayload = {
      schemaVersion: 2,
      feedType: "chaft.update-feed.v2",
      channel: "stable",
      sequence: 2,
      publishedAt: "2026-01-01T00:00:00Z",
      expiresAt: "2026-01-31T00:00:00Z",
      storageFormatVersion: 2,
      protocolVersion: 1,
      policy: { deprecatedRanges: [], revokedVersions: [] },
      targets: {},
    };
    const signedFetch = async (input, options) => {
      if (new URL(input).pathname === "/releases/updates/v2/stable.json") {
        return response(
          JSON.stringify({
            envelopeVersion: 2,
            kind: "chaft.signed-update-feed.v2",
            payloadBase64: Buffer.from(JSON.stringify(signedPayload), "utf8").toString("base64"),
            keyId: "0123456789abcdef",
            signatureBase64: "AA==",
            delegation: { payloadBase64: "e30=", signatures: [] },
          }),
          {
            headers: {
              "Cache-Control": "public, max-age=0, must-revalidate",
              "Content-Type": "application/json; charset=utf-8",
            },
          },
        );
      }
      return fixture.fetchImpl(input, options);
    };
    const signedReport = await verifyPublicDeployment(
      verificationOptions(fixture, signedFetch),
    );
    expect(signedReport.result).toBe("passed");

    const badV2CacheFetch = async (input, options) => {
      if (new URL(input).pathname === "/releases/updates/v2/canary.json") {
        return response(
          JSON.stringify({ ...signedPayload, channel: "canary" }),
          {
            headers: {
              "Cache-Control": "public, max-age=3600",
              "Content-Type": "application/json; charset=utf-8",
            },
          },
        );
      }
      return fixture.fetchImpl(input, options);
    };
    await expect(
      verifyPublicDeployment(verificationOptions(fixture, badV2CacheFetch)),
    ).rejects.toThrow(/update-feed-v2-canary must revalidate/);

    const badV2ChannelFetch = async (input, options) => {
      if (new URL(input).pathname === "/releases/updates/v2/stable.json") {
        return response(
          JSON.stringify({ ...signedPayload, channel: "canary" }),
          {
            headers: {
              "Cache-Control": "public, max-age=0, must-revalidate",
              "Content-Type": "application/json; charset=utf-8",
            },
          },
        );
      }
      return fixture.fetchImpl(input, options);
    };
    await expect(
      verifyPublicDeployment(verificationOptions(fixture, badV2ChannelFetch)),
    ).rejects.toThrow(/update-feed-v2-stable channel must equal stable/);
  });
});
