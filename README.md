# Fun Editor

**English** · [한국어](README.ko.md)

A native text, Markdown and SFTP editor for Apple Silicon Macs and Windows x64 PCs. Open a folder, preview a document and edit a server file in one window. Local editing runs offline without an account.

[User guide](docs/usage.md#english) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Branding](BRANDING.md)

## Get Fun Editor

Find official downloads on the [Funiz product page](https://labs.funiz.com/en/services/fun-editor/). You can also [build from source](#build-from-source). The development branch may contain changes that have not reached the stores yet.

- Browse multiple folders, preview a file with one click and keep it open with a double-click.
- Read Markdown alongside its source, follow the table of contents and render Mermaid diagrams and LaTeX offline.
- Add an SSH profile to browse SFTP files. Profiles start read-only. A writable profile also supports interactive shell tabs.
- Switch between Korean and English through your system language settings.

Before accepting a new SSH host, verify its fingerprint independently. Save remote edits before quitting. Unsaved remote edits cannot be recovered on relaunch. The editor checks for conflicts, but another writer can change a file between the final check and replacement. See the [connection and recovery notes](docs/usage.md#english).

## Updates

Fun Editor checks the [latest GitHub release](https://github.com/donghanee/fun-editor/releases/latest) shortly after startup and every 24 hours while running. The check sends no document content or paths. Local editing works offline. Turn off **Settings → Application → Automatically check for updates** to check only when you choose **Fun Editor → Check for updates**.

When a newer version is available, click its version in the bottom bar. Direct installations open the matching GitHub download. Store installations open Fun Editor in the Mac App Store or Microsoft Store. Store availability can lag behind GitHub. The editor never runs an installer automatically.

## Build from source

Install [rustup](https://rustup.rs/). The repository selects Rust 1.100.0. The first build downloads dependencies. Running a local editor session does not require a network connection.

| Target | Prerequisites |
| --- | --- |
| macOS, Apple Silicon | Xcode with Command Line Tools, Perl and a working Metal toolchain |
| Windows x64 | Rust MSVC toolchain, Visual Studio C++ Build Tools with the Windows SDK, Git, Strawberry Perl and NASM |

From the repository root run the following commands to build and open this file. Signing credentials are only needed for official distribution.

```sh
cargo build --locked --release
cargo run --locked --release -- ./README.md
```

The executable is `target/release/funiz-editor` or `target\release\funiz-editor.exe`. To try the app with separate state, set `FUNIZ_EDITOR_DATA_DIR` to a new absolute directory. This separates editor data only. Use a disposable environment for remote tests.

## License and origin

Funiz maintains Fun Editor independently. This project modifies [Fulgur v1.0.0](https://github.com/fulgur-app/Fulgur/tree/052bf5cfbffe1258d18cfe7f1f5eae4ea1ff5edd) by PRRPCHT and contributors. The internal Rust library is still named `fulgur`.

Fun Editor is distributed under [Apache-2.0](LICENCE). See [NOTICE](NOTICE) for attribution, [third-party notices](docs/licenses.md) for bundled components and [branding](BRANDING.md) for names and marks.

[Upstream baseline](docs/upstream-baseline.md) · [Historical 0.1.0 checks](docs/acceptance.md) · [Original development plan](docs/development-plan.md)
