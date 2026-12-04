import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { createReportHandler } from "../api/report.ts";
import { reportProjects } from "../src/lib/report-projects.ts";

const origin = "https://report.bruhs.dev";
const env = {
  REPORT_CONVEX_SITE_URL: "https://testing.convex.site",
  REPORT_INTAKE_SECRET: "local-test-secret-long-enough-for-intake",
};

function post(fields: Record<string, string> = {}, requestOrigin = origin) {
  return new Request(`${origin}/api/report`, {
    method: "POST",
    headers: { Origin: requestOrigin, "Content-Type": "application/json" },
    body: JSON.stringify({ project: "bruhs-ai", website: "", ...fields }),
  });
}

describe("bug report intake", () => {
  it("renders each registered project under the reporting rewrite with CSP-safe assets", () => {
    for (const slug of reportProjects.keys()) {
      const html = readFileSync(new URL(`../dist/reports/${slug}.html`, import.meta.url), "utf8");
      assert.match(html, new RegExp(`data-project="${slug}"`));
      assert.match(html, /<script[^>]+src="\/_astro\/[^"]+"[^>]*><\/script>/);
      assert.doesNotMatch(html, /<script(?![^>]*\ssrc=)|<style[\s>]|\sstyle="/);
    }
    const config = JSON.parse(readFileSync(new URL("../vercel.json", import.meta.url), "utf8"));
    assert.ok(config.rewrites.some((route: { destination: string; has: { value: string }[] }) =>
      route.destination === "/reports/:slug" && route.has.some(({ value }) => value === "report.bruhs.dev")));
  });

  it("blocks unknown projects, off-site posts, honeypot submissions and oversized bodies", async () => {
    const handle = createReportHandler(env, async () => assert.fail("Storage should not be called"));
    assert.equal((await handle(post({ project: "unknown" }))).status, 404);
    assert.equal((await handle(post({}, "https://elsewhere.test"))).status, 403);
    assert.equal((await handle(post({ website: "spam" }))).status, 422);
    assert.equal((await handle(post({ happened: "a".repeat(33000) }))).status, 413);
  });

  it("shows a retry response until storage confirms a write", async () => {
    let writes = 0;
    const handle = createReportHandler(env, async (url, options) => {
      assert.equal(String(url), "https://testing.convex.site/bug-reports");
      assert.equal(new Headers(options?.headers).get("Authorization"), `Bearer ${env.REPORT_INTAKE_SECRET}`);
      assert.deepEqual(JSON.parse(String(options?.body)), {
        project: "bruhs-ai",
        attempt: "same-attempt",
        title: "Test report",
      });
      return ++writes === 1
        ? new Response("upstream unavailable", { status: 502 })
        : Response.json({ saved: true }, { status: 201 });
    });
    const report = { title: "Test report", attempt: "same-attempt", workspace: "/should/not/forward" };
    assert.equal((await handle(post(report))).status, 503);
    const retried = await handle(post(report));
    assert.equal(retried.status, 201);
    assert.deepEqual(await retried.json(), { saved: true });
  });
});
