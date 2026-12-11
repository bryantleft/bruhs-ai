# bruhs

bruhs is your local-first digital brain. Capture a thought while you work,
search a transcript for the decision you remember, or open Today to see
who needs a follow-up. Your notes, people, tasks, calendar and agent
conversations share one keyboard-native workspace.

See the [product ideas](PERSONAL-SUITE.md#ideas-for-recalling-work) for proposed ways to explore that history.

bruhs is a native desktop app (GPUI) for macOS, Windows and Linux, backed by
a local Rust server. Agents run through Claude Code, Codex,
Cursor, Antigravity, Grok or OpenCode, using each CLI's own login and
configuration. OpenCode connects additional API providers and local models.

## What it does

- **Agent threads.** One conversation can move from discussion to implementation.
  Attach an optional project folder and use your chosen runtime and model, with
  diffs, a terminal drawer (`⌘J`), a preview pane (`⌘⇧J`), worktrees,
  branch and PR context, a model picker, prompt stash (`⌘S`), and threads
  that keep running in the background. Threads import from Claude Code,
  Codex and Cursor. Use Bruhs handoffs to continue a conversation or copy a
  thread as Markdown.
- **Local agent workbench.** Durable delegated tasks, forks, model comparisons,
  versioned specifications, supervised phone/guest access, reviewed GitHub delivery,
  browser/device verification, local dictation, ACP runtimes and measured usage.
  Existing chats can explicitly continue as host-owned work. Runs and evidence stay
  on your own machine; remote supervision uses your private network or SSH tunnel.
- **Rich replies.** Inline images, video, audio, PDFs, and sandboxed
  interactive charts or widgets, with saved widget state,
  durable media, published HTML artifacts, and portable reply bundles.
- **Today.** `⌘⇧Y` combines the schedule, ready focus work, overdue triage,
  waiting-on items, relationship follow-ups and recent meeting decisions.
  "Plan my day" proposes conflict-aware focus blocks, previews every change,
  and applies or undoes them as one local transaction.
- **Tasks and calendar.** Status, priority, cycles, dependencies, estimates,
  recurrence and waiting-on context. The calendar's Schedule view turns
  estimates into protected focus blocks; Google Calendar syncs read-only.
- **Meetings.** Local recording of your microphone and, on macOS, the other
  side of the call; on-device Whisper transcription, live previews,
  speaker labels, voice identity across meetings, summaries, and a chat
  thread per meeting.
- **People.** Profiles built from meetings and capture: observations,
  reminders, aliases, merges and per-person opt-outs.
- **Knowledge and capture.** Documents, source clips and notes. `⌘⇧Space`
  captures a task, note, event, contact or message draft from anywhere;
  `⌘⇧F` searches threads, tasks, events, meetings, people, transcripts and
  notes.
- **Life.** A local finance ledger (accounts, budgets, income streams,
  holdings, CSV import) and health journal (workouts, sleep, recovery,
  habits). Neither reaches an agent unless you opt in, and exact amounts
  have a second gate.
- **Workflows.** Cross-domain agent plans are previewed field by field, run
  step by step with permission checks, and can be undone. Every domain has
  separate read and write grants.
- **Reactive agents.** Persistent agents react to scans, website and command
  changes, webhooks, schedules and meeting events while the local server runs.
  One reviewed setup enables each automation, with a single Pause/Resume control.
  Setup can also be proposed through chat; drafts enter workflow review before
  writes. Each agent is a bruh with its own face and an access level, from
  Read only to Full.
- **Private credentials.** When an agent needs a secret, it asks through a
  separate form; the value goes to the OS keychain and never into the chat.
- **Website reading.** In interactive turns with MCP-capable harnesses, agents
  can use the built-in Rust `read_url` tool to read public docs as Markdown or
  discover links with `view: "links"`. Long results include a character offset
  for the next read. To manage the reader independently, set
  `BRUHS_WEBSITE_READER_COMMAND` in the app host environment to the absolute
  path of a compatible stdio MCP executable exposing `read_url`.
- **MCP.** `bruhs-mcp` exposes the workspace to MCP clients as typed tools
  that propose changes for you to approve.
- **Pith storage.** Claude and Codex can use Pith for scoped storage scans,
  cleanup recommendations and reclaimable-space estimates.

Every action is reachable from the command bar (`⌘K`), and most are one
shortcut away.

The [personal suite roadmap](PERSONAL-SUITE.md) covers Finance, Health,
Life Admin, Weekly Review, and the optional connection to Ditz for travel,
places, shopping, and household plans.

## Install

Choose a build on the [download page](https://bruhs.ai/download).

- **macOS 13 or later, Apple silicon** — Open the signed and notarized disk image and drag Bruhs to Applications. Installed copies update from Settings.
- **Windows x64** — Run `Bruhs-Windows-x64-Setup.exe` and launch Bruhs from Start. Install the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) and the [Visual C++ x64 runtime](https://aka.ms/vc14/vc_redist.x64.exe) if needed.
- **Ubuntu 24.04 x64** — Run `sudo apt install ./Bruhs-Linux-x64.deb` from the download directory and launch Bruhs from Applications.

The app starts its own server (on `http://127.0.0.1:3001`) and capture
daemon. Sign in to Claude Code
(`claude auth login`) or Codex (`codex login`) first: bruhs runs the CLIs you
have.

## Run from source

```bash
scripts/dev.sh
```

That starts the capture daemon, the API server and the desktop app with
unified logs; Ctrl-C stops all three.

Or run the pieces yourself:

```bash
cd crates/bruhs-server && cargo run     # API on :3001
cargo run -p bruhs-desktop       # the native app
```

You need:

- Rust (the pinned toolchain in `rust-toolchain.toml`).
- The `claude` CLI, signed in with `claude login`. Claude runs use that login:
  an `ANTHROPIC_API_KEY` in the environment is removed from the CLI's
  environment (it would switch to API billing) unless you set
  `BRUHS_CLAUDE_USE_API_KEY=1`.
- The `codex` CLI, signed in with `codex login`. Codex has no approval
  prompt, so the **Default** permission mode runs it in a read-only sandbox;
  **Auto-accept** lets it write the workspace and **YOLO** runs it
  unsandboxed.

The desktop app keeps its state, attachments and logs in
`~/Library/Application Support/bruhs-ai` on macOS, `$XDG_DATA_HOME/bruhs-ai`
on Linux and `%APPDATA%\bruhs-ai` on Windows. `BRUHS_DESKTOP_STATE_FILE`
moves the state file; the log is `logs/bruhs-desktop.log` (rotated past 5 MB),
and `BRUHS_DESKTOP_LOG` sets its level.

### Ports

| Service       | Env var              | Default |
|---------------|----------------------|---------|
| bruhs-server  | `BRUHS_SERVER_PORT`  | `3001`  |
| bruhs-capture | `BRUHS_CAPTURE_PORT` | `3002`  |

When the server or daemon move, point the others at them:
`BRUHS_CAPTURE_URL` (server and desktop → daemon) and `BRUHS_SERVER_URL`
(desktop → server).

## Privacy and security

- **Data stays local.** The desktop keeps threads, tasks, events, notes,
  contacts and the rest in its data directory. The server keeps meetings, transcripts and contacts in
  a private SQLite file (`server/meetings.sqlite3` in the app data
  directory, or `BRUHS_MEETING_DB`). Back it up with a SQLite-aware tool.
- **The local server only answers local pages.** It checks Host and Origin
  before routing, accepts loopback origins only and sends no CORS headers.
- **The capture daemon needs a token.** It writes a fresh bearer token at
  every launch (`capture/daemon-token` in the app data directory,
  owner-only); only the server and the desktop read it.
- **The microphone opens only when you ask.** Recording is explicit;
  audio-driven auto-record needs a separate, expiring opt-in each session.
- **Update checks are optional.** Settings → Updates → **Check for updates**
  turns off every online lookup.

## Staying up to date

**Settings → Updates** checks the provider CLIs and bruhs
itself.

- **Provider CLIs.** bruhs reads which installer owns `claude` and `codex`
  (mise, Claude's native installer, Codex's standalone install, Vite+, Bun,
  pnpm, Yarn, Volta, npm or Homebrew), asks that installer's source for the
  latest version, and warns when an installed version is outside the range
  bruhs supports (Claude Code `>=2.1.280`, Codex `>=0.156.0`). **Update now**
  runs the owner's update command detached, so closing a window never stops
  it halfway; updates through the same installer queue. A CLI bruhs cannot
  update gets the command to run yourself.
- **macOS.** Bruhs.app checks the latest GitHub release, downloads the
  update in the background, and verifies it against the release's
  `SHA256SUMS` and a code requirement pinning the same Apple Developer ID
  team. The sidebar then offers **Restart to update**; the swap checks the
  signature again before it moves the new app in.
- **Windows and Ubuntu x64.** Use **Download installer** or **Download package**
  in **Settings → Updates**. Bruhs verifies the file against `SHA256SUMS` and
  saves it to Downloads. Use **Show installer** or **Show package** to find
  the file, then quit Bruhs and follow the installation instructions.
- **A source checkout.** The build records its commit and compares it with
  `origin`'s default branch (`git ls-remote`, read-only). bruhs never pulls;
  Settings shows the command to pull and rebuild.

## Google Calendar

bruhs connects to Google Calendar with OAuth2 + PKCE and your own Google
Cloud OAuth client. The client secret never leaves bruhs-server; tokens live
in the OS keychain.

1. In the [Google Cloud console](https://console.cloud.google.com/apis/credentials),
   create or pick a project and enable the **Google Calendar API**.
2. Configure the OAuth consent screen (External; scopes
   `.../auth/calendar.events.readonly`, `.../auth/calendar.readonly`,
   `openid`, `email`).
3. Create an OAuth 2.0 Client ID (Web application) with the redirect URI
   `http://127.0.0.1:3001/api/calendar/google/oauth/callback`.
4. Start the server with the credentials:

   ```bash
   export BRUHS_GOOGLE_CLIENT_ID=<id>.apps.googleusercontent.com
   export BRUHS_GOOGLE_CLIENT_SECRET=<secret>
   cd crates/bruhs-server && cargo run
   ```

5. In Settings → Inbox, turn on **Calendar** for a Google account (or
   **Add account** → Google, then turn Calendar on). Add as many Google
   accounts as you like; each syncs its own calendars.

bruhs syncs the next 14 days of every calendar you enable (each account's
primary calendar by default) every 5 minutes, and the calendar lists every
hour; an account's **Sync calendars now** syncs at once. Google events are
read-only in bruhs. Turning an account's Calendar off clears its keychain
entry and removes its calendars and events; it does not revoke the grant at
Google. Gmail and Outlook mailboxes connect in Settings → Inbox too.

## Meetings

The `bruhs-capture` daemon (`cd crates/bruhs-capture && cargo run`, or started by
Bruhs.app) records on `127.0.0.1:3002`. Audio, models and transcripts live
under `~/Library/Application Support/dev.bruhs.bruhs-ai/`. While the daemon
is down, **+ Record** is disabled.

- **Audio.** On macOS, choose **Set up meeting audio** in Meetings, or set it
  up when you first record or enable auto-record. Choose your microphone only
  or include call audio to transcribe the other participants. macOS lists
  call audio under **Privacy & Security → Screen & System Audio Recording**.
  You can change your choice in Meetings. Linux and Windows record the
  microphone only. Each meeting keeps `<meeting>.mic.wav` and the mixed file
  used for transcription. Meetings that include call audio also keep `<meeting>.sys.wav`.
- **Transcription.** Whisper runs on device by default (Metal on Apple silicon). While
  recording, both channels are transcribed in ~5-second batches as previews;
  at stop, a full pass replaces them. Pick the models in Settings: Tiny (75
  MB), Base (150 MB, default), Small (470 MB) or Large v3 Turbo (1.6 GB,
  multilingual), with a separate, smaller **Live preview model** if you
  like. Models download on first use. Settings → Transcription also supports a
  configured **OpenAI-compatible server** and its model for the final pass;
  selecting it uploads recorded audio to that server after Stop. Live previews
  stay on device.
- **Speakers.** Microphone segments are **Me** and system-audio segments
  **Them**. sherpa-onnx voice embeddings split **Them** into Speaker 1,
  Speaker 2…, and match voices to People profiles across meetings (cosine
  threshold 0.5–0.95, default 0.75; auto-linking can be turned off). Rename
  or link a speaker from its chip. Enrolling a person's voice (five seconds
  on their profile) gives the best matches. Optionally, Apple's Vision
  framework reads participant names from Zoom, Meet or Teams on device
  while you record. Segments under 85% confidence show a badge.
- **Summary and chat.** After transcription, Claude summarizes the meeting
  (TL;DR, action items, decisions, topics; `claude-sonnet-4-5` by default)
  and bruhs opens a chat thread that carries the transcript, so you can ask
  follow-ups. Codex turns cannot take that context, so use Claude for
  meeting chat.
- **People observations.** Summaries also add topics, decisions, action
  items, tone and quotes to the speakers' People profiles. Turn this off
  globally, per meeting, or per person (*untracked*); **Re-extract** reruns
  it after you rename speakers.
- **Auto-record.** bruhs can offer to record Google Calendar events with at
  least N attendees (default 2): **Record**, **Skip once** or **Always skip
  this event**, or start silently if you turn off the prompt. It stops at
  the event's end plus a delay (default 60 s). Separately opted in, it can
  notice a minute of continuous speech and offer to record, starting after a
  30-second countdown. Everything here is off by default.

## Architecture

| Crate | What it does |
|---|---|
| [`crates/bruhs-server/`](crates/bruhs-server/) | Axum API; proxies the capture daemon |
| [`crates/bruhs-models/`](crates/bruhs-models/) | Types, wire formats and pure logic shared across crates (WASM-safe) |
| [`crates/bruhs-core/`](crates/bruhs-core/) | Native app logic, including the [internal agent provider interface](crates/bruhs-core/src/agent/providers.rs), threads, tasks, meetings, git, and terminal |
| [`crates/bruhs-capture/`](crates/bruhs-capture/) | Capture daemon: audio, transcription, diarization |
| [`crates/bruhs-sherpa/`](crates/bruhs-sherpa/) | Speaker embeddings for the capture daemon, from sherpa-onnx's C API (macOS) |
| [`crates/bruhs-desktop/`](crates/bruhs-desktop/) | Native GPUI app |
| [`crates/bruhs-mobile/`](crates/bruhs-mobile/README.md) | Rust and GPUI iOS companion for paired desktop threads and tasks |
| [`crates/bruhs-mobile-client/`](crates/bruhs-mobile-client/) | Shared pairing, transport, command recovery and secure-storage protocol |
| [`crates/bruhs-device/`](crates/bruhs-device/) | Mobile platform services for Keychain, camera, attachments and offline speech |
| [`crates/bruhs-mcp/`](crates/bruhs-mcp/) | MCP server over stdio |
| [`site/`](site/) | The bruhs.ai landing page |
| [`bench/`](bench/) | A task benchmark across agent harnesses; see [results](bench/RESULTS.md) |

Styled with the [bruhs design system](https://design.bruhs.dev/llms.txt):
Monaspace type, fruit-named tokens, warm dark surfaces, no drop shadows.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the checks, code rules and how
releases are cut.

## License

[MIT](LICENSE). Third-party components keep their own licenses; the app
ships them in `THIRD_PARTY_LICENSES`.
