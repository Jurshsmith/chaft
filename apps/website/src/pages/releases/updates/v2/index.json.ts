import { allReleases } from "../../../../data/releases";
import {
  buildUpdateIndexV2,
  currentUpdatePolicy,
} from "../../../../data/update-feed-v2";
import { sitePath } from "../../../../lib/site-path";

export const prerender = true;

export function GET({ site }: { site: URL | undefined }) {
  const base = site ?? new URL("https://chaft.ai");
  const index = buildUpdateIndexV2(
    base,
    (channel) => sitePath(`/releases/updates/v2/${channel}.json`),
    allReleases,
    currentUpdatePolicy,
    (version) => new URL(sitePath(`/releases/${version}/`), base).href,
  );
  return new Response(`${JSON.stringify(index, null, 2)}\n`, {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
    },
  });
}
