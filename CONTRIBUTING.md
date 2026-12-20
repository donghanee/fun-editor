# Contributing to Fun Editor / 기여 방법

This guide adapts the Fulgur contribution guide for Fun Editor. We welcome reports, documentation fixes, translations and tested patches in English or Korean.

## Before you start

1. Read [SECURITY.md](SECURITY.md) for sensitive issues. Use a public issue only for problems you can describe safely with sample data.
2. Start from `main`. Keep a change focused and include the steps to reproduce a bug, the OS and the app version. For a major feature, explain the use case before starting a large patch.
3. Follow the [build instructions](README.md#build-from-source). Install OpenSSH `ssh-keygen` for disposable test keys, Python 3.11+ for the notice check and Docker for the optional two-server fixture.

## Development

Keep local editing offline. Avoid network calls on startup and unsolicited remote reconnections. Keep English and Korean UI strings in sync. Follow rustfmt and existing Rust conventions. Handle user input and filesystem failures without panicking or exposing credentials in logs. Preserve unsaved edits on error. Only run SSH/SFTP tests against disposable fixtures.

Use temporary directories and invented data in tests. Redact personal paths, user names, host names and file contents in screenshots and logs. Review generated code and its provenance just as carefully as handwritten code.

## Checks

Run the same checks as the macOS CI job from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
```

For SSH changes, run `./scripts/test-sftp.sh` on a system with Docker, OpenSSH and OpenSSL. It creates two loopback servers and ephemeral credentials. Do not point tests at a real host. For any user-visible change, check both languages and include a description or sanitized screenshot.

For dependencies, assets or changes to upstream files, follow the [notice checks](docs/licenses.md). Use a [GitHub noreply address](https://docs.github.com/en/account-and-profile/setting-up-and-managing-your-personal-account-on-github/managing-email-preferences/setting-your-commit-email-address) if you want to keep your personal email out of Git history.

## Pull requests

Target `main` and describe what changed, why, which tests ran and any platform you could not verify. Use a concise commit subject such as `fix(ssh): keep remote edits after a failed save`. Do not include signing material, installation packages or generated license output. Retain Fulgur notices and add a prominent change notice to every newly modified upstream file. For Rust files use the following header.

```rust
// Modified for Fun Editor. Original Fulgur license and notices apply.
```

Only submit work you have the right to contribute. Unless explicitly stated otherwise, intentional contributions are offered under [Apache-2.0, section 5](LICENCE). Keep third-party licenses and credits with any borrowed material.

## 한국어

한국어로 이슈와 PR을 작성해도 됩니다. 민감한 문제는 [비공개 보안 제보](SECURITY.md)를 이용하세요. 일반 이슈에는 운영체제, 앱 버전과 예제 데이터로 재현하는 과정을 적어 주세요.

`main`에서 작업을 시작하고 PR 대상도 `main`으로 지정하세요. 로컬 편집은 오프라인으로 유지하고 한국어와 영어 UI를 함께 수정하세요. 원본 파일을 수정할 때는 기존 고지를 보존하고 위와 같이 변경 사실을 표시하세요. 제3자 자료는 출처와 이용 조건을 확인해 주세요.

위의 네 가지 검사를 실행하고 결과와 확인하지 못한 환경을 PR에 적어 주세요. 테스트용 임시 키에는 OpenSSH의 `ssh-keygen`이 필요합니다. SSH 변경은 Docker에서 `./scripts/test-sftp.sh`로 확인하세요. 운영 서버와 실제 인증정보를 사용하지 마세요. 개인 경로, 토큰, 로그 원문, 서명 파일과 설치본은 커밋에서 제외하세요.
