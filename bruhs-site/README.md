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
node brand/logo.mjs             # site logo/favicon, desktop bruhs.svg, Mac AppIcon{,-small}.svg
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

The site and apps link to [the Bruhs AI report form](https://report.bruhs.dev/bruhs-ai). The [shared reporting app](https://github.com/bryantleft/bruhs/tree/main/apps/report) owns this domain, the form and its Vercel deployment. The [shared API](https://github.com/bryantleft/bruhs/tree/main/apps/api#bug-reports) stores submissions in Convex. Existing bookmarks under `/reports/<project>` redirect to the reporting service.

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

The hero picture in `public/shots/` is a capture of the desktop app with
fictional demo threads, at a 1440 by 900 window (`hero-1440.webp`) and its
Retina capture (`hero-2880.webp`). Recapture it from an isolated profile
(`HOME`, `BRUHS_DESKTOP_STATE_FILE` and a scratch server) so no real data
shows. Put stand-in `claude` and `codex` scripts first on `PATH` that
report a signed-in account and a current version, so no sign-in card or
Update button appears. Then encode both sizes with `cwebp`.

## Keeping it honest

- `/changelog` is built from the repository's `CHANGELOG.md`
  (`src/lib/changelog.js` parses it), so a push that only edits
  `CHANGELOG.md` redeploys the site (`ignoreCommand` in `vercel.json`).
- The keyboard map mirrors the defaults in
  `bruhs-models/src/logic/keybindings.rs`. Update both together.
- Captions under each screenshot describe what the app does today. Replace a
  picture when a surface changes enough that it and the caption disagree.
- The CSP in `vercel.json` allows only same-origin scripts, styles, fonts and
  images, so no inline `style=""` or `<script>` in the HTML. Astro inlines
  small ones by default; `astro.config.mjs` turns that off and
  `test/build.test.ts` fails if any appear in `dist/`.
