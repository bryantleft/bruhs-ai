# Bruhs mobile

Native iOS and Android companion built with Expo 58, React Native and TypeScript. Agents and credentials for providers stay on your computer.

```sh
npm ci
BRUHS_MOBILE_VARIANT=development npm run ios
# With a local Android SDK and emulator/device:
BRUHS_MOBILE_VARIANT=development npm run android
```

Use a local development build; the speech module requires native compilation. Builds use your installed Xcode/Android toolchain. There is no EAS or managed relay configuration.

[Local Android setup and synthetic emulator checks](ANDROID.md) include Android Studio toolchain discovery without changing your shell profile.

Desktop session pairing and durable task tokens are separate connections.

```sh
npm run typecheck
npm test
npm run export:web
```

The web target is a diagnostic preview with memory-only credentials. The mobile app uses native views and device secure storage.

## UI tests (Maestro)

[Maestro](https://maestro.dev) flows in `.maestro/flows/` drive the installed development build from outside, against the synthetic loopback host in `test/host-fixture.mjs`. They cover pairing (pasted link and deep link), the desktop thread and task lists, offline and reconnect, a revoked device, changed scopes, and the two interrupted receipts (`native-pending-once` with a restart, `task-malformed-once`). Each flow resets the fixture through `/__fixture/state` and starts the app with cleared data, so any flow can run alone.

Requirements: Maestro (`curl -fsSL "https://get.maestro.mobile.dev" | bash`, installs to `~/.maestro`), Java 17 or newer (`JAVA_HOME`, `/usr/libexec/java_home`, Android Studio's bundled JBR or Homebrew `openjdk` are found automatically; the macOS `/usr/bin/java` stub is not a JDK), and a booted simulator or emulator with the development build installed.

```sh
# iOS: build and install the development client on a booted simulator once
BRUHS_MOBILE_VARIANT=development npm run ios
npm run test:ui

# Android: build and install on a running emulator once
BRUHS_MOBILE_VARIANT=development npm run android
npm run test:ui -- --platform android

# One flow, or a specific device
npm run test:ui -- --device <udid-or-serial> .maestro/flows/04-offline-reconnect.yaml
```

`npm run test:ui` starts the fixture on `127.0.0.1:18441` and Metro on port 18444 (`BRUHS_FIXTURE_PORT`, `BRUHS_UI_METRO_PORT`), points the development client at that Metro, runs the flows and stops both. On Android it also runs `adb reverse` for both ports, because the app accepts plain HTTP only on literal loopback addresses. Reports and screenshots go to the ignored `build/maestro/<time>/`. The flows find controls by `testID`; keep those IDs when changing the UI. Nothing runs these flows automatically.
