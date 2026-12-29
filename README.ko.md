# 펀 에디터 (Fun Editor)

[English](README.md) · **한국어**

펀 에디터는 Apple Silicon Mac과 Windows x64에서 텍스트, Markdown, SFTP 파일을 편집하는 네이티브 앱입니다. 한 창에서 폴더를 탐색하고 문서를 미리 보며 서버 파일을 수정할 수 있습니다. 로컬 파일은 계정이나 인터넷 연결 없이도 편집할 수 있습니다.

[사용 안내](docs/usage.md#시작하기) · [기여 방법](CONTRIBUTING.md) · [보안 제보](SECURITY.md) · [브랜드 안내](BRANDING.md)

## 설치하기

[Funiz 공식 제품 페이지](https://labs.funiz.com/services/fun-editor/)에서 앱을 내려받거나 [소스에서 직접 빌드](#소스에서-빌드하기)할 수 있습니다. 개발 브랜치에는 스토어에 아직 배포되지 않은 기능이 포함될 수 있습니다.

- 여러 폴더를 한 번에 탐색합니다. 파일을 한 번 클릭하면 미리 보고, 두 번 클릭하면 탭을 열린 상태로 유지합니다.
- Markdown 원문과 미리보기를 나란히 보고 목차로 이동합니다. Mermaid 다이어그램과 LaTeX 수식은 오프라인에서도 표시됩니다.
- SSH 프로필을 추가해 SFTP 파일을 탐색합니다. 새 프로필은 읽기 전용으로 시작하며, 쓰기를 허용한 연결에서는 셸 탭도 열 수 있습니다.
- 시스템 언어 설정에 따라 한국어 또는 영어로 표시됩니다.

새 SSH 서버에 연결하기 전에 관리자에게 서버 지문을 확인하세요. 저장 전 마지막 충돌 검사와 파일 교체 사이에 다른 사용자가 파일을 변경할 수 있습니다. 원격 파일의 미저장 내용은 앱을 다시 열어도 복구되지 않으므로 종료 전에 저장하세요. 자세한 내용은 [SFTP 연결과 저장](docs/usage.md#sftp-연결과-저장)을 참고하세요.

## 업데이트

앱 시작 직후와 실행 중 24시간마다 [GitHub의 최신 릴리스](https://github.com/donghanee/fun-editor/releases/latest)를 확인합니다. 문서 내용이나 경로는 전송하지 않으며 오프라인에서도 편집할 수 있습니다. **설정 → 앱 → 자동으로 업데이트 확인**을 끄면 **Fun Editor → 업데이트 확인**을 선택할 때만 확인합니다.

새 버전이 있으면 하단 상태 표시줄에 버전이 표시됩니다. 버전을 누르면 직접 설치한 경우 GitHub에서 해당 운영체제용 설치 파일을 내려받고, 스토어에서 설치한 경우 Mac App Store 또는 Microsoft Store의 펀 에디터 페이지가 열립니다. 스토어에는 새 버전이 늦게 올라올 수 있습니다. 설치 파일은 자동 실행하지 않습니다.

## 소스에서 빌드하기

[rustup](https://rustup.rs/)과 아래 도구를 설치하세요. 프로젝트에서 Rust 1.100.0을 자동으로 선택합니다. 첫 빌드에서는 의존성을 내려받습니다.

| 운영체제 | 필요한 도구 |
| --- | --- |
| macOS (Apple Silicon) | Xcode, Command Line Tools, Perl, Metal 툴체인 |
| Windows x64 | Rust MSVC 툴체인, Windows SDK를 포함한 Visual Studio C++ 빌드 도구, Git, Strawberry Perl, NASM |

저장소 최상위 폴더에서 다음 명령을 실행하면 앱을 빌드하고 이 안내 문서를 엽니다. 서명 인증서는 공식 배포 시에만 필요합니다.

```sh
cargo build --locked --release
cargo run --locked --release -- ./README.ko.md
```

실행 파일은 macOS에서 `target/release/funiz-editor`, Windows에서 `target\release\funiz-editor.exe`입니다. 기존 편집기 데이터와 분리해 실행하려면 `FUNIZ_EDITOR_DATA_DIR`에 새 폴더의 절대 경로를 지정하세요. 이 설정은 편집기 데이터만 분리합니다. 원격 작업을 테스트할 때는 별도의 임시 환경을 사용하세요.

## 라이선스와 출처

펀 에디터는 PRRPCHT와 기여자들이 만든 [Fulgur v1.0.0](https://github.com/fulgur-app/Fulgur/tree/052bf5cfbffe1258d18cfe7f1f5eae4ea1ff5edd)을 수정한 프로젝트로, Funiz가 독립적으로 관리합니다. 내부 Rust 라이브러리 이름은 `fulgur`를 유지합니다.

펀 에디터는 [Apache-2.0](LICENCE)으로 배포합니다. 원작자와 변경 사항은 [NOTICE](NOTICE), 함께 배포하는 구성 요소는 [제3자 라이선스 고지](docs/licenses.md), 이름과 로고 사용은 [브랜드 안내](BRANDING.md)를 참고하세요.

[원본 프로젝트 기준 버전](docs/upstream-baseline.md) · [0.1.0 검증 기록](docs/acceptance.md) · [초기 개발 계획](docs/development-plan.md)
