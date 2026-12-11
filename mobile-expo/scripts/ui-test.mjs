#!/usr/bin/env node
// Runs the Maestro UI flows in .maestro/ against an installed development build.
// Starts the synthetic loopback host (test/host-fixture.mjs) and Metro, runs the
// flows, then stops both. Nothing here builds or installs the app.
//
//   npm run test:ui                         # iOS simulator, all flows
//   npm run test:ui -- --platform android   # Android emulator (adb reverse for both ports)
//   npm run test:ui -- --device <udid> .maestro/flows/04-offline-reconnect.yaml
//
// Environment: BRUHS_FIXTURE_PORT (18441), BRUHS_UI_METRO_PORT (18444), JAVA_HOME,
// MAESTRO_BIN (defaults to ~/.maestro/bin/maestro, then PATH).
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { homedir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(root, 'package.json'));
const env = { ...process.env, MAESTRO_CLI_NO_ANALYTICS: '1' };
const fixturePort = Number(env.BRUHS_FIXTURE_PORT ?? 18441);
const metroPort = Number(env.BRUHS_UI_METRO_PORT ?? 18444);
const children = [];
let reversed = null;

function fail(message) {
  console.error(`test:ui: ${message}`);
  cleanup();
  process.exit(1);
}

function parseArgs(argv) {
  const options = { platform: 'ios', device: null, reuseMetro: false, flows: [] };
  for (let index = 0; index < argv.length; index++) {
    const arg = argv[index];
    if (arg === '--platform') options.platform = argv[++index];
    else if (arg === '--device') options.device = argv[++index];
    else if (arg === '--reuse-metro') options.reuseMetro = true;
    else if (arg.startsWith('-')) fail(`Unknown option ${arg}.`);
    else options.flows.push(arg);
  }
  if (!['ios', 'android'].includes(options.platform))
    fail('--platform must be ios or android.');
  if (!options.flows.length) options.flows.push('.maestro');
  return options;
}

// The macOS /usr/bin/java stub exits non-zero when no JDK is installed, so a
// candidate counts only when `java -version` runs and reports 17 or newer.
function javaWorks(home) {
  const java = join(home, 'bin', 'java');
  if (!existsSync(java)) return false;
  const result = spawnSync(java, ['-version'], { encoding: 'utf8' });
  const match = /version "(\d+)/.exec(`${result.stderr}${result.stdout}`);
  return result.status === 0 && match !== null && Number(match[1]) >= 17;
}

function findJava() {
  const candidates = [];
  if (env.JAVA_HOME) candidates.push(env.JAVA_HOME);
  if (process.platform === 'darwin') {
    const located = spawnSync('/usr/libexec/java_home', ['-v', '17+'], { encoding: 'utf8' });
    if (located.status === 0) candidates.push(located.stdout.trim());
    candidates.push('/Applications/Android Studio.app/Contents/jbr/Contents/Home');
    for (const prefix of ['/opt/homebrew/opt', '/usr/local/opt']) {
      if (!existsSync(prefix)) continue;
      for (const name of readdirSync(prefix).filter((value) => value.startsWith('openjdk')))
        candidates.push(join(prefix, name, 'libexec', 'openjdk.jdk', 'Contents', 'Home'));
    }
  }
  const home = candidates.find(javaWorks);
  if (!home)
    fail(
      'Maestro needs Java 17 or newer. Install a JDK (or Android Studio) or set JAVA_HOME to one.',
    );
  return home;
}

function findMaestro() {
  if (env.MAESTRO_BIN) return env.MAESTRO_BIN;
  const installed = join(homedir(), '.maestro', 'bin', 'maestro');
  if (existsSync(installed)) return installed;
  const found = spawnSync('sh', ['-c', 'command -v maestro'], { env, encoding: 'utf8' });
  if (found.status === 0 && found.stdout.trim()) return found.stdout.trim();
  fail(
    'Maestro is not installed. Install it with `curl -fsSL "https://get.maestro.mobile.dev" | bash` or set MAESTRO_BIN.',
  );
}

async function reachable(url, timeoutMs = 2000) {
  try {
    const response = await fetch(url, { signal: AbortSignal.timeout(timeoutMs) });
    return { ok: response.ok, text: await response.text() };
  } catch {
    return null;
  }
}

async function waitFor(check, timeoutMs, what) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await check()) return;
    await new Promise((done) => setTimeout(done, 500));
  }
  fail(`${what} did not start within ${Math.round(timeoutMs / 1000)} s.`);
}

