# Fun Editor — 제품 개발 계획서

> 초기 설계 기록입니다. 현재 개발 브랜치는 `main`입니다. 설치와 빌드는 [한국어 README](../README.ko.md), 참여 방법은 [기여 안내](../CONTRIBUTING.md)를 참고하세요. 아래의 초기 브랜치 생성 절차와 배포 계획은 현재 운영 지침이 아닙니다.

- 문서 버전: v1.0 (개발 착수용)
- 작성일: 2026-11-29
- 제품명: **Fun Editor**
- 슬로건(안): **Fast. Light. Anywhere.**
- 기반 프로젝트: [Fulgur](https://github.com/fulgur-app/Fulgur), Apache-2.0
- 기준 버전(권장): [Fulgur v0.15.0](https://github.com/fulgur-app/Fulgur/releases/tag/v0.15.0), 릴리스 페이지에 표시된 커밋 `50910d9` (전체 SHA는 실제 clone 후 기록)
- 목표: 개발자가 텍스트, 코드, Markdown, 로컬/SSH 파일을 즉시 열고 읽고 수정하는 경량 네이티브 데스크톱 애플리케이션

> 이 문서는 구현 지시 및 인수 기준이다. 원본의 공개 README, 릴리스 노트, 태그의 Cargo.toml 및 일부 소스 모듈을 검토해 작성했다. 실제 로컬 빌드, 전체 소스 감사, 성능 측정, SSH 기능 실험은 아직 수행하지 않았다. 기존 지원 기능은 upstream 문서 기준이며, 최종 기능 지원 여부는 Phase 0에서 검증한다. 성능 수치, 일정, 앱 ID, 단축키, OS 우선순위 및 슬로건은 제안값이다.

## 1. 제품 정의

### 1.1 제품 포지셔닝

Fun Editor는 IDE가 아닌 빠른 범용 파일 에디터다. 개발 환경 전체를 열 필요 없이 파일 하나를 즉시 열고, AI가 생성한 Markdown 문서를 읽거나 서버 설정과 로그를 확인할 수 있어야 한다.

**제품 가치**

- Fast: 실행, 파일 열기, 입력, 검색, 미리보기 응답이 빠르다.
- Light: Rust + GPUI 네이티브 구조를 유지한다. Electron이나 상시 실행되는 웹 런타임을 도입하지 않는다.
- Anywhere: 로컬과 SSH/SFTP 파일을 하나의 탐색기 및 편집 경험으로 제공한다.
- Safe: 자동 덮어쓰기, 인증 정보 노출, 원격 파일 충돌 및 세션 복원으로 인한 데이터 손실을 방지한다.
- Offline: 로컬 기능은 계정, 서버, 인터넷 연결 없이 동작한다.

### 1.2 사용자 시나리오

| 시나리오 | 기대 경험 |
|---|---|
| AI 개발 에이전트가 만든 README.md, 설계서, AGENTS.md 확인 | Finder/CLI에서 열고 즉시 문서 모드로 읽기, 변경 시 자동 갱신 |
| 서버의 Nginx, Docker, Kubernetes YAML 설정 수정 | 저장된 SSH 호스트 선택 → 폴더 탐색 → 편집 → 안전한 저장 |
| 로컬 프로젝트의 파일 여러 개 수정 | 폴더 열기 → 트리에서 선택 → 다중 탭 편집, 검색 |
| 로그 파일 및 CSV 확인 | 해당 확장자에 맞는 전용 모드 선택 |
| 중요한 운영 서버 파일 확인 | 연결별 읽기 전용 기본값, 명시적 편집/저장, 충돌 감지 |

### 1.3 지원 플랫폼 및 배포

- MVP: macOS Apple Silicon (arm64). 최소 OS는 v0.15.0의 지원 범위와 실제 테스트 결과로 확정한다. upstream 릴리스 노트는 macOS 12 이상을 명시하지만 모든 버전을 검증한 것은 아니다.
- macOS Intel: 빌드 및 테스트 장비 확보 후 지원 여부 결정.
- Windows x64/Linux x64·arm64: 후속 릴리스. 이식성을 유지하고 macOS 기능은 `cfg`로 분리한다.
- 배포: 서명·공증한 macOS DMG → Homebrew Cask. App Store는 초기 요구사항에 포함하지 않는다.
- 별도 백엔드, 회원가입, 광고, AI API 호출, 클라우드 종속 기능은 MVP에 포함하지 않는다.

## 2. 기반 코드 분석 및 포크 전략

### 2.1 확인된 upstream 구성

다음 내용은 v0.15.0 태그의 공개 소스와 릴리스 설명에서 확인한 내용이다. 개발 착수 시 동일 태그의 코드 및 락파일을 기준으로 재확인한다.

| 영역 | upstream 구성 | Fun Editor 전략 |
|---|---|---|
| UI | Rust + GPUI Kit (`gpui-kit` 0.9.1) | 유지, 레이아웃 및 UX 확장 |
| 툴체인 | Rust 1.100, Edition 2024 | 기준 버전 고정 |
| 문법 | Tree-sitter 및 arborium grammars | 기존 등록 언어 유지 |
| 편집 버퍼 | Ropey (upstream에서 고정한 beta 버전) | 대체하지 않음 |
| Markdown | GPUI Kit 렌더러 및 `markdown` crate | 기존 렌더링 경로 확장 |
| SSH | `ssh2` + vendored OpenSSL, `ssh-key` | 기존 인증/파일 작업 재사용, 프로필 및 저장 안전성 보강 |
| 파일 감지 | `notify` | 로컬 변경 감지 유지 |
| 상태 저장 | `rusqlite` | 기존 DB 활용 및 마이그레이션 |
| 인코딩 | `chardetng`, `encoding_rs` | 한국어 인코딩 검증 |
| 비밀정보 | `keyring-core`, OS 키체인 | 유지, SSH 프로필 비밀정보 분리 |
| 패키징 | `cargo-packager`, 기존 CI·서명 스크립트 | Fun Editor 전용 메타데이터와 배포 경로 |

원본 기능 중 유지할 범위: 텍스트 편집, 다중 탭/윈도우, Undo/Redo, 다중 커서, 문법 강조, 코드 폴딩, 검색, Markdown 미리보기, CSV, 로그, 테마, 읽기 전용 모드, 로컬 파일 감시, 세션 복원, SSH 파일 편집. 원본의 원격 브라우저를 지속적인 사이드바 탐색기로 확장하는 것이 주된 신규 작업이다. 원격 변경 감시, SSH config 및 특정 인증/프록시 기능은 실제 코드와 테스트로 지원 범위를 판정한다.

### 2.2 저장소 생성

기존 포크 또는 저장소가 없다면 아래 순서를 사용한다. `origin` 주소는 실제 생성한 빈 저장소로 변경하고, 사용자가 이미 만든 저장소가 있으면 해당 저장소를 우선한다.

```bash
git clone https://github.com/fulgur-app/Fulgur.git funiz-editor
cd funiz-editor
git remote rename origin upstream
git fetch upstream --tags
git switch -c funiz-main v0.15.0
git rev-parse HEAD
# 위 SHA를 docs/upstream-baseline.md에 기록
git remote add origin git@github.com:<OWNER>/funiz-editor.git
git push -u origin funiz-main
```

`funiz-main`은 독립 제품 개발 브랜치로 삼는다. 빈 신규 저장소의 기본 브랜치로 설정할 수 있다. upstream의 태그는 보존하고 Fun Editor 제품 태그는 `funiz-v0.1.0`처럼 별도 네임스페이스를 사용한다. upstream 반영은 별도 통합 브랜치에서 수행하고 테스트 후 병합한다. 주기적으로 upstream 보안 수정과 GPUI 호환성 변경을 확인한다. 모든 의존성을 동시에 최신화하지 않는다.

### 2.3 원본 빌드 검증

macOS에서 Xcode 및 Command Line Tools를 설치한 뒤 아래를 수행한다. Rust 버전 및 도구 설치는 기준 태그의 README와 실제 환경을 확인하고 진행한다.

```bash
rustup toolchain install 1.100.0
rustup override set 1.100.0
cargo build --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
```

원본의 기능과 성능을 변경 전에 기록한다. 빌드/테스트에 기존 실패가 있다면 재현 명령, 로그, 원인 및 해결 방법을 `docs/upstream-baseline.md`에 저장한다. 기존 실패를 새 기능으로 덮거나 테스트를 임의로 삭제하지 않는다. Rust 버전이 설치되지 않거나 태그/락파일이 실제 환경과 맞지 않으면 원인을 보고하고 검증 가능한 버전 조합을 결정한다.

### 2.4 라이선스 및 브랜딩

- upstream의 `LICENCE`, 기존 저작권 및 관련 고지를 보존한다. 수정 파일에는 변경 사실을 눈에 띄게 표시한다. 배포 시 NOTICE가 있다면 적용되는 고지를 함께 제공한다.
- 원본 명칭과 로고는 새 Fun Editor 브랜드로 교체하되 저작권 표시를 브랜드 문자열과 혼동하여 삭제하지 않는다.
- About 화면에 `Based on Fulgur (Apache License 2.0)` 및 원본 GitHub 주소를 표기한다.
- `cargo-about` 등 원본 라이선스 생성 방식을 사용해 `THIRD-PARTY-LICENSES`를 생성하고 패키지에 포함한다. 폰트·아이콘·문법 파일·렌더러·외부 자산도 별도로 검토한다.
- 제품 식별자 제안: `com.funiz.editor` (도메인·Apple 개발자 계정 및 충돌 여부 확인 후 확정). CLI 이름: `funiz-editor`.
- 설정 디렉터리, DB, 로그, 캐시, OS 키체인 서비스명, 파일 연결, 앱 아이콘, 단일 인스턴스 식별자, 알림, 업데이트 주소, 배포 워크플로를 분리한다. Fulgur와 같은 컴퓨터에 설치해도 서로 상태가 섞이면 안 된다.
- Rust 내부 모듈명 `fulgur`은 초기에는 유지해 변경 범위와 upstream 병합 충돌을 줄인다. 일괄 문자열 치환은 금지한다.
- 초기에는 원본 배포/업데이트 서비스, 동기화 연결을 기본 비활성화한다. 사용자가 요청하지 않은 외부 서비스에 파일이나 메타데이터를 전송하지 않는다.
- 신규 로고와 상표 사용, 제3자 라이선스, 상용 배포 조건은 출시 전 별도 확인한다.

## 3. 기능 요구사항 (PRD)

P0: MVP 출시 필수. P1: 1차 개선. P2: 확장 후보. P1/P2는 P0 완료 전 신규 작업을 시작하지 않는 것을 원칙으로 한다. 원본이 이미 제공하는 부가 기능은 회귀가 없으면 유지한다.

### 3.1 P0 — 에디터 및 파일 열기 (ED)

| ID | 요구사항 | 인수 기준 |
|---|---|---|
| ED-01 | 텍스트 파일 생성·열기·저장·다른 이름으로 저장, Finder/드래그앤드롭 지원 | 로컬 파일이 올바른 탭에 열리고 저장한 바이트를 재확인할 수 있음 |
| ED-02 | 다중 탭, 변경 표시, 닫기/종료 시 저장 확인, Undo/Redo, 다중 커서 | 저장하지 않은 변경이 확인 없이 사라지지 않음 |
| ED-03 | 문법 강조, 코드 폴딩, 줄 번호, 자동 들여쓰기, 검색/치환, 줄 이동 | JSON/YAML/Python/TS/JS/Rust/Bash/SQL/Dockerfile/Markdown 등 주요 fixture 통과 |
| ED-04 | UTF-8/BOM/UTF-16, CP949/EUC-KR 파일 읽기와 인코딩 선택, LF/CRLF 보존 | 기존 파일을 변경하지 않고 저장 시 바이트 동일(지원 인코딩/형식). 변환은 명시적으로 확인 |
| ED-05 | macOS 한글 IME | 두벌식 조합·백스페이스·선택 치환·영한 전환·Undo·줄 이동 후 자모 분리/중복 없음 |
| ED-06 | 세션 복원 및 읽기 전용 모드 | 재실행 시 탭/커서 위치를 복원하고, 읽기 전용 탭의 모든 수정/저장을 차단. 복사본 저장은 명시적으로 허용 |
| ED-07 | 대용량 파일 모드 | 50 MB 초과 기준을 upstream에서 확인, 구문 분석·soft wrap·미리보기를 제한하고 UI에 모드 표시. 더 큰 파일은 상한/읽기 전용 또는 명시적 열기 제공 |
| ED-08 | 파일 변경 감지 | clean 상태면 외부 변경 반영, dirty 상태면 reload/keep/compare(최소 reload/keep) 선택. 삭제/이름 변경 시 버퍼 보존 |

### 3.2 P0 — 로컬 파일 탐색기 (FS)

| ID | 요구사항 | 인수 기준 |
|---|---|---|
| FS-01 | 폴더 열기, 사이드바 표시/숨김, 복수 루트 추가/제거 | 로컬 폴더 2개 이상을 탐색기에서 동시에 열 수 있음 |
| FS-02 | 지연 로딩, 폴더 확장/축소, 숨김 파일 토글, 파일/폴더 정렬 | 트리를 확장할 때만 해당 디렉터리 열람; 대규모 폴더에서도 입력/스크롤 비차단 |
| FS-03 | 파일 더블클릭/Enter 열기, 중복 탭 방지, 현재 파일 위치 표시 | 같은 정규화된 파일 ID는 기본적으로 기존 탭 활성화 |
| FS-04 | 파일/폴더 생성, 이름 변경, 경로 복사, 새로고침 | 실패 이유 표시. 삭제는 초기에는 로컬 휴지통만 지원하고 확인 제공; 미구현이면 메뉴 미노출 |
| FS-05 | 즐겨찾기, 최근 파일, 빠른 파일 열기 | 등록한 루트 또는 캐시된 목록에 대해 검색 결과 제공, 전체 디스크 자동 인덱싱 없음 |
| FS-06 | 파일 시스템 이벤트와 열린 탭 동기화 | 이름 변경 시 열린 탭의 경로 갱신 또는 사용자에게 충돌 안내, symlink 순환 방지 |

### 3.3 P0 — SSH/SFTP 파일 탐색기 (SSH)

**중요:** 원격 서버에 Fun Editor 전용 서버 프로세스 또는 에이전트 설치를 요구하지 않는다. 기존 libssh2/SFTP 연결을 우선 활용하고 OpenSSH 설정과의 호환성은 단계적으로 확장한다.

| ID | 요구사항 | 인수 기준 |
|---|---|---|
| SSH-01 | 호스트 프로필: 별칭, host, port, user, 초기 경로, 인증 방식, 읽기 전용 설정 | 여러 호스트의 프로필 저장 및 재접속, 비밀정보 제외 export 정책 |
| SSH-02 | SSH agent, 개인키 및 passphrase, 필요 시 비밀번호 인증 | 테스트 서버에서 지원 방식별 성공 및 실패 검증. 비밀번호/passphrase는 기본 미저장; 저장 선택 시 Keychain |
| SSH-03 | `~/.ssh/config` 가져오기: `Host`, `HostName`, `User`, `Port`, `IdentityFile` 기본 지원 | 정확히 해석하지 못한 설정을 표시하고 조용히 무시하지 않음. `Include`/`Match`/와일드카드/`ProxyJump`는 지원 여부 별도 표시 |
| SSH-04 | 호스트 키 확인 | 새 호스트 fingerprint 확인 및 사용자 동의, 기존 키 변경 시 차단. 명시적 갱신 절차 제공, 무조건 승인 금지 |
| SSH-05 | 사이드바 폴더 탐색, 경로 직접 입력, 즐겨찾기, 새로고침 | 연결 후 폴더를 확장하고 원격 파일 열기; SFTP home의 `~/` 처리, 권한 오류 안내 |
| SSH-06 | 원격 파일 편집 및 안전한 저장 | 저장 성공 응답 후에만 dirty 해제. 연결 단절/권한 부족/디스크 부족 시 원본과 편집 버퍼 보존 |
| SSH-07 | 원격 변경 충돌 감지 | 열린 시점의 버전 토큰과 저장 직전 상태 비교. 불확실/불일치 시 reload/복사본 저장/명시적 덮어쓰기 선택 |
| SSH-08 | 연결 상태 표시 및 재접속 | 로딩/연결/오류/오프라인 상태 표시, 시간 초과와 취소, 오래된 요청의 응답 폐기 |
| SSH-09 | 읽기 전용 및 민감정보 | 운영 연결은 사용자가 읽기 전용으로 지정 가능. 탐색기·에디터·미리보기 체크박스 등 모든 변경 경로에 적용 |
| SSH-10 | 원격 세션 복원 | 시작 시 네트워크 연결 강제 없음. 사용자가 탭을 선택하면 연결/로드. 로드되지 않은 빈 버퍼를 원격 파일에 저장할 수 없음 |

**저장 안전 정책**

1. 로드 당시 파일 상태(크기, mtime, 필요 시 내용 해시 및 권한 등)를 보관한다. mtime/크기만으로 충돌 검출의 완전성을 보장할 수 없으므로 민감한 경우 재읽기 해시를 사용한다.
2. 동일 파일 ID에 대한 동시 저장은 직렬화하고 저장 시점의 버퍼 revision을 함께 기록한다. 저장 중 추가 편집 시 최신 버퍼는 dirty 상태를 유지한다.
3. 가능하면 같은 디렉터리에 충돌하지 않는 임시 파일을 생성하고, 기록 및 서버가 지원하는 flush/fsync를 수행한 뒤 적절한 rename/overwrite 확장을 사용한다. 기존 권한 등 메타데이터 보존 가능 여부 및 symlink 처리도 확인한다.
4. 서버가 필요한 원자적 교체/메타데이터 기능을 지원하지 않는 경우 원본을 삭제 후 교체하거나 묵시적으로 truncate하지 않는다. 안전한 복사본 저장 또는 별도 확인 흐름을 제공한다.
5. 검사와 교체 사이에 외부 쓰기가 발생할 수 있으므로 SFTP만으로 모든 동시 편집 충돌을 제거할 수 없음을 명시한다. 데이터 손실 위험이 있는 경우 자동 재시도/자동 덮어쓰기를 금지한다.
6. 원격 삭제, 대량 이동, chmod, sudo, 쉘 실행, ProxyJump/복잡한 OpenSSH 설정은 초기 필수 범위에 포함하지 않는다. Bastion이 필수인 환경에서는 Phase 0에서 별도 요구사항으로 승격한다. 외부 OpenSSH 사용 시 인자 배열로 실행하며 명령 문자열 합성 및 `ProxyCommand` 자동 실행을 금지한다.

**원격 변경 감지:** 초기에는 포커스 복귀 또는 명시적 새로고침 및 저장 직전 조회를 사용한다. 선택적인 제한 주기 polling은 P1. 로컬 `notify`를 원격에 사용할 수 있다고 가정하지 않는다.

### 3.4 P0 — Markdown 문서 뷰어 (MD)

| ID | 요구사항 | 인수 기준 |
|---|---|---|
| MD-01 | Source / Preview / Split 3개 모드 | 같은 원본 버퍼에 기반하며 모드 전환 시 파일/스크롤 상태 유지 |
| MD-02 | 제목, 목록, 표, 링크, 인용문, fenced code, 체크리스트, 기본 GFM | 테스트 문서에서 구조와 내용이 올바르게 표시; 지원하지 않는 문법은 원문으로 표시 |
| MD-03 | 코드 블록 강조 및 복사, 링크, 이미지, 목차/제목 이동 | 상대 경로가 문서의 실제 로컬/원격 파일 기준으로 해석됨; 목차 선택 시 제목 이동 |
| MD-04 | 라이브 미리보기 및 외부 파일 변경 갱신 | 편집 중 debounce와 revision 검증; clean 파일 외부 변경 시 수동 재열기 불필요 |
| MD-05 | 읽기 모드 가독성 | 최대 콘텐츠 폭, 폰트 크기, 여백, 라이트/다크 모드, 세로 스크롤 |
| MD-06 | 안전한 콘텐츠 | raw HTML/스크립트를 실행하지 않음. 외부 이미지 자동 요청 기본 OFF. 위험 URI scheme 차단; 링크 클릭 시만 외부 브라우저 열기 |
| MD-07 | 에디터와 뷰어 스크롤 연동 | 선택적 동기화 및 제목 단위 이동. 큰 문서에서 무한 이벤트 루프/끊김 없음 |

`.md` 기본 동작은 일반 파일 편집 흐름을 유지하되 설정에서 Preview-first를 선택할 수 있도록 한다. AI 에이전트가 수정하는 파일을 읽기 전용으로 열 수 있다. 로컬/원격 문서의 상대 리소스는 동일 공급자와 명시적 workspace 경계를 적용하고, 민감 경로·외부 이미지 및 예상하지 못한 네트워크 요청을 제한한다. 원격 이미지까지 동일한 방식으로 처리하기 어렵다면 MVP에서는 명시적 열기 또는 미지원 안내를 제공한다.

### 3.5 P1 — 전문 뷰어 및 워크플로

| ID | 기능 | 구현 기준 |
|---|---|---|
| VIEW-01 | Mermaid | flowchart/sequence 우선, 기존 GPUI 내에서 안전한 SVG/이미지 렌더링을 검토. 렌더러는 로컬에서 on-demand 실행, 제한시간/크기, 외부 네트워크 및 HTML 스크립트 차단. 네이티브 경로의 품질/라이선스 검증 후 채택 |
| VIEW-02 | LaTeX 수식 | 인라인/블록 수식, 로컬 안전 렌더러 검증. 실패 시 원문 표시 |
| VIEW-03 | JSON/YAML | pretty print, 유효성 검사 및 접기 가능한 트리. YAML 포맷 시 주석/앵커 손실을 자동 적용하지 않음; 파싱 제한 적용 |
| VIEW-04 | CSV/TSV | upstream 테이블 기능 검증, 정렬/검색/복사, 원본 인코딩/인용부호 보존 |
| VIEW-05 | 로그 | tail, pause/resume, 검색 및 필터. 원격은 별도 SFTP offset polling을 검토하며 회전/truncate 처리와 취소 지원 |
| VIEW-06 | 이미지 | PNG/JPEG/WebP/SVG 등 안전한 렌더링. 최대 해상도 및 디코딩 용량 제한, 원격 파일 on-demand 로딩 |
| VIEW-07 | CLI | `funiz-editor <path>`, `funiz-editor .`, `funiz-editor --read-only <path>`; 인자/경로에 공백·한글 포함 테스트. CLI 설치 방식과 단일 인스턴스 전달 검증 |
| VIEW-08 | SSH 호환성 | 실제 운영 환경 수요에 따라 `ProxyJump`, `Include`, agent 연결, OS 자격증명 연동 개선 |

기존 CSV 및 로그 기능은 P0에서 회귀 검증하고 P1에서 개선한다. P1 렌더러를 위해 전체 UI를 WebView로 전환하지 않는다. 새로운 바이너리/런타임 도입 시 용량·라이선스·보안·실행 지연을 측정하고 채택 여부를 기록한다.

### 3.6 P2 — 확장 후보 및 비목표

- 내장 터미널 (PTY, 로컬/SSH), S3/Cloudflare R2 등 객체 저장소 공급자, 선택적 기기 간 동기화, 파일별 diff, 프로젝트 검색, Windows/Linux 배포 확대.
- S3/R2는 POSIX 파일시스템과 의미가 다르므로 atomic rename, 디렉터리, 권한, 버전 조건부 쓰기를 공급자별 capability로 구분한다.
- 초기에는 LSP 자동완성, 빌드 시스템, 디버거, Git GUI, AI 채팅/에이전트, 플러그인 마켓, 다중 사용자 공동편집을 구현하지 않는다.
- Funiz 계정 또는 외부 AI 서비스는 필수 의존성이 되지 않는다.

## 4. UI/UX 설계

### 4.1 화면 구조

```text
┌─────────────────────── Fun Editor ───────────────────────────┐
│ Explorer   │ README.md × │ config.yaml │ server.log │ Preview │
├────────────┼──────────────────────┬───────────────────────────┤
│ LOCAL      │  Source editor       │ Markdown Preview          │
│ ▾ project  │                      │                           │
│   src/     │  # Fun Editor        │ Fun Editor                │
│   docs/    │                      │ ───────────────────       │
│   README   │  Fast. Light.        │ Fast. Light. Anywhere.    │
│ SSH HOSTS  │  Anywhere.           │                           │
│ ▾ dev      │                      │ Features                  │
│   /etc     │  - Local files       │ • Local files             │
│   /var/log │  - Remote files      │ • Remote files            │
│ ○ prod     │                      │                           │
│ FAVORITES  │                      │                           │
├────────────┴──────────────────────┴───────────────────────────┤
│ SSH: dev · Connected                 UTF-8 · LF · Markdown    │
└───────────────────────────────────────────────────────────────┘
```

- 좌측 탐색기: 로컬 루트, SSH 프로필, 즐겨찾기, 최근 파일. 최초에는 별도 activity bar 없이 단순한 트리를 우선한다.
- 중앙: 탭, 현재 경로(breadcrumb), 편집 영역. 원격 탭은 호스트를 명시하고 읽기 전용/충돌/로딩/dirty 표시를 구분한다.
- 우측: 미리보기 패널(숨김/크기 조절). Preview-only 선택 시 편집 영역 숨김.
- 상태바: 언어, 인코딩, 줄바꿈, 줄/열, 대용량 모드, 활성 파일의 원격 연결 상태.
- 테마: 기존 테마 인프라 유지, 기본 Funiz Light/Dark 추가 검토. OS 테마 자동 연동, 시스템 폰트 및 한글 fallback 검증.
- 키보드 중심: 메뉴와 명령 팔레트에 동일 기능 제공, 탭 순서/포커스/접근성 확인, 아이콘에는 툴팁 제공.

### 4.2 단축키 (macOS, 제안)

| 키 | 기능 |
|---|---|
| Cmd+P | 파일 빠른 열기 |
| Cmd+Shift+P | 명령 팔레트 |
| Cmd+B | 탐색기 토글 |
| Cmd+O | 파일 열기 |
| Cmd+S | 저장 |
| Cmd+Shift+S | 다른 이름으로 저장 |
| Cmd+F | 현재 파일 검색 |
| Option+Z | 자동 줄바꿈 전환 (보기 메뉴와 하단 줄바꿈 버튼에서도 전환 가능) |
| Cmd+Shift+V | Markdown 미리보기 |
| Cmd+K, V | Markdown 분할 모드 |
| Cmd+Shift+R | SSH 연결 선택 |

기존 키맵을 먼저 조사하고 충돌이나 macOS 예약 키가 있으면 변경한다. 특히 Cmd+K, V 같은 chord는 GPUI 지원을 확인한다. 모든 핵심 기능은 메뉴에서도 접근 가능해야 한다.

## 5. 기술 아키텍처

### 5.1 구조

```mermaid
flowchart TB
    UI[GPUI: Explorer / Tabs / Preview / Commands]
    Doc[Document and Tab State]
    Editor[Existing Editor / Ropey / Tree-sitter]
    Preview[Markdown and File Viewers]
    FS[File operations / provider boundary]
    Local[Local filesystem]
    SSH[SFTP session and profile manager]
    Watch[Local watcher / remote refresh]
    State[(Settings and SQLite state)]
    Keys[OS Keychain]
    UI --> Doc
    Doc --> Editor
    Doc --> Preview
    Doc --> FS
    FS --> Local
    FS --> SSH
    Watch --> Doc
    Doc --> State
    SSH --> Keys
```

GPUI UI 스레드는 파일 목록 조회, SFTP, 무거운 파싱, DB I/O 등 blocking 작업을 실행하지 않는다. 기존 GPUI task/executor 및 background worker 패턴을 재사용한다. 새 async runtime을 무조건 도입하지 않는다. 취소/요청 ID/문서 revision 기반으로 오래된 응답을 폐기하고, worker 수와 캐시 용량을 제한한다.

### 5.2 소스 구조와 변경 지점

확인된 기준 태그의 구조 및 신규 변경 후보:

| 경로 | 역할/작업 |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `build.rs` | 패키지, 의존성, 앱 메타데이터 및 빌드 |
| `src/main.rs`, `src/lib.rs` | 앱 진입점, CLI/파일 연결/단일 인스턴스 |
| `src/fulgur/mod.rs`, `content_area`, `render`, `lifecycle` | 기존 윈도우 및 UI 레이아웃 |
| `src/fulgur/files/` | 기존 파일 작업/감시 재사용; 로컬/원격 경계 도입 후보 |
| `src/fulgur/ui/tabs/` | 탭/원본/Markdown 미리보기 상태 |
| `src/fulgur/ui/`, `ui/dialogs/`, `ui/sheets/` | 기존 원격 파일 열기 UI 조사 및 탐색기 연결 |
| `src/fulgur/settings/`, `state`, `shared_state`, `utils` | 기존 모듈의 설정/세션/경로/저장 정책; 실제 파일 형태 확인 |
| `src/fulgur/sync` | 초기 기본 비활성화, 불필요한 연결 시작 경로 차단 |
| `assets/`, `resources/`, `scripts/`, `.github/`, `tests/` | 브랜드·배포·테스트 |

아래는 **새 모듈 후보**이며 실제 upstream 코드 구조와 중복 여부를 확인 후 최소 변경으로 적용한다. 전체 폴더 재편이나 모듈 일괄 개명을 요구하지 않는다.

```text
src/fulgur/
  files/
    provider.rs             # local/remote 공통 작업 경계(필요 시)
    local_provider.rs       # 기존 로컬 I/O 래퍼
    remote_provider.rs      # 기존 SSH/SFTP I/O 래퍼
  ui/
    explorer/               # 공통 트리 상태 및 GPUI 컴포넌트
    ...                     # 기존 tabs, bars, dialogs 유지
  ...                       # SSH profile/state는 기존 모듈에 맞춰 배치
docs/
  upstream-baseline.md
  architecture.md
  security.md
  performance.md
  release-checklist.md
  development-plan.md
```

### 5.3 파일 공급자 경계 설계

서로 다른 파일 위치가 동일한 이름을 가지더라도 혼동하지 않도록 `DocumentId`/`FileLocation`을 사용한다. 기존 탭/경로 모델을 확장할 수 있으면 새 모델을 중복 구현하지 않는다.

```rust
// 개념 코드: 실제 upstream 타입 및 GPUI background task 구조에 맞춰 구현
// 경로 및 오류 타입, 실행/취소 모델은 Phase 0에서 결정한다.
enum FileLocation {
    Local { path: PathBuf },
    Remote { profile_id: ProfileId, path: RemotePath },
}

struct FileVersion {
    size: u64,
    modified_at: Option<SystemTime>,
    content_hash: Option<ContentHash>,
}

// blocking I/O는 worker에서만 호출
trait FileProvider {
    fn list(&self, location: &FileLocation) -> Result<Vec<FileEntry>, FileError>;
    fn stat(&self, location: &FileLocation) -> Result<FileMetadata, FileError>;
    fn read(&self, location: &FileLocation, options: ReadOptions)
        -> Result<ReadResult, FileError>;
    fn save(&self, request: SaveRequest) -> Result<SaveResult, FileError>;
    fn capabilities(&self) -> ProviderCapabilities;
}
```

- `SaveRequest`는 파일 위치, 변경 내용, 기대 version, revision 및 쓰기 정책을 포함한다.
- 공급자별 read-only/atomic replace/rename/list/metadata 등 지원 여부를 capability로 표현한다. 로컬 쓰기와 SFTP 동작을 동일하다고 가정하지 않는다.
- 원격 경로는 서버의 POSIX 경로로 취급한다. Windows의 로컬 `PathBuf` 정규화 규칙을 원격에 적용하지 않는다. symlink는 실제 대상과 교체 위험을 검증한다.
- 연결 세션은 프로필별 재사용, 세션 만료·재연결 정책, 최대 동시 요청 수, I/O timeout 및 취소를 제공한다.
- 복잡한 공통 추상화가 불필요하면 최소한의 `FileLocation`과 공통 controller만 도입한다. 제3의 공급자를 위한 프레임워크를 미리 만들지 않는다.

### 5.4 상태와 비밀정보

기존 SQLite 및 설정 파일을 재사용하고 additive schema migration을 사용한다. 아래는 신규 저장 데이터의 논리 모델이며 테이블명은 기존 스키마 확인 후 결정한다.

| 데이터 | 내용 |
|---|---|
| app preferences | 테마, 키맵, 폰트, 패널 폭, 미리보기 설정 |
| workspace roots | local/remote root, 정렬, 확장 상태 |
| ssh profiles | uuid, 이름, host/port/user, 인증 방식, identity 경로, remote root, read-only, Keychain 참조 |
| favorites/recent | 공급자/프로필 ID, 경로, 최근 사용 시간 |
| document sessions | 파일 ID, 탭 및 스크롤 위치, 버전, 복원 정책 |

비밀번호, passphrase, 개인키 내용, 토큰은 DB/JSON/로그에 저장하지 않는다. OS Keychain을 사용하거나 메모리에 필요한 기간만 보유한다. 원격 파일의 변경 내용은 디스크에 남기지 않는 것을 기본값으로 하며, 사용자가 recovery를 명시적으로 켠 경우에만 보호된 로컬 저장소에서 복구 정책/보존 기간/삭제 기능을 제공한다. 원격 dirty 탭은 닫기·종료 시 항상 경고한다. 로컬 민감 파일도 세션 내용 저장 OFF 옵션과 명확한 설정을 제공한다. 설정 마이그레이션 실패 시 기존 상태를 덮지 않는다.

## 6. 비기능 요구사항 및 성능 예산

아래 수치는 **목표치**이며 측정 결과가 아니다. Apple Silicon M4, RAM 16 GB 이상, SSD, 동일한 macOS 환경의 release 빌드에서 upstream과 비교하는 초기 제안이다. 실제 장비, 빌드 플래그, 입력 fixture, OS 버전, warm/cold 조건, 측정 방식 및 반복 횟수를 기록한다.

| 항목 | 초기 목표 | 측정 조건 |
|---|---|---|
| 앱 프로세스 시작 → 입력 가능한 빈 창 | p95 1초 이내 | cold 20회, OS 캐시 조건 명시 |
| 기존 인스턴스 100 KB 파일 열기 | p95 150 ms 이내 | 로컬 SSD, 구문 강조 활성 |
| 1 MB 코드 파일 열기 | p95 500 ms 이내 | 고정 fixture, 강조 포함 |
| 입력 이벤트 → 화면 표시 | p95 33 ms 이내 | 일반 파일 60 Hz, 입력 부하 |
| 빈 창 idle RSS | 150 MB 이하 목표 | 안정화 30초, RSS/메모리 footprint 구분 |
| idle CPU | 평균 1% 이하 목표 | 포커스/커서 및 60초 측정 조건 고정 |
| 100 KB Markdown 초기 미리보기 | p95 500 ms 이내 | 외부 이미지 없음 |
| 50 MB 일반 텍스트 열기 | p95 3초 이내 목표 | 대용량 모드 경계 동작 포함 |
| 원격 탐색/파일 열기 | UI 즉시 응답, 요청 상태 표시 | LAN 및 지연/단절 모의 환경, 네트워크 RTT 별도 기록 |
| upstream 대비 성능 회귀 | 주요 지표 10% 이내 | 동일 fixture·환경, 회귀 시 원인/승인 기록 |

수치에 미달하면 최적화 또는 목표 조정을 기록한다. 보안/파일 보존 기능을 성능 때문에 제거하지 않는다. 성능 측정은 release 빌드 기준이며 macOS Instruments 등으로 UI/CPU/메모리 병목을 확인한다. 수천/수만 엔트리 디렉터리는 가상화, batch 또는 제한 표시를 사용하고 숨김/접근 불가/순환 symlink를 처리한다. 무한 파일 감시 및 무제한 Markdown 렌더링을 금지한다.

## 7. 개발 단계 및 작업 백로그

일정은 1인 개발자 + AI 코딩 보조 기준의 대략적인 **계획 추정**이며 실제 착수·완료 약속은 아니다. P0 MVP 예상은 약 4~6주. 기존 기능 재사용이 잘 되면 단축 가능하지만 GPUI/IME/SSH 저장 문제가 발견되면 연장한다. 날짜보다 완료 기준을 우선한다.

| Phase | 예상 | 작업 ID / 내용 | 의존성 | 완료 기준 |
|---|---|---|---|---|
| 0. Upstream 검증 | 2~3일 | FE-001 태그/SHA 고정, FE-002 빌드/테스트, FE-003 기능·성능·라이선스 inventory | 없음 | 원본 release 실행, 테스트 결과/기준 지표/알려진 이슈 문서화 |
| 1. 브랜드/안전 기준 | 2~4일 | FE-004 앱 이름/패키지/설정 경로, FE-005 동기화/업데이트 기본 차단, FE-006 IME/인코딩/기본 편집 테스트 | Phase 0 | Fulgur와 동시 설치 가능, 불필요한 네트워크 없음, 기본 편집 무회귀 |
| 2. 로컬 탐색기 | 4~6일 | FE-007 explorer 패널, FE-008 공통 경로/파일 작업 연결, FE-009 트리·즐겨찾기·변경 감지, FE-010 quick open | Phase 1 | 로컬 탐색→열기→저장→외부 수정 전체 통과 |
| 3. SSH 탐색기 | 5~8일 | FE-011 기존 SFTP 조사/프로필, FE-012 SSH config/Keychain/host key, FE-013 원격 트리, FE-014 충돌/저장/취소/복원 | Phase 2 | 2개 호스트 구분, 재접속·권한·충돌·원격 파일 보존 테스트 통과 |
| 4. Markdown | 3~5일 | FE-015 3개 모드·목차·스크롤, FE-016 파일 변경 자동 갱신, FE-017 안전한 리소스 해석 | Phase 2~3 | 로컬/원격 문서와 에이전트 외부 수정 fixture 통과 |
| 5. MVP 안정화/배포 | 4~6일 | FE-018 회귀/E2E/성능, FE-019 보안/라이선스, FE-020 서명·공증·DMG·문서 | Phase 1~4 | P0 인수 기준 완료, 배포 패키지 검증, P0 결함 없음 |
| 6. v0.2+ 개선 | 별도 산정 | FE-021 Mermaid/LaTeX PoC, FE-022 전문 뷰어, FE-023 CLI, FE-024 SSH 호환 확장 | MVP | 우선순위별 성능/보안 승인 후 구현 |

### 7.1 개발 작업의 산출물

- Phase 0: `docs/upstream-baseline.md` (기준 커밋, 실제 모듈 맵, feature gap, 빌드/테스트/성능, SSH 지원 여부, 라이선스 및 이슈).
- Phase 1: 브랜드 교체 실행 파일, 설정/키체인/업데이트 독립성 검증, 신규 라이선스 자료 및 설정 설명.
- Phase 2~4: 기능별 PR, 단위/통합 테스트 fixture, UX 스크린샷, 인수 기준 통과 기록.
- Phase 5: macOS DMG, SHA-256 체크섬, 릴리스 노트, 라이선스 고지, 설치/SSH/사용 문서, 알려진 제약.

### 7.2 작업 운영 원칙

- 한 작업은 하나의 목적을 갖고 작은 PR/커밋으로 완료한다. upstream의 코드 스타일 및 Conventional Commits를 준수한다.
- Rust 로직, 파일 I/O, 상태 변경과 UI 설계를 분리한다. 공개 인터페이스 및 DB migration은 먼저 결정하고 동시 작업의 파일 충돌을 방지한다.
- AI 작업 단위: 요구사항 ID → 기존 코드 조사 → 구현 → 테스트 → 변경 내용과 남은 위험 보고 → 리뷰. UI만 바꾸면서 저장 로직을 몰래 수정하지 않는다.
- `docs/development-plan.md`에 본 문서를 넣고 루트 `AGENTS.md`에는 구현 원칙/검증 명령/범위 제한 및 본 문서 링크를 기록한다.
- 각 작업은 계획된 기능을 기존 코드가 이미 제공하면 재구현하지 않고 검증/보강 작업으로 변경한다.

## 8. 테스트 및 품질 게이트

### 8.1 자동화 테스트

| 종류 | 테스트 내용 |
|---|---|
| 단위 | 문서 ID, 경로/SSH config 해석, 인코딩, 버전 비교, dirty revision, 링크 스킴, 상태 전이 |
| 로컬 통합 | 임시 디렉터리 생성/변경/저장/삭제, 외부 프로세스 수정, 폴더명 한글·공백, symlink/권한/대용량 |
| SSH 통합 | 로컬 개발용 OpenSSH/SFTP 테스트 서버(격리), 키/agent/비밀번호, 새로운 호스트·키 변경, 여러 서버, 네트워크 지연/단절, 권한 거절, 충돌, 저장 중 추가 수정 |
| 상태 복원 | 정상 종료/강제 종료, DB migration, 원격 미로드 탭, 읽기 전용 모드, dirty 버퍼 및 복구 정책 |
| Markdown | GFM fixture, 상대 링크, 이미지, 다국어, 표/코드블록, 악성/과대 콘텐츠, 외부 변경 시 재렌더 |
| UI | GPUI 테스트 기능 및 macOS 실제 실행: IME, 키맵, 패널, 드래그앤드롭, 파일 열기, 테마, 접근성 |
| 성능 | 동일 fixture의 upstream 대비 startup, RSS, idle CPU, 입력 지연, 큰 파일, 대규모 폴더 |

SSH 테스트는 개인 운영 서버에서 실행하지 않는다. 테스트용 key/credential만 사용하며 로그 및 CI artifact에 비밀정보가 없어야 한다. 실제 GUI/IME와 서명 검증은 macOS 환경에서 별도 수행한다.

### 8.2 PR 완료 조건

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
```

- upstream CI 및 `deny.toml`의 보안/라이선스 검사와 실제 CI 명령을 확인한 뒤 `cargo deny check`, `cargo audit` 등 적용 가능한 검사를 구성한다. 기존 advisory 무시 항목은 근거/영향/만료를 재검토한다. 신규 중대 취약점은 출시 차단 또는 문서화된 승인 필요.
- 모든 신규 기능은 관련 테스트를 추가한다. 임의의 `unwrap`/`panic!`으로 사용자 I/O 실패를 처리하지 않는다. 광범위한 `unsafe` 도입을 금지한다.
- 기능의 성공·실패 메시지는 실제 결과와 일치하고, 저장 실패 시 dirty 표시가 유지된다.
- 스크린샷·실행 로그 등 검증 증거를 PR에 남긴다. 실행할 수 없던 테스트는 이유와 실행 방법을 명시한다.

### 8.3 MVP 출시 인수 체크리스트

- [ ] 기본 편집, 문법 강조, 한글 IME 및 인코딩 테스트 완료.
- [ ] 다중 로컬 루트에서 탐색/열기/수정/저장/재실행 가능.
- [ ] 서로 다른 SSH 프로필의 같은 경로 파일이 독립된 탭으로 동작.
- [ ] 인증 실패, 호스트 키 변경, 네트워크 단절 시 안전하게 실패.
- [ ] SSH 저장 중 오류 및 외부 파일 변경 테스트에서 원본/버퍼 손실 없음.
- [ ] Markdown Source/Preview/Split, 목차 및 외부 파일 변경 반영.
- [ ] 읽기 전용 파일은 체크박스, 단축키, 저장 API 등 모든 변경 경로 차단.
- [ ] 초기 실행/오프라인 로컬 작업에서 불필요한 네트워크 연결 없음.
- [ ] 민감정보가 설정·로그·세션 복구·CI 결과에 노출되지 않음.
- [ ] 대용량 파일/디렉터리 및 원격 지연 시 UI 정지 방지.
- [ ] 성능 목표 및 upstream 회귀 측정 결과 기록, 미달은 문서화된 승인.
- [ ] 원본 및 제3자 라이선스·변경 고지 포함, 독립 브랜드/업데이트 채널 검증.
- [ ] 서명/공증된 DMG를 깨끗한 macOS 사용자 환경에서 설치·실행 검증.
- [ ] 치명적/중대 결함 0건, 기타 알려진 이슈 문서화.

## 9. CI/CD 및 배포

- 기존 `.github/workflows`, `scripts`, `deny.toml`, cargo-packager 설정 및 entitlements를 기준으로 수정한다.
- PR: fmt, clippy, tests, 보안/라이선스 검사, macOS release 빌드. 다른 OS는 빌드 가능 환경에서 smoke check를 유지한다.
- Release: Funiz 태그 → 고정 의존성 release build → 제3자 라이선스 생성 → 패키징 → Developer ID 서명 → notarization/stapling → 설치 및 Gatekeeper 검증 → SHA-256 → 릴리스 게시.
- Apple 개발자 인증서 및 notarization 자격증명은 CI secret으로 관리하며 권한 최소화. 비밀정보가 없는 환경에서는 서명/공증되지 않은 내부 개발 빌드로 명확히 구분한다.
- 업데이트 주소는 Fun Editor 릴리스로만 연결한다. MVP에서는 자동 다운로드/실행 없이 사용자가 선택한 업데이트 확인 및 공식 릴리스 링크를 우선한다. 향후 자동 업데이트는 서명 검증 및 롤백 전략 후 도입.
- `funiz-v0.1.0-alpha.1` 내부 검증 → `funiz-v0.1.0-beta.1` 사용자 테스트 → `funiz-v0.1.0` 정식 MVP.
- macOS 배포에 필요한 개발자 계정과 확정 bundle ID가 없으면 서명·공증 완료를 주장하지 않는다.

## 10. 주요 기술 위험과 대응

| 위험 | 대응 |
|---|---|
| GPUI/GPUI Kit API 변경 | 태그·락파일 고정, 기존 컴포넌트 재사용, upstream merge 별도 관리 |
| 한글 IME 오류 | Phase 0~1에서 실제 Mac 확인, 문제가 심하면 upstream 수정 범위와 비용부터 판단 |
| SSH config와 OpenSSH 호환 차이 | 지원 옵션을 문서화, libssh2 기능 확인, unsupported 옵션을 알림, ProxyJump 등은 별도 검증 |
| 원격 파일 유실 | 버전 확인, 저장 직렬화, 안전 교체, 권한/네트워크 실패 테스트, 덮어쓰기 금지 기본값 |
| 원격 파일/자격증명 노출 | Keychain, 호스트 키 검증, 제한된 로그, 원격 recovery 기본 OFF |
| Markdown 보안/속도 | native 렌더러, 외부 이미지 opt-in, 제한된 파싱/리소스, 렌더링 취소 |
| 기능 과다 | P0 우선, IDE 및 별도 서버 기능 제외, P1 채택 시 성능 예산 확인 |
| 오픈소스 고지 누락 | LICENCE/변경 표시/제3자 라이선스 및 자산 검토를 릴리스 게이트로 설정 |
| 서명·공증 지연 | Apple 개발자 계정과 식별자 확보 여부 조기 확인 |

## 11. AI 코딩 에이전트에 전달할 최초 작업

아래 내용은 Codex/Claude 등의 코딩 에이전트에게 본 문서와 함께 전달하는 착수 지시다.

```text
프로젝트명: Fun Editor
목표: Fulgur를 기반으로 로컬/SSH 파일과 Markdown을 빠르게 다루는
macOS 우선의 경량 네이티브 에디터를 개발한다.

첨부 개발 계획서를 제품 및 기술 요구사항의 기준으로 사용한다.
현재 저장소의 상태와 git remote를 확인하고, 이미 포크했다면 새 저장소를 만들지 않는다.
원본 Fulgur v0.15.0 태그를 우선 검토하되 실제 upstream 커밋 및 Cargo.lock을 확인한다.

첫 작업 범위는 Phase 0(FE-001~003)이다.
1. 실제 코드 구조 및 기존 로컬/SSH 파일 작업, Markdown, GPUI UI, 세션 저장을 분석한다.
2. 기준 커밋, 툴체인, 빌드 및 테스트 결과를 기록한다.
3. 각 P0 요구사항을 기존 지원/보강 필요/신규/검증 필요로 분류한다.
4. 초기 성능 지표를 측정하고 라이선스/업데이트/SSH/IME 위험을 문서화한다.
5. docs/upstream-baseline.md와 후속 작업 목록을 작성한다.

제약:
- 원본 편집 엔진, GPUI, 문법 강조, Markdown 렌더러, SSH 구현을 최대한 재사용한다.
- 불필요한 전면 리팩터링, 의존성 전체 업데이트, Electron/WebView 전환을 금지한다.
- UI thread에서 blocking I/O를 수행하지 않는다.
- 인증정보 노출, 자동 덮어쓰기, 호스트 키 검증 우회를 허용하지 않는다.
- 기존 라이선스 및 저작권 고지를 보존한다.
- 계획에 없는 P1/P2 기능을 먼저 개발하지 않는다.

완료 시 실제 변경 파일, 실행한 검증 명령과 결과, 미검증 항목,
발견한 기술 위험, 다음 작업 및 인수 기준을 보고한다.
실행할 수 없는 빌드/테스트는 성공으로 보고하지 않는다.
Phase 0 완료 및 결과 검토 후 Phase 1을 진행한다.
```

## 12. 참고 자료

- [Fulgur GitHub](https://github.com/fulgur-app/Fulgur)
- [Fulgur v0.15.0 release](https://github.com/fulgur-app/Fulgur/releases/tag/v0.15.0) — GPUI Kit 0.9.1, Rust 1.100, 원격 세션/읽기 전용/Markdown 관련 변경.
- [v0.15.0 Cargo.toml](https://github.com/fulgur-app/Fulgur/blob/v0.15.0/Cargo.toml) — 의존성과 패키지 메타데이터.
- [v0.15.0 README](https://github.com/fulgur-app/Fulgur/blob/v0.15.0/README.md) — 지원 기능 및 빌드 안내.
- [v0.15.0 CONTRIBUTING](https://github.com/fulgur-app/Fulgur/blob/v0.15.0/CONTRIBUTING.md) — 코드 스타일, 테스트, AI 사용 지침.
- [v0.15.0 src/fulgur/mod.rs](https://github.com/fulgur-app/Fulgur/blob/v0.15.0/src/fulgur/mod.rs) — 기존 UI 및 상태 구조.
- [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0) — 배포/변경 고지 및 상표 관련 조건.

**최종 원칙:** 기존 에디터를 다시 만드는 프로젝트가 아니라, 검증된 네이티브 편집 기능을 기반으로 로컬과 원격 파일 탐색 및 Markdown 읽기 경험을 단순하고 안전하게 통합하는 제품으로 개발한다.
