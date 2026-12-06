import { allReleases } from "../../../../data/releases";
import {
  currentUpdatePolicy,
  resolvePublishedFeedV2,
} from "../../../../data/update-feed-v2";
import { sitePath } from "../../../../lib/site-path";

export const prerender = true;

export function GET({ site }: { site: URL | undefined }) {
  const base = site ?? new URL("https://chaft.ai");
  const resolved = resolvePublishedFeedV2(
    "canary",
    allReleases,
    currentUpdatePolicy,
    (version) => new URL(sitePath(`/releases/${version}/`), base).href,
  );
  return new Response(`${JSON.stringify(resolved.document, null, 2)}\n`, {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
    },
  });
}