function start(label, command, args, extraEnv = {}) {
  const child = spawn(command, args, {
    cwd: root,
    env: { ...env, ...extraEnv },
    detached: true,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const prefix = (chunk) =>
    String(chunk)
      .split('\n')
      .filter(Boolean)
      .map((line) => `[${label}] ${line}\n`)
      .join('');
  child.stdout.on('data', (chunk) => process.stdout.write(prefix(chunk)));
  child.stderr.on('data', (chunk) => process.stderr.write(prefix(chunk)));
  child.once('exit', (code, signal) => {
    if (!child.stopping) fail(`${label} exited early (${signal ?? code}).`);
  });
  children.push(child);
  return child;
}

function cleanup() {
  for (const child of children.splice(0)) {
    child.stopping = true;
    try {
      process.kill(-child.pid, 'SIGTERM');
    } catch {
      // Already stopped.
    }
  }
  if (reversed) {
    for (const port of [fixturePort, metroPort])
      spawnSync(reversed.adb, [...reversed.target, 'reverse', '--remove', `tcp:${port}`]);
    reversed = null;
  }
}

function reversePorts(device) {
  const sdk =
    env.ANDROID_HOME ||
    env.ANDROID_SDK_ROOT ||
    (process.platform === 'darwin'
      ? join(homedir(), 'Library', 'Android', 'sdk')
      : join(homedir(), 'Android', 'Sdk'));
  const adb = join(sdk, 'platform-tools', process.platform === 'win32' ? 'adb.exe' : 'adb');
  if (!existsSync(adb)) fail(`adb was not found in ${sdk}. Set ANDROID_HOME to the installed SDK.`);
  const target = device ? ['-s', device] : [];
  // The app allows plain HTTP only for literal loopback addresses, so the
  // emulator reaches the fixture and Metro through adb reverse on 127.0.0.1.
  for (const port of [fixturePort, metroPort]) {
    const result = spawnSync(adb, [...target, 'reverse', `tcp:${port}`, `tcp:${port}`], {
      encoding: 'utf8',
    });
    if (result.status !== 0)
      fail(`adb reverse failed for port ${port}: ${(result.stderr || result.stdout).trim()}`);
  }
  reversed = { adb, target };
}

for (const signal of ['SIGINT', 'SIGTERM'])
  process.once(signal, () => {
    cleanup();
    process.exit(130);
  });

const options = parseArgs(process.argv.slice(2));
env.JAVA_HOME = findJava();
env.PATH = [join(env.JAVA_HOME, 'bin'), env.PATH ?? ''].join(delimiter);
const maestro = findMaestro();

if (await reachable(`http://127.0.0.1:${fixturePort}/__fixture/state`))
  fail(`Port ${fixturePort} is already serving. Stop the old fixture or set BRUHS_FIXTURE_PORT.`);
start('fixture', process.execPath, [join(root, 'test', 'host-fixture.mjs')], {
  BRUHS_FIXTURE_PORT: String(fixturePort),
});
await waitFor(
  async () => (await reachable(`http://127.0.0.1:${fixturePort}/__fixture/state`))?.ok,
  15_000,
  'The synthetic host',
);

const metroStatus = `http://127.0.0.1:${metroPort}/status`;
if ((await reachable(metroStatus))?.text.includes('packager-status:running')) {
  if (!options.reuseMetro)
    fail(
      `Metro is already running on port ${metroPort}. Pass --reuse-metro if it serves bruhs-mobile with BRUHS_MOBILE_VARIANT=development, or set BRUHS_UI_METRO_PORT.`,
    );
} else {
  const cli = join(dirname(require.resolve('expo/package.json')), 'bin', 'cli');
  start(
    'metro',
    process.execPath,
    [cli, 'start', '--dev-client', '--localhost', '--port', String(metroPort)],
    { BRUHS_MOBILE_VARIANT: 'development', CI: '1' },
  );
  await waitFor(
    async () => (await reachable(metroStatus))?.text.includes('packager-status:running'),
    120_000,
    'Metro',
  );
}
// Build the JavaScript bundle once so the first flow does not wait on it.
console.log(`test:ui: preparing the ${options.platform} bundle…`);
const warm = await reachable(
  `http://127.0.0.1:${metroPort}/index.bundle?platform=${options.platform}&dev=true&minify=false`,
  600_000,
);
if (!warm?.ok) console.warn('test:ui: bundle warm-up failed; the first launch may be slow.');

if (options.platform === 'android') reversePorts(options.device);

const output = join(root, 'build', 'maestro', new Date().toISOString().replaceAll(':', '-'));
mkdirSync(output, { recursive: true });
const args = [
  'test',
  '--platform',
  options.platform,
  ...(options.device ? ['--device', options.device] : []),
  '-e',
  `FIXTURE_PORT=${fixturePort}`,
  '-e',
  `METRO_PORT=${metroPort}`,
  '--format',
  'JUNIT',
  '--output',
  join(output, 'report.xml'),
  '--test-output-dir',
  output,
  ...options.flows,
];
console.log(`test:ui: maestro ${args.join(' ')}`);
const run = spawn(maestro, args, { cwd: root, env, stdio: 'inherit' });
const code = await new Promise((done) => run.once('exit', (status) => done(status ?? 1)));
cleanup();
console.log(`test:ui: artifacts in ${output}`);
process.exit(code);
