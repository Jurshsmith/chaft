import {
  allReleases,
  buildUpdateFeed,
  CURRENT_STORAGE_FORMAT_VERSION,
} from "../../../../data/releases";
import { sitePath } from "../../../../lib/site-path";

export const prerender = true;

export function GET({ site }: { site: URL | undefined }) {
  const base = site ?? new URL("https://chaft.ai");
  const resolvePage = (version: string) =>
    new URL(sitePath(`/releases/${version}/`), base).href;
  const canary = buildUpdateFeed("canary", allReleases, resolvePage);
  const stable = buildUpdateFeed("stable", allReleases, resolvePage);
  const payload = {
    schemaVersion: 1,
    storageFormatVersion: CURRENT_STORAGE_FORMAT_VERSION,
    channels: {
      canary: {
        feedUrl: new URL(sitePath("/releases/updates/v1/canary.json"), base)
          .href,
        generatedAt: canary.generatedAt,
        targets: Object.keys(canary.targets),
      },
      stable: {
        feedUrl: new URL(sitePath("/releases/updates/v1/stable.json"), base)
          .href,
        generatedAt: stable.generatedAt,
        targets: Object.keys(stable.targets),
      },
    },
  };
  return new Response(`${JSON.stringify(payload, null, 2)}\n`, {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
    },
  });
}
