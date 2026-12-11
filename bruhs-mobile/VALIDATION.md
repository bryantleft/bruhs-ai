# Native companion acceptance

## Verified on December 10, 2026

The arm64 Rust app ran on an iPhone 17 simulator using iOS 26.5. The simulator opened a pairing URL, displayed the host's origin for confirmation, stored the credential in Keychain and opened the host's thread list.

The synthetic host recorded one approval and one subsequent prompt. In a separate run it interrupted the approval response after reserving the command. The native client recovered the reservation, retried the same ID, sequence and body, and the host dispatched the approval once. A draft survived process termination, reopening the thread and the approval. Sending the draft produced one new message. Revoking the pairing cleared the transcript.

On the iPhone simulator, an owner submitted a task message and received a malformed response. The app preserved the draft and fetched the task. Acknowledging the result sent no additional request. The owner form exposed the worktree base and the shared-folder warning. A guest saw the proposal controls and submitted one proposal.

An iPad simulator showed two pending Edit requests with different file arguments. Activating the second approval removed only its request from the host. On the iPhone at the accessibility-extra-large text setting, Allow, Deny, the prompt and Send all fit inside the 402 by 874 point viewport. The software keyboard remained offscreen in both the companion and a separate UIKit text field, so the keyboard-visible layout still needs a device check.

The UIKit accessibility tree exposed the thread heading, message bodies, approval tool and arguments, Allow and Deny, the prompt field and Send. Inspection caught a duplicate heading ID that crashed the debug build and a device-pixel conversion that gave controls incorrect bounds. The corrected build passed the thread walkthrough. A separate macOS capture caught a missing font renderer in the standalone development build. The corrected capture shows the connection heading, input and button labels.

The Rust iPhone simulator app also paired with the Rust desktop fixture over HTTPS, answered its structured question, approved the pending request and displayed the expected diff. This run used the simulator trust store and a short-lived localhost certificate. The fixture separately exercised receipt replay and transcript reads. Its durable-task endpoint applied an interrupted command once and accepted a guest proposal. Rust client tests cover malformed responses, credentials and request scoping, task uncertainty, cancellation, attachment identity, recovery and interrupted secure-store writes. The Android client and device-service stub cross-compiled using the NDK. The Expo reference passed its tests, type checking and iOS export.

The workspace quick gate passed formatting, Clippy, WebAssembly, site, Expo, mobile target and benchmark fixture checks. All 29 shared text-input tests passed. The workspace test run aborted after the desktop linked-schedule deletion fixture timed out. That test passed when run on its own. Earlier runs also saw failures in the worktree, process-reaping and mail-compose tests. Each passed on a later run.

## Release measurements

Both applications were compiled in release mode for arm64. Both passed strict code-signature verification with the same local development identity and production bundle identifier. The Rust bundle was 63.96% smaller. The comparison sums the logical bytes of regular files inside each signed application bundle, excluding symbolic links, the containing archive and debugging symbols.

| Measurement | Expo | Rust |
| --- | ---: | ---: |
| Signed application bundle, bytes | 35,966,303 | 12,963,801 |
| Installed size on the same iPhone | Pending | Pending |
| Cold launch to usable thread list | Pending | Pending |
| Resident memory at the thread list | Pending | Pending |
| Frame times scrolling the same transcript | Pending | Pending |

## Cutover

The device gate includes a real iPhone walkthrough of camera pairing, a prompt and approval, offline dictation, VoiceOver and the software keyboard at large text sizes. Record hardware and OS version with the paired performance runs. Keep the Expo reference while this gate is open.
