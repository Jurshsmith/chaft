import { allReleases, buildUpdateFeed } from "../../../../data/releases";
import { sitePath } from "../../../../lib/site-path";

export const prerender = true;

export function GET({ site }: { site: URL | undefined }) {
  const base = site ?? new URL("https://chaft.ai");
  const feed = buildUpdateFeed("stable", allReleases, (version) =>
    new URL(sitePath(`/releases/${version}/`), base).href,
  );
  return new Response(`${JSON.stringify(feed, null, 2)}\n`, {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
    },
  });
}
