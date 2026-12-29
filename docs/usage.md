# Fun Editor user guide / 사용 안내

[English](#english) · [한국어](#시작하기) · [English README](../README.md) · [한국어 README](../README.ko.md)

## English

Drop files or directories on the app, toggle the explorer with ⌘B, and search recent files or previously browsed folders with ⌘P. Drag the right edge of the explorer to resize it. Its width is remembered the next time you open the app. The Markdown toolbar switches between source, preview and split. Add a connection from the SSH tab to see hosts from the accessible `~/.ssh/config`. A sandboxed Mac App Store build uses a separate home directory, so this list may differ from your terminal. Pick a host or choose **Add manually** below the list to enter a URL. Review the starting directory and click **Add**. SSH profiles start read-only. Choose Keychain storage explicitly to remember authentication, and save a local copy before closing a dirty remote buffer.

Single-click a file in Explorer to preview it without changing **Recent Files**. Double-click the file, press Enter, or choose **Keep Open** on its preview tab to add it to the list. Reopening a file from the **Recent Files** menu leaves the order unchanged.

Each editor tab keeps its own search. Press ⌘F to find text, switch tabs and return to continue the search. The status bar shows the file’s line endings. Click **LF** or **CRLF** in a writable file to convert them, then save. Mixed line endings are preserved until you choose to convert them.

To fold or unfold the current block, press ⌘K followed by ⌘L. After ⌘K, use ⌘0 to fold all blocks, ⌘J to unfold all blocks, or ⌘1 through ⌘7 to fold at a specific level. Use Ctrl in place of ⌘ on Windows and Linux.

Preview and split views render fenced `mermaid` blocks offline. Supported types include flowchart, sequence, class, state, ER, architecture, mindmap, Gantt, timeline, Git graph, Kanban, pie, and XY charts. Blocks that cannot be drawn show their source.

Long sequence messages wrap. Wide diagrams such as sequences, Gantt charts, and timelines can scroll horizontally in split view to keep their labels readable.

Click a diagram to enlarge it. Roll the mouse wheel or pinch to zoom, and drag or swipe with two fingers to pan. Use **+** and **−** to adjust zoom and **Fit to window** to see the whole diagram. **Reading size** returns to the start of a long diagram at a readable scale. The copy button copies the Mermaid source.

Write inline LaTeX as `$E=mc^2$`. Wrap a display equation in `$$` or in `\[` and `\]`, placing the delimiters on separate lines for multiline formulas. Use `gathered` to center the rows and `\tag{…}` to label the equation. Equations render offline and fall back to their source if parsing fails.

Use **File → New Shell** for a local shell or click **Shell** beside a writable SSH connection. A terminal icon marks each shell tab. You can open multiple shells to the same host. Closing a shell tab asks for confirmation before disconnecting its session.

To select long output, drag past the top or bottom row to scroll automatically, or use the wheel or trackpad while holding the mouse button. You can also click the start, scroll, then Shift-click the end. If a terminal program handles mouse clicks, hold Shift as you start dragging.

Press ⌘C to copy. Right-click for **Copy**, **Paste**, **Select visible text** or **Select all text**. ⌘A selects all retained output, including scrollback. On Windows and Linux use Ctrl+Shift+C and Ctrl+Shift+A. **Settings → Shell → Scrollback Lines** controls how many earlier rows new sessions retain (default 2,000, maximum 20,000).

To remove a saved connection, right-click its top-level folder and choose **Delete saved SSH connection…**. Confirm to remove its saved profile and favorites. On a writable connection, right-click a subfolder and choose **Delete folder from server…**. Confirming the path permanently deletes the folder and its contents. On read-only connections the deletion item is marked **read-only**. Choose **Add writable SSH connection…** in the context menu to register a separate connection to the same server. Refresh after an interruption to see what remains.

Verify the host fingerprint independently before accepting it. If it changes, confirm key rotation with the administrator before updating the relevant entry in the trust store. Enable writing only when needed. The server must support atomic replacement for an existing file. A second writer can still change it between the last check and replacement. If a conflict occurs, reload or save a local copy before deciding whether to overwrite.

A read-only SSH profile limits actions in this client. Enforce access control on the server as well. Save remote edits before closing a tab or quitting. Remote edits are not recovered on relaunch. Jump hosts and automatic remote image loading are unsupported.

## 시작하기

앱에 파일이나 폴더를 끌어 놓으면 파일은 탭에서, 폴더는 왼쪽 탐색기에서 열립니다. 탐색기에서 여러 폴더를 추가하거나 SSH 프로필을 등록하세요. 탐색기 오른쪽 경계를 드래그하면 폭이 조절되고 다음 실행에도 기억됩니다. ⌘B로 탐색기를 접고 ⌘P로 최근 파일과 탐색한 폴더의 항목을 검색할 수 있습니다. Markdown 파일 상단의 버튼으로 원문, 미리보기, 분할 보기 및 목차를 사용할 수 있습니다.

탐색기에서 파일을 한 번 클릭하면 최근 기록에 남기지 않고 미리 봅니다. 파일을 두 번 클릭하거나 Enter를 누르면 **최근 파일**에 추가됩니다. 미리보기 탭에서 **열린 상태 유지**를 선택해도 기록됩니다. **최근 파일** 메뉴에서 다시 열면 목록 순서가 그대로 유지됩니다.

탭마다 검색어가 따로 유지됩니다. ⌘F로 검색하다가 다른 탭을 보고 돌아와도 이어서 찾을 수 있습니다. 상태 표시줄에서 **LF** 또는 **CRLF**를 누르면 편집 가능한 파일의 줄바꿈 형식이 바뀝니다. 파일을 저장하면 적용됩니다. 두 형식이 섞인 파일은 직접 변환하기 전까지 원래 줄바꿈을 유지합니다.

현재 코드 블록을 접거나 펼치려면 ⌘K를 누른 다음 ⌘L을 누르세요. ⌘K 다음에 ⌘0을 누르면 모두 접고, ⌘J를 누르면 모두 펼칩니다. ⌘1부터 ⌘7까지는 단계별로 접습니다. Windows와 Linux에서는 ⌘ 대신 Ctrl을 사용합니다.

미리보기와 분할 보기에서 `mermaid` 코드 블록을 오프라인으로 그립니다. 순서도, 시퀀스, 클래스, 상태, ER, 아키텍처, 마인드맵, 간트, 타임라인, Git 그래프, 칸반, 파이, XY 차트 등 다양한 유형을 지원합니다. 그릴 수 없는 블록은 원문으로 표시됩니다.

시퀀스 메시지는 길면 줄을 바꿉니다. 시퀀스, 간트, 타임라인처럼 가로로 넓은 다이어그램은 분할 보기에서도 글자 크기를 유지하며 좌우로 스크롤할 수 있습니다.

다이어그램을 클릭해 크게 연 뒤, 마우스 휠이나 트랙패드 핀치로 확대·축소하세요. 마우스로 드래그하거나 트랙패드에서 두 손가락으로 쓸어 이동할 수 있습니다. **+**와 **−**로 배율을 바꾸고 **창에 맞춤**으로 전체를 표시합니다. **읽기 크기**로 돌아가면 긴 다이어그램의 시작 부분이 표시됩니다. 복사 버튼은 Mermaid 원문을 복사합니다.

```mermaid
flowchart LR
    A[접수] --> B{승인?}
    B -->|예| C[완료]
    B -->|아니오| D[수정]
```

LaTeX 수식도 오프라인으로 표시됩니다. 문장 안에서는 `$E=mc^2$`처럼 쓰고, 블록 수식은 `$$` 또는 `\[`와 `\]`로 감싸세요. 여는 구분자와 닫는 구분자를 각각 한 줄에 두면 `gathered`로 여러 줄을 정렬하고 `\tag{식 4-1}`로 번호를 붙일 수 있습니다. 수식을 해석할 수 없으면 원문이 표시됩니다.

SSH 프로필은 읽기 전용으로 시작합니다. 저장하려면 프로필 생성 시 읽기 전용을 해제하세요. 저장할 때 서버 파일과 열었을 때의 내용을 비교합니다. 서버가 원자적 교체를 지원해야 기존 파일을 교체할 수 있습니다. 원격 탭의 미저장 내용은 재실행 후 복구되지 않으므로 창을 닫기 전에 저장하거나 로컬 복사본을 만드세요.

Fun Editor는 터미널에서도 파일이나 폴더를 열 수 있습니다. 실행 중인 앱이 있으면 같은 프로필의 창으로 전달합니다.

```sh
"/Applications/Fun Editor.app/Contents/MacOS/funiz-editor" ./README.ko.md
"/Applications/Fun Editor.app/Contents/MacOS/funiz-editor" --read-only ./notes.md
```

![초기 0.1.0 버전에서 두 폴더와 Markdown 미리보기를 연 모습](images/workspace-preview.png)

## SFTP 연결과 저장

탐색기의 SSH 탭에서 연결을 추가하면 앱이 읽을 수 있는 `~/.ssh/config`의 호스트 목록이 표시됩니다. Mac App Store 빌드에서는 샌드박스의 홈 디렉터리를 사용하므로 터미널과 호스트 목록이 다를 수 있습니다. 별칭을 클릭하거나 검색 후 Enter를 누르면 프로필 이름과 주소가 채워집니다. 등록되지 않은 호스트는 목록 아래의 **수동 추가**를 눌러 `ssh://dev@example.com:2222/srv/notes` 같은 주소를 입력하세요. 시작 경로와 읽기 전용 여부를 확인한 뒤 **추가**를 누르세요. 지원하지 않는 설정은 같은 화면에 표시됩니다. 새 호스트는 지문을 관리자에게 확인한 뒤 승인하세요. 키가 바뀌면 연결이 차단됩니다. 관리자가 키 교체를 확인한 경우에만 OpenSSH의 `known_hosts`에서 해당 호스트와 포트의 항목을 갱신하세요.

**파일 → 새 셸**을 선택하면 로컬 셸이 열립니다. SSH 셸은 쓰기 가능한 연결 행의 **셸** 버튼으로 엽니다. 셸 탭에는 터미널 아이콘이 표시됩니다. 같은 연결에서 여러 셸을 열 수 있습니다. 셸 탭을 닫고 확인하면 해당 세션이 종료됩니다.

긴 출력을 선택할 때는 첫 줄 위나 마지막 줄 아래까지 드래그하면 자동으로 스크롤됩니다. 마우스 버튼을 누른 채 휠이나 트랙패드로 스크롤해도 됩니다. 시작점을 클릭하고 스크롤한 뒤 끝점을 Shift+클릭하는 방법도 있습니다. 터미널 프로그램이 마우스 클릭을 처리할 때는 Shift를 누른 채 드래그를 시작하세요.

선택한 내용은 ⌘C로 복사합니다. 보관된 이전 출력까지 모두 선택하려면 ⌘A를 누르세요. 우클릭 메뉴에는 **복사**, **붙여넣기**, **화면 내용 선택**, **전체 내용 선택**이 있습니다. Windows와 Linux에서는 Ctrl+Shift+C와 Ctrl+Shift+A를 사용하세요. **설정 → 셸 → 스크롤백 줄 수**에서 새 세션에 보관할 이전 출력의 줄 수를 조절할 수 있습니다(기본 2,000줄, 최대 20,000줄).

저장된 연결을 지우려면 최상위 SSH 폴더를 우클릭해 **저장된 SSH 연결 삭제…**를 선택하고 확인하면 앱에 등록한 연결과 해당 즐겨찾기를 지웁니다. 쓰기 가능한 연결의 하위 폴더에서는 **서버에서 폴더 삭제…**를 선택할 수 있습니다. 경로를 확인하고 삭제를 승인하면 하위 항목까지 영구 삭제합니다. 읽기 전용 연결에서는 삭제 메뉴에 **읽기 전용**이 표시됩니다. 우클릭 메뉴의 **쓰기 가능한 SSH 연결 추가…**를 선택하면 같은 서버 주소로 새 연결을 등록할 수 있습니다. 삭제 도중에 중단되면 새로고침해 남은 항목을 확인하세요.

비밀번호와 개인키 암호는 키체인 보관을 선택할 때만 저장합니다. 외부 변경과 충돌하면 서버 파일을 다시 읽거나, 편집 내용을 로컬 복사본으로 저장하거나, 다시 확인한 버전을 덮어쓸 수 있습니다. SFTP에서는 마지막 검사와 파일 교체 사이에 다른 작성자가 쓸 수 있습니다. 원격 이미지 자동 표시와 점프 호스트 연결은 이 버전에서 지원하지 않습니다.

읽기 전용 프로필은 앱의 동작을 제한합니다. 서버에서도 파일 권한을 별도로 설정하세요.
