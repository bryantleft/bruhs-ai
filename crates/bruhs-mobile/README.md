# Bruhs mobile

The iOS companion uses Rust, GPUI and the same Bruhs widgets as the desktop. It connects to an existing Bruhs computer. The computer owns the agent session and runs approved work.

## Run locally

From the repository root, run the following on a Mac with Xcode, its Metal toolchain and an iOS Simulator runtime installed.

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
scripts/mobile-ios.sh sim
```

Set `SIMULATOR_UDID` to choose a simulator. The script builds, installs and launches the app, then writes a screenshot in the Cargo target directory under `mobile-ios`. For a phone-sized macOS development window, run `cargo run -p bruhs-mobile`.

```sh
scripts/mobile-ios.sh archive
scripts/mobile-ios.sh device <paired-iphone-identifier>
```

The device build uses an installed development provisioning profile and its matching identity. Set `BRUHS_MOBILE_PROFILE` to select a particular profile. Install `cargo-about` to generate the bundled notices for the iOS dependency graph. The release archive is `target/mobile-device/Bruhs.xcarchive` by default. The archive includes a matching arm64 dSYM with Rust line tables. Keep each uploaded archive for crash symbolication. The bundled executable includes the fonts. Xcode distribution and store upload are separate operations.

## Internal TestFlight

Create an iOS app record in App Store Connect for `dev.bruhs.mobile`. Use the same Xcode toolchain that built the device archive and install ImageMagick for the app icon. The export uses your signed-in Xcode account or the team API key specified by `ASC_KEY_PATH`, `ASC_KEY_ID` and `ASC_ISSUER_ID`.

```sh
python3 scripts/mobile-testflight.py target/mobile-device/Bruhs.xcarchive target/internal-testflight
```

The command writes a distribution-signed `Bruhs.ipa` configured for internal testing. Add `--upload` to send a build to App Store Connect. For a subsequent build, pass a new number with `--build-number`. After Apple processes it, assign the build and your tester account to an internal TestFlight group.

## Pair and test

On a new phone, open **Threads → Connect a computer**, then scan the QR code or paste the pairing link from Bruhs desktop. You can also open the link directly on the phone. Check the displayed origin, then tap **Pair**. The next launch reopens your last connection. Use **Connections** in the thread list to switch computers. Desktop pairing and durable-task connections have separate credentials and permissions. The Rust app uses its own Keychain service. Pair again when switching from Expo.

Search by thread title, project or status. Pin a thread from its header to keep it at the top on this phone. **New thread** opens a desktop-owned thread with an optional GitHub repository and requires linked-draft access. Add quotes or UTF-8 text files to a reply. When disconnected, **Queue reply** saves it on the phone. Delivery resumes when the app is in the foreground with permission from the paired computer. Check **Outbox** for queued or rejected replies.

For a standalone HTTPS desktop on a development simulator, use the repository's loopback fixture. The certificate is for localhost. Use a disposable simulator for this test.

```sh
SIMULATOR_UDID=<booted-simulator-id> scripts/mobile-fixture.sh
```

The script uses OpenSSL to issue a two-day localhost certificate, deletes the signing key and installs the public test CA on the selected simulator. Paste the printed one-use link into the companion. The fixture uses the desktop pairing, scope and receipt implementation with an in-memory conversation, approval, question and diff. Relaunch the fixture to get a fresh offer and conversation. The fixture also prints a loopback task address and separate, temporary owner and guest credentials. Pass `--multi-select` to include both a radio question and a checkbox question in the conversation. Pass `--interrupt-first-task` to apply the first task command and interrupt its response. The app should retain the draft and wait for manual review.

```sh
cargo test --locked -p bruhs-mobile-client
scripts/mobile-targets.sh
```

The target checks compile the iOS UI and the Android client and device interfaces when those Rust targets are installed. Android additionally needs an NDK compiler. Android UI and hardware acceptance are deferred.

## Device acceptance

Keep the Expo reference through the iPhone comparison. Install each release build on the same phone, pair with the same host and use the same transcript. Record installed size, cold launch to the usable thread list, memory footprint at that list and frame times during the same scroll. Also exercise the camera, file and photo selection, offline speech, and VoiceOver with the software keyboard and large type. Simulator checks and archive bundle sizes are recorded separately from measurements on a phone.
