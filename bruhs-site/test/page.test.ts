import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { describe, it } from "node:test";

// The built site: `npm test` runs `astro build` first.
const PUBLIC = new URL("../dist/", import.meta.url);
const html = readFileSync(new URL("index.html", PUBLIC), "utf8");

function assertSourceCommand(page: string) {
  const buttons = [...page.matchAll(/<button\b([^>]*\bdata-copy-command\b[^>]*)>([\s\S]*?)<\/button>/g)];
  assert.equal(buttons.length, 1);
  assert.match(buttons[0]?.[1] ?? "", /\stype="button"/);
  assert.match(buttons[0]?.[1] ?? "", /\saria-label="Copy command:/);
  assert.match(buttons[0]?.[2] ?? "", /<code\b[^>]*>git clone [^<]+scripts\/dev\.sh<\/code>/);
}

describe("index.html", () => {
  it("omits the command palette and its trigger", () => {
    assert.doesNotMatch(html, /data-open-palette|palette-dialog/);
  });

  it("links to the dedicated questions page", () => {
    assert.match(html, /href="\/faq">Questions<\/a>/);
    assert.doesNotMatch(html, /<details\b|data-copy-command/);
  });

  it("only references images that exist", () => {
    const sources = [...html.matchAll(/\s(?:src|srcset|data-src|data-srcset)="([^"]+)"/g)]
      .flatMap((match) => (match[1] ?? "").split(","))
      .map((candidate) => candidate.trim().split(/\s+/)[0] ?? "")
      .filter((path) => path.startsWith("/") && !path.endsWith(".js"));
    assert.ok(sources.length > 0);
    for (const path of sources) {
      assert.ok(existsSync(new URL(`.${path}`, PUBLIC)), `missing ${path}`);
    }
  });

  it("gives every surface screenshot a description", () => {
    for (const match of html.matchAll(/<img\s[^>]*(?:src|data-src)="\/shots\/[^"]+"[^>]*>/g)) {
      assert.match(match[0], /\salt="[^"]{20,}"/, `screenshot needs a real alt text: ${match[0].slice(0, 80)}`);
    }
  });
  it("renders a single static app screenshot", () => {
    const screenshots = [...html.matchAll(/<img\s[^>]*src="\/shots\/[^"]+"[^>]*>/g)];
    assert.equal(screenshots.length, 1);
    assert.match(screenshots[0]?.[0] ?? "", /fetchpriority="high"/);
    assert.match(html, /href="\/shots\/hero-2880\.webp"/);
    assert.doesNotMatch(html, /role="tablist"|data-tour-toggle/);
  });
});

describe("changelog.html", () => {
  const changelog = readFileSync(new URL("changelog.html", PUBLIC), "utf8");
  const releases = [...changelog.matchAll(/<article class="release" id="v(\d+\.\d+\.\d+)">([\s\S]*?)<\/article>/g)];

  it("lists at least one release", () => {
    assert.ok(releases.length > 0);
  });

  it("orders releases newest first", () => {
    const versions = releases.map((match) => (match[1] ?? "").split(".").map(Number));
    for (let i = 1; i < versions.length; i += 1) {
      const [a = [], b = []] = [versions[i - 1], versions[i]];
      const newer = a[0]! - b[0]! || a[1]! - b[1]! || a[2]! - b[2]!;
      assert.ok(newer > 0, `v${releases[i - 1]?.[1]} is listed before an equal or newer v${releases[i]?.[1]}`);
    }
  });

  it("links each release title to itself and to its GitHub release", () => {
    for (const [, version, body] of releases) {
      assert.match(body ?? "", new RegExp(`<h2 class="release-title"><a href="#v${version}">`), `v${version} title link`);
      assert.match(body ?? "", new RegExp(`/releases/tag/v${version}"`), `v${version} release link`);
    }
  });

  it("marks only the newest release as Current", () => {
    const current = releases.map(([, , body]) => (body ?? "").includes("badge-current"));
    assert.deepEqual(current, releases.map((_, index) => index === 0));
  });
});

describe("download.html", () => {
  const downloads = readFileSync(new URL("download.html", PUBLIC), "utf8");
  const downloadScript = readFileSync(new URL("../src/scripts/download.ts", import.meta.url), "utf8");

  it("offers the three supported package formats with a working offline-metadata fallback", () => {
    const names = [...downloads.matchAll(/data-package="([^"]+)"/g)].map((match) => match[1]);
    assert.deepEqual(names, ["Bruhs-macOS-arm64.dmg", "Bruhs-Windows-x64-Setup.exe", "Bruhs-Linux-x64.deb"]);
    assert.equal(downloads.match(/href="https:\/\/github.com\/bryantleft\/bruhs-ai\/releases\/latest" data-package-link/g)?.length, names.length);
  });

  it("renders official OS logos and badges without middle-dot or bullet separators", () => {
    for (const icon of ["apple", "windows", "linux"]) {
      const matches = downloads.match(new RegExp(`icon-${icon}`, "g")) ?? [];
      assert.ok(matches.length >= 2, `expected icon-${icon} in hero CTA and platform card`);
    }
    assert.ok((downloads.match(/class="badge\b/g)?.length ?? 0) >= 10, "expected platform and release badges");
    assert.doesNotMatch(downloads, /[·•]/, "download.html should use badges instead of middle-dot or bullet separators");
    assert.doesNotMatch(downloadScript, /[·•]/, "download.ts should use badges instead of middle-dot or bullet separators");
  });

  it("makes the displayed source command a copy button", () => {
    assertSourceCommand(downloads);
  });
});
