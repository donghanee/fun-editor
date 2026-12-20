# Fun Editor

A native text, Markdown and SFTP editor for Apple Silicon Macs and Windows x64 PCs. Open a folder, preview a document and edit a server file in one window. Local editing runs offline without an account.

[한국어](#한국어) · [User guide](docs/usage.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Branding](BRANDING.md)

## Get Fun Editor

Find official downloads on the [Funiz product page](https://labs.funiz.com/en/services/fun-editor/). You can also [build from source](#build-from-source). The development branch may contain changes that have not reached the stores yet.

- Browse multiple folders, preview a file with one click and keep it open with a double-click.
- Read Markdown alongside its source, follow the table of contents and render Mermaid diagrams and LaTeX offline.
- Add an SSH profile to browse SFTP files. Profiles start read-only. A writable profile also supports interactive shell tabs.
- Switch between Korean and English through your system language settings.

Before accepting a new SSH host, verify its fingerprint independently. Save remote edits before quitting. The editor checks for conflicts, but another writer can change a file between the final check and replacement. See the [connection and recovery notes](docs/usage.md#english).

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

## 한국어

펀 에디터는 Apple Silicon Mac과 Windows x64에서 텍스트, Markdown, 서버 파일을 한 창에서 다루는 네이티브 편집기입니다. 로컬 편집에는 계정이나 인터넷 연결이 필요 없습니다. 시스템 언어에 따라 한국어 또는 영어로 표시됩니다.

[공식 다운로드](https://labs.funiz.com/services/fun-editor/) · [사용 안내](docs/usage.md#시작하기) · [기여 방법](CONTRIBUTING.md) · [보안 제보](SECURITY.md) · [브랜드 안내](BRANDING.md)

- 여러 폴더를 열고 한 번 클릭해 미리 보거나 두 번 클릭해 탭을 열린 상태로 유지합니다.
- Markdown 원문과 미리보기를 나란히 보고, 목차로 이동하거나 Mermaid와 LaTeX를 오프라인으로 표시합니다.
- SSH 프로필은 읽기 전용으로 시작합니다. 쓰기 가능한 연결에서는 셸 탭도 열 수 있습니다.

새 서버 지문은 관리자에게 확인하세요. 마지막 충돌 검사와 교체 사이에 다른 사용자가 파일을 바꿀 수 있습니다. 원격 탭의 미저장 내용은 재실행 후 복구되지 않습니다.

직접 빌드하려면 [rustup](https://rustup.rs/)과 운영체제별 [빌드 도구](#build-from-source)를 설치한 뒤 위 명령을 실행하세요. 첫 빌드는 의존성을 내려받으며 개인 서명 인증서는 필요 없습니다. 개발 브랜치와 스토어 버전의 기능이 다를 수 있습니다.

## License and origin / 라이선스와 출처

Funiz maintains Fun Editor independently. This project modifies [Fulgur v0.15.0](https://github.com/fulgur-app/Fulgur/tree/50910d90d9d023749b3ce5123ad1834139c34c6e) by PRRPCHT and contributors. The internal Rust library is still named `fulgur`.

Fun Editor is distributed under [Apache-2.0](LICENCE). See [NOTICE](NOTICE) for attribution, [third-party notices](docs/licenses.md) for bundled components and [branding](BRANDING.md) for names and marks.

펀 에디터는 Fulgur v0.15.0을 수정해 Funiz가 독립적으로 관리합니다. [Apache-2.0](LICENCE)을 적용하며 원본과 제3자 자료의 [고지](NOTICE)를 유지합니다.

[Upstream baseline](docs/upstream-baseline.md) · [Historical 0.1.0 checks](docs/acceptance.md) · [Original development plan](docs/development-plan.md)
