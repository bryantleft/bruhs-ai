# bruhs-site

The landing page at https://bruhs.ai (www redirects with a 308). An Astro
site with static output and an inbound email function. Pages in `src/pages/` use
`src/layouts/Base.astro` and its shared `src/components/NavBar.astro` component.
Scripts live in `src/scripts/`, and fonts, logos and screenshots in `public/`.

```
npm ci             # Node 22.23.4+
npm run dev        # http://localhost:4321
npm test           # builds dist/, then runs the site tests
npm run typecheck
```

The hero mascot is drawn in dithered braille dots by `src/scripts/braille.js`.

## Brand assets

The bruhs.ai mark is the hero's dot Bruh, 1:1: the same `bruhDots` halftone,
looking straight ahead. Each file is generated at the radius it is shown at, so
it has the grid the site would draw there. The app uses it too: sidebar, web
favicon and Mac icon.

```
node brand/logo.mjs             # site logo/favicon, bruhs-web bruhs.svg/favicon.svg, Mac AppIcon{,-small}.svg
brand/render.sh                 # public/og.png, apple-touch-icon.png and the Mac disk image background, via Chrome
packaging/macos/make-icon.sh    # (repo root) AppIcon.icns, plus the server's tasks icon and the mobile icon
```

## Deploys

Vercel deploys from GitHub (Root Directory
`bruhs-site`): a push to `main` goes to production, a push to any other
branch gets a preview. The `ignoreCommand` in `vercel.json` skips the build
when a commit leaves `bruhs-site/` untouched, so app-only pushes do not
redeploy the site. To deploy by hand, run `npx vercel@latest deploy [--prod]`
from the repository root (the project's Root Directory is resolved from
there).

## Bug reports

The Bruhs AI desktop and web apps open
`https://report.bruhs.dev/bruhs-ai?version=1.2.3%2Bbeta&platform=web`
from Settings → About and the command palette. Both query parameters are
optional. URL-encode each value and use `version` (up to 64 characters)
and `platform` (up to 40). The form trims whitespace, displays valid values
before submission, and ignores other query parameters. Metadata accepts ASCII
letters, digits, spaces, periods, underscores, plus signs, hyphens, and parentheses.
Desktop sends its OS name and release version. Web sends `web` and the release
version shown in About. The links carry only these two values.

### Deploy and configure

1. Deploy the shared `bruhs-api` Convex backend from the `bruhs` repository.
   See [its deployment setup](https://github.com/bryantleft/bruhs/tree/main/apps/api#bug-reports).
2. Set these server-side Vercel variables on the existing `bruhs-site` project.
   Point preview builds at a development Convex deployment with its own secret.

   | Variable | Value |
   | --- | --- |
   | `REPORT_CONVEX_SITE_URL` | Convex HTTP Actions URL, ending in `.convex.site` on hosted deployments |
   | `REPORT_INTAKE_SECRET` | Same secret as on Convex, generated with `openssl rand -hex 32` |

3. Add `report.bruhs.dev` as a custom domain on that Vercel project. Configure
   DNS with the records Vercel shows, then deploy the site. The hostname-specific
   rewrite serves the shared form at each registered slug. Unknown slugs return
   404. Preview and other hosts can reach the page at `/reports/bruhs-ai`.

### Add a project

Add a unique lowercase hyphenated slug (up to 64 characters) and display name to
`src/lib/report-projects.ts`, then rebuild the site. The slug becomes both the
public route and the project field on stored reports. Keep existing slugs stable.
All projects use the same form and Convex table.

### Verify

Point a preview at a test deployment. Open the form with both metadata values
set, send a synthetic report, and confirm the correct content in Convex's
`bugReports` table. Try an invalid email, a whitespace-only title and an
unknown slug. Submit twice quickly or retry an unchanged report when the first
response is lost. Expect one row and a success message once storage confirms
the save. To check an upstream failure, point a separate preview at an
unreachable test endpoint. The form should preserve its inputs and offer a retry.

An open form uses one submission ID. Identical retries confirm the original
save. If an earlier save succeeded and the reporter edits the form before
retrying, the form explains how to start a new report. The form collects no
diagnostics automatically. Team members with Convex dashboard access can
read reports, including any contact email a reporter supplies.

## Downloads

The Download buttons open `/download`. The page checks the latest published
GitHub release for each platform package. Release files are also available
on GitHub when the lookup is unavailable.

## Email

`api/inbound.ts` accepts Resend's signed `email.received` webhook at
`https://bruhs.ai/api/inbound`. It forwards mail addressed to `support@bruhs.ai`
or `privacy@bruhs.ai` to the single `MAIL_FORWARD_TO` address. It uses the SMTP
envelope recipients, including Bcc, rather than trusting To/Cc headers.
Attachments and inline images are parsed from the original message; Reply-To
uses the original Reply-To or sender. Other recipients and forwarding loops
are acknowledged without forwarding.

Set these **production** Vercel environment variables before deploying:

| Variable | Value |
| --- | --- |
| `RESEND_API_KEY` | Full-access key from the bruhs Resend account; sending-only keys cannot retrieve mail |
| `RESEND_WEBHOOK_SECRET` | Signing secret returned when creating the webhook |
| `MAIL_FORWARD_TO` | Owner's inbox, currently `bryantleft@gmail.com` |

Add `bruhs.ai` in Resend with sending and receiving enabled, copy the exact
DNS records returned by Resend into Vercel DNS, and verify the domain. Create
one webhook for `email.received` pointing to `/api/inbound`. Keep production
credentials out of preview deployments. `.env.example` lists the configuration;
`.env.local` and all other environment files remain ignored.

Failures return a non-2xx response so Resend retries. Sends use
`inbound-forward/<email-id>` as their idempotency key, which Resend retains for
24 hours (longer than its automatic webhook retry schedule). A manual replay
after that window can send another copy. Mail remains available in Resend's
Receiving dashboard if forwarding fails; check there and the function logs
for oversized or otherwise rejected messages.

`npm test` covers real webhook signature verification, envelope routing,
attachment content, Reply-To, retry idempotency and failures without sending
real emails. After setup, send a real message to each address and confirm
that the forwarded copies reach the owner's inbox.

## Screenshots

Every picture of the app on the page is a real capture of `bruhs-web`, built
from the committed `HEAD` and filled with fictional demo data
(`capture/seed.mjs`). `capture/validator` checks the seed against the real
`bruhs-models` types before anything renders. To refresh them after a UI
change:

```
capture/recapture.sh --build   # export HEAD, build bruhs-web, capture, write public/shots/
capture/recapture.sh           # reuse the last build
```

It needs trunk, cargo, node, python3, Google Chrome, ImageMagick and cwebp,
and it binds 127.0.0.1:8111 and :9351. `capture/export.sh` alone redoes the
crop and WebP step from the raw PNGs in `/tmp/bruhs-shots`.

## Keeping it honest

- `/changelog` is built from the repository's `CHANGELOG.md`
  (`src/lib/changelog.js` parses it), so a push that only edits
  `CHANGELOG.md` redeploys the site (`ignoreCommand` in `vercel.json`).
- The keyboard map mirrors the defaults in
  `bruhs-models/src/logic/keybindings.rs`. Update both together.
- Captions under each screenshot describe what the app does today. Re-capture
  when a surface changes enough that the picture and the caption disagree.
- The CSP in `vercel.json` allows only same-origin scripts, styles, fonts and
  images, so no inline `style=""` or `<script>` in the HTML. Astro inlines
  small ones by default; `astro.config.mjs` turns that off and
  `test/build.test.ts` fails if any appear in `dist/`.
