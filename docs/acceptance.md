# Funiz Editor 0.1.0 acceptance

These historical results concern the original release archive. They do not describe the current branch. The Apple Silicon build was tagged `funiz-v0.1.0` at `88d8e46355f81ee0c3a8c4048b4ab09df665a1fe`. The DMG is 31,252,105 bytes. Its SHA-256 is `263f457617c2a6d7297b6103a5a244c534efdcafd030ecd119cc90b8bf9ce9f7`.

## Functional and installation checks

| Area | Exercised | Result |
| --- | --- | --- |
| Build | Rust 1.100.0, locked dependencies, formatting, all-target/all-feature Clippy with warnings denied, all-feature tests and release build | 1,745 default tests passed. Separate fixture runs passed the seven macOS Keychain tests and one two-server SFTP test. Two documentation examples are marked ignored. |
| Editor | Apple Korean two-set composition, backspace, selection replacement, Korean/ABC switching, undo, cursor movement and save | The native app wrote exactly `한글\na`, `가\n` and `가x` at successive checkpoints. The file-operation suite also tested encoding and line-ending round trips. |
| Explorer and recovery | Two roots, a Korean filename with a space, duplicate CLI arguments, an additional directory containing 10,000 files, saving and external changes, protected tab and session restore | The existing process opened one tab for duplicate requests. It retained an external edit during the next save and preserved the protected file. A clean quit and relaunch restored the workspace, tabs and cursor. |
| SFTP | Two isolated OpenSSH servers, the same absolute path on each, three authentication methods and an explicit conflict retry | The target alone changed. Cancellation, disconnected sessions, full storage and denied permissions preserved file contents. The successful replacement retained mode 0640. Host-key and stale-result paths are covered separately by Rust tests. |
| Markdown | Native source/preview/split, contents navigation, tasks, fenced code, table, external update and resource filtering | The screenshot shows the local workspace after a clean document was edited externally. Code highlighting and the copy control updated in the open preview. |
| Distribution | App and DMG signatures, hardened runtime, Apple notarization, stapled tickets, SHA-256 and installed launch | A fresh macOS 15 runner downloaded the private release, verified both tickets and Gatekeeper assessments, copied the app off the mounted image, launched it and found its test document in the new session database. |

[Native workspace screenshot](images/workspace-preview.png)

## Release measurements

Apple M4, 24 GB, local SSD, macOS 27.2.1. The table uses nearest-rank p95 over 20 trials except for the idle samples. The OS file cache stayed warm between processes. Startup trials used a fresh process and the input-readiness trials also used a fresh profile. A posted key was counted only when its character was recovered from the initially empty window's session buffer. The very first window-visibility trial took 1,827 ms for Funiz and 4,449 ms for upstream.

| Measurement | Funiz | Fulgur v0.15.0 | Initial target |
| --- | ---: | ---: | ---: |
| Process launch to visible window | 350 ms | 799 ms | — |
| Process launch to accepted input in an empty window | 426 ms | — | 1,000 ms |
| Existing instance, 100 KiB Rust file | 69 ms | — | 150 ms |
| Existing instance, 1 MiB Rust file | 105 ms | — | 500 ms |
| Existing instance, 50 MiB + 1 byte of text | 293 ms | — | 3,000 ms |
| 100 KiB Markdown to first rendered heading | 105 ms | — | 500 ms |
| Posted input to displayed glyph, 60 samples/s | 39 ms | 40 ms | 33 ms |
| Posted input to displayed glyph, 120 samples/s | 34 ms | 36 ms | — |
| Median idle RSS | 107.42 MiB | 106.95 MiB | 150 MB |
| Mean idle CPU | 0.0% | 0.002% | 1% |

The code-file timer starts before a second CLI process and stops when the primary window title names the file. Highlighting was enabled for Rust. The timer does not isolate background parsing completion. The Markdown probe alternated a text buffer and distinct 102,400-byte documents in preview-first mode, and matched the rendered heading pixels. The input probe compared the text region on a 120 Hz display using ScreenCaptureKit's WindowServer display timestamp. The 60-sample measurement includes compositor sampling. The idle probes denied outbound connections and access to the normal profile, waited 30 seconds, and sampled process RSS and CPU once per second for 60 seconds. RSS is distinct from memory footprint.

The release owner accepted the measured **39 ms** input p95 specifically for 0.1.0 on 2026-11-30. The original 33 ms target remains the comparison point for subsequent work. The table leaves upstream values empty where no equivalent timed run was taken.

## Scope and known limits

- The bundle declares macOS 12. Native installation and launch were verified on macOS 15 and 27.2.1. macOS 12–14 and Intel builds have no release test results here.
- SSH secrets are remembered only through an explicit Keychain choice. Check an unfamiliar fingerprint independently. The app blocks a changed host key. Server replacement requires a verified new key in the user's OpenSSH trust store.
- The final remote hash check and atomic rename are separate SFTP operations. Another writer can change the file between them. Complex proxy configurations and automatic remote image loading are outside this release. Save dirty remote contents before quitting.
- Session recovery after abrupt termination uses the last committed snapshot. Buffer snapshots are debounced by 1.5 seconds. Normal quit writes the session.
- The editor includes Korean and English controls. Some inherited diagnostic messages remain in English. Optional later viewers and other desktop platforms are outside the macOS MVP.

The local regression scripts are `scripts/test-workspace.swift`, `scripts/test-ime.swift` and `scripts/test-sftp.sh`. Run the Swift scripts with the installed app bundle as their sole argument.
