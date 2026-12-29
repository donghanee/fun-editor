//! System language selection shared by native menus and editor views.
use std::sync::OnceLock;
static KOREAN: OnceLock<bool> = OnceLock::new();

pub fn initialize() {
    #[cfg(target_os = "macos")]
    let language = objc2_foundation::NSLocale::preferredLanguages()
        .firstObject()
        .map(|s| s.to_string());
    #[cfg(not(target_os = "macos"))]
    let language = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .ok();
    #[cfg(target_os = "windows")]
    let language = language.or_else(sys_locale::get_locale);
    let korean = language.as_deref().is_some_and(is_korean);
    let _ = KOREAN.set(korean);
    gpui_kit::component::set_locale(if korean { "ko" } else { "en" });
}

fn is_korean(language: &str) -> bool {
    language
        .split(['-', '_', '.'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("ko"))
}

pub fn tr(en: &'static str, ko: &'static str) -> &'static str {
    if KOREAN.get().copied().unwrap_or_default() {
        ko
    } else {
        en
    }
}

/// Format a translated message whose argument order can differ by language.
pub(crate) fn format(en: std::fmt::Arguments<'_>, ko: std::fmt::Arguments<'_>) -> String {
    if KOREAN.get().copied().unwrap_or_default() {
        ko.to_string()
    } else {
        en.to_string()
    }
}

pub fn text(en: &'static str) -> &'static str {
    if !KOREAN.get().copied().unwrap_or_default() {
        return en;
    }
    match en {
        "A new version of Fun Editor is available:" => "Fun Editor 새 버전이 있습니다.",
        "Update" => "업데이트",
        "Download from GitHub" => "GitHub에서 다운로드",
        "Update in the App Store" => "App Store에서 업데이트",
        "Update in the Microsoft Store" => "Microsoft Store에서 업데이트",
        "Checking for updates…" => "업데이트 확인 중…",
        "Fun Editor is up to date." => "최신 버전의 Fun Editor를 사용 중입니다.",
        "Could not check for updates. Try again later." => {
            "업데이트를 확인할 수 없습니다. 잠시 후 다시 시도하세요."
        }
        "Could not open the update link." => "업데이트 링크를 열 수 없습니다.",
        "Automatically check for updates" => "자동으로 업데이트 확인",
        "Check GitHub for new releases at startup and once a day. Downloads start only when you click." => {
            "앱을 시작할 때와 이후 하루에 한 번 GitHub에서 새 버전을 확인합니다. 업데이트를 눌러야 다운로드를 시작합니다."
        }
        "A save is already in progress." => "저장하는 중입니다.",
        "About Fun Editor" => "Fun Editor 정보",
        "Activate" => "활성화",
        "Activate sharing" => "공유 활성화",
        "Add Cursor Above" | "Add cursor above" => "위에 커서 추가",
        "Add Cursor Below" | "Add cursor below" => "아래에 커서 추가",
        "Add Folder..." => "폴더 추가…",
        "Add Fulgurant instance" => "Fulgurant 서버 추가",
        "Add new theme..." => "새 테마 추가…",
        "Adjust the font size for the editor (8-24)." => {
            "편집기 글자 크기를 8~24 사이에서 조절합니다."
        }
        "Allow previews to load images from the internet and local network. This can reveal your IP address and when you open a document." => {
            "인터넷과 로컬 네트워크의 이미지를 불러옵니다. 서버에 IP 주소와 문서를 연 시점이 전달될 수 있습니다."
        }
        "Also show background events, such as sync and received files, in the system notification center." => {
            "백그라운드 작업 알림을 시스템 알림 센터에도 표시합니다."
        }
        "Another server already uses this name." => "같은 이름의 서버가 있습니다.",
        "Application" => "앱",
        "Are you sure you want to close this tab? Your changes will be lost." => {
            "이 탭을 닫을까요? 저장하지 않은 변경 사항은 사라집니다."
        }
        "Are you sure you want to continue saving this server?" => "이 서버 설정을 저장할까요?",
        "Are you sure you want to quit Fun Editor?" => "Fun Editor를 종료할까요?",
        "Auto Close Pairs" => "괄호와 따옴표 자동 닫기",
        "Blinking Cursor" => "커서 깜박임",
        "Browse remote files..." => "원격 파일 탐색…",
        "Browse..." => "찾아보기…",
        "Cancel" => "취소",
        "Cannot Save in Encoding" => "현재 인코딩으로 저장할 수 없음",
        "Cannot browse remote path: missing SSH user" => {
            "SSH 사용자 이름을 입력해야 원격 경로를 탐색할 수 있습니다."
        }
        "Cap the preview at 800px and center it in its panel." => {
            "미리보기 너비를 800px로 제한하고 가운데에 배치합니다."
        }
        "Case Sensitive" => "대소문자 구분",
        "Change" => "변경",
        "Check for updates" => "업데이트 확인",
        "Choose which version to keep." => "유지할 버전을 선택하세요.",
        "Clear" => "지우기",
        "Clear History" => "기록 지우기",
        "Clear recent files" => "최근 파일 기록 지우기",
        "Clear remote URL history" => "원격 URL 기록 지우기",
        "Close All Other Tabs" => "다른 탭 모두 닫기",
        "Close All Tabs" => "모든 탭 닫기",
        "Close Tab" => "탭 닫기",
        "Close Tabs to the Left" | "Close tabs to the left" => "왼쪽 탭 닫기",
        "Close Tabs to the Right" | "Close tabs to the right" => "오른쪽 탭 닫기",
        "Close Window" | "Close window" => "창 닫기",
        "Close all files" => "모든 파일 닫기",
        "Close file" => "파일 닫기",
        "Close other tabs" => "다른 탭 닫기",
        "Color Tag" => "색상 태그",
        "Color picker" => "색상 선택기",
        "Command palette" => "명령 팔레트",
        "Confirm Exit" => "종료 확인",
        "Connect" => "연결",
        "Continue" => "계속",
        "Copy" => "복사",
        "Copy as CSV" => "CSV로 복사",
        "Copy as Markdown" => "Markdown으로 복사",
        "Copy file path" => "파일 경로 복사",
        "Copy path" => "경로 복사",
        "Cut" => "잘라내기",
        "Dark themes" => "어두운 테마",
        "Debug mode" => "디버그 모드",
        "Default Themes" => "기본 테마",
        "Delete" => "삭제",
        "Delete Server" => "서버 삭제",
        "Device key is stored in the system keychain. Leave the placeholder to keep the existing key." => {
            "기기 키는 시스템 키체인에 저장됩니다. 기존 키를 유지하려면 비워 두세요."
        }
        "Discard" => "버리기",
        "Display" => "표시",
        "Display line numbers in the editor gutter." => "편집기 왼쪽에 줄 번호를 표시합니다.",
        "Download" => "다운로드",
        "Drop files to open" => "파일을 놓아서 열기",
        "Dropped items contain no files to open" => "놓은 항목에 열 수 있는 파일이 없습니다.",
        "Duplicate Tab" | "Duplicate tab" => "탭 복제",
        "Edit" => "편집",
        "Email address is not valid." => "이메일 주소를 확인하세요.",
        "Enables debug mode, showing more info in the logs." => {
            "디버그 모드를 켜고 자세한 로그를 기록합니다."
        }
        "Enter a remote path..." => "원격 경로 입력…",
        "Enter a server URL to test the connection." => "연결을 테스트할 서버 URL을 입력하세요.",
        "Enter to run" => "Enter로 실행",
        "Escape to close" => "Esc로 닫기",
        "Explorer" => "탐색기",
        "File" => "파일",
        "File Already Open" => "이미 열린 파일",
        "File Modified Externally" => "외부에서 변경된 파일",
        "File Monitoring" | "Watch Files" => "파일 변경 감지",
        "Find" => "찾기",
        "Find & Replace" | "Find and replace" | "Find and Replace" => "찾기 및 바꾸기",
        "Find in file" => "파일에서 찾기",
        "Font" => "글꼴",
        "Font Family" => "글꼴 종류",
        "Font Size" => "글자 크기",
        "Fulgurant instances" => "Fulgurant 서버",
        "General" => "일반",
        "Get more themes..." => "추가 테마 받기…",
        "Go" | "Jump" => "이동",
        "Highlight Colors" => "색상 코드 강조",
        "How a tab's color tag is shown: title text or a dot." => {
            "탭 색상을 제목 글자 또는 점으로 표시합니다."
        }
        "How the Markdown preview is displayed." => "Markdown 미리보기를 표시할 방식을 선택합니다.",
        "Indentation" => "들여쓰기",
        "Insecure HTTP connection" => "보안이 적용되지 않은 HTTP 연결",
        "Insert at cursor" => "커서 위치에 삽입",
        "Insert spaces when pressing Tab instead of a tab character. Takes effect on new tabs." => {
            "Tab을 누르면 공백을 삽입합니다. 새 탭부터 적용됩니다."
        }
        "Insert the matching bracket or quote while typing, using rules specific to the language." => {
            "입력 언어의 규칙에 맞춰 닫는 괄호나 따옴표를 삽입합니다."
        }
        "Invalid theme file path." => "테마 파일 경로를 확인하세요.",
        "Its unsaved changes will be dropped unless you save it to disk now." => {
            "지금 저장하지 않으면 변경 사항이 사라집니다."
        }
        "Jump to line" => "줄로 이동",
        "Jump to line or line:character" => "줄 또는 줄:열로 이동",
        "Jump to line..." => "줄로 이동…",
        "Keep a separate title bar above the tab bar, or merge the tabs into the title bar." => {
            "제목 표시줄을 따로 두거나 탭과 합칩니다."
        }
        "Keep local changes" => "편집 내용 유지",
        "Keep the current indentation on a new line and add a level after an opening delimiter." => {
            "새 줄에 들여쓰기를 유지하고 여는 괄호 뒤에는 한 단계 추가합니다."
        }
        "Light themes" => "밝은 테마",
        "Limit Preview Width" => "미리보기 너비 제한",
        "Load Remote Images" => "외부 이미지 불러오기",
        "Loading devices..." => "기기 불러오는 중…",
        "Master switch for synchronization. When off, all connections to Fulgurant instances are disabled." => {
            "Fulgurant 서버와의 동기화를 켜거나 끕니다."
        }
        "Monitor files for external changes." => "외부 프로그램이 파일을 변경하는지 감지합니다.",
        "Name" => "이름",
        "New" | "New file" => "새 파일",
        "New Shell" => "새 셸",
        "New Tab" => "새 탭",
        "New Window" | "New window" => "새 창",
        "Next Tab" | "Next tab" => "다음 탭",
        "No active sync profile. Enable a profile in Settings, Synchronization." => {
            "활성 동기화 프로필이 없습니다. 설정의 동기화에서 프로필을 활성화하세요."
        }
        "No devices available to share with. Wait for the device list to load and try again." => {
            "공유할 기기가 없습니다. 기기 목록을 불러온 뒤 다시 시도하세요."
        }
        "No devices available." => "사용 가능한 기기가 없습니다.",
        "No public key for this device" => "이 기기의 공개 키가 없습니다.",
        "No recent files" => "최근 파일 없음",
        "Number of spaces for indentation. Takes effect on new tabs." => {
            "들여쓰기 공백 개수입니다. 새 탭부터 적용됩니다."
        }
        "OK" => "확인",
        "Open" => "열기",
        "Open External Link?" => "외부 링크를 열까요?",
        "Open file from path..." => "경로로 파일 열기…",
        "Open file..." => "파일 열기…",
        "Open from path..." => "경로로 열기…",
        "Open remote file..." => "원격 파일 열기…",
        "Open settings" => "설정 열기",
        "Open..." => "열기…",
        "Passphrase" => "키 암호",
        "Passphrase is required" => "키 암호를 입력하세요.",
        "Password" => "비밀번호",
        "Paste" => "붙여넣기",
        "Path" => "경로",
        "Persist Unsaved Changes" => "미저장 로컬 편집 내용 복구",
        "Please choose a remote path" => "원격 경로를 선택하세요.",
        "Please enter a file path" => "파일 경로를 입력하세요.",
        "Please select at least one device to share with." => "공유할 기기를 하나 이상 선택하세요.",
        "Preview" => "미리보기",
        "Preview Mode" => "미리보기 방식",
        "Preview Panel" => "분할 미리보기",
        "Preview Tab" => "미리보기 탭",
        "Previous Tab" | "Previous tab" => "이전 탭",
        "Print..." => "프린트…",
        "Private key file (optional)" => "개인 키 파일(선택)",
        "Quick Open..." => "빠른 열기…",
        "Quit" => "종료",
        "Quit Fun Editor" => "Fun Editor 종료",
        "Recent Files" => "최근 파일",
        "Redo" => "다시 실행",
        "Reject" => "거부",
        "Reload from disk" => "디스크에서 다시 읽기",
        "Remote" => "원격",
        "Remote URL History" => "원격 URL 기록",
        "Remote reload skipped because the tab changed while loading; local edits were kept" => {
            "불러오는 동안 탭이 변경되어 편집 내용을 유지했습니다."
        }
        "Rename" => "이름 변경",
        "Rename Tab..." | "Rename tab..." => "탭 이름 변경…",
        "Render Frontmatter" => "문서 머리말 표시",
        "Replace" => "바꾸기",
        "Replace All" => "모두 바꾸기",
        "Restore unsaved edits after a restart. When off, only file paths are kept and untitled tabs are discarded." => {
            "재시작 시 로컬 편집 내용을 복구합니다. 끄면 파일 경로만 유지하며 제목 없는 탭은 사라집니다."
        }
        "Restored remote tab path is no longer a file" => "복원된 원격 탭 경로에 파일이 없습니다.",
        "SHA-256 fingerprint:" => "SHA-256 지문",
        "Save" => "저장",
        "Save as UTF-8" => "UTF-8로 저장",
        "Save as..." => "다른 이름으로 저장…",
        "Save it as UTF-8 instead? This changes the file's encoding." => {
            "파일 인코딩을 UTF-8로 변경하고 저장할까요?"
        }
        "Save or discard your changes before switching to log view." => {
            "로그 보기로 전환하기 전에 변경 내용을 저장하거나 취소하세요."
        }
        "Scratch" => "임시 문서",
        "Search" => "검색",
        "Select All" => "모두 선택",
        "Select Language" => "언어 선택",
        "Select Theme" | "Select theme" => "테마 선택",
        "Select language..." => "언어 선택…",
        "Select the font family for the editor." => "편집기에 사용할 글꼴을 선택합니다.",
        "Select theme..." => "테마 선택…",
        "Send to..." => "보내기…",
        "Server URL is not a valid URL." => "서버 URL을 확인하세요.",
        "Server name" => "서버 이름",
        "Server name cannot be empty." => "서버 이름을 입력하세요.",
        "Settings" => "설정",
        "Share" => "공유",
        "Share file..." => "파일 공유…",
        "Share with..." => "공유 대상…",
        "Show Indent Guides" => "들여쓰기 안내선",
        "Show Line Numbers" => "줄 번호 표시",
        "Show Preview by default" => "파일을 열 때 미리보기 표시",
        "Show Toolbar by default" => "기본 도구 막대 표시",
        "Show Whitespaces" => "공백 문자 표시",
        "Show YAML frontmatter as a metadata list instead of a code block." => {
            "YAML 머리말을 메타데이터 목록으로 표시합니다."
        }
        "Show colored backgrounds for hex color codes (#RGB and #RRGGBB) in the editor." => {
            "16진수 색상 코드에 해당 색상의 배경을 표시합니다."
        }
        "Show confirmation dialog before exiting the application." => {
            "앱을 종료하기 전에 확인합니다."
        }
        "Show in Finder" => "Finder에서 보기",
        "Show preview when opening Markdown files." => {
            "Markdown 파일을 열 때 미리보기를 표시합니다."
        }
        "Show toolbar by default when opening Markdown files." => {
            "Markdown 파일을 열 때 도구 막대를 표시합니다."
        }
        "Show vertical lines indicating indentation levels." => {
            "들여쓰기 깊이를 세로선으로 표시합니다."
        }
        "Show whitespace characters (spaces and tabs) in the editor." => {
            "편집기에 공백과 탭 문자를 표시합니다."
        }
        "Skip key" => "이 키 건너뛰기",
        "Smart Indentation" => "자동 들여쓰기",
        "Soft Wrap" => "자동 줄바꿈",
        "Source" => "소스",
        "Split" => "분할",
        "Status" => "상태",
        "Submit" => "제출",
        "Synchronization" => "동기화",
        "System Notifications" => "시스템 알림",
        "Tab Color Style" => "탭 색상 표시",
        "Tab Size" => "탭 너비",
        "Tab name" => "탭 이름",
        "Tabs" => "탭",
        "Test connection" => "연결 테스트",
        "The application log file could not be found." => "앱 로그 파일을 찾을 수 없습니다.",
        "This cannot be undone." => "이 작업은 되돌릴 수 없습니다.",
        "This file is already open and stays editable" => {
            "이미 열린 파일이며 계속 편집할 수 있습니다."
        }
        "This file is read-only. Use Save As to write a copy." => {
            "읽기 전용 파일입니다. ‘다른 이름으로 저장’으로 복사본을 만들 수 있습니다."
        }
        "This remote file has not loaded yet, so it was not saved. Loading it now." => {
            "원격 파일을 아직 불러오지 못해 저장을 보류했습니다. 지금 불러옵니다."
        }
        "Title Bar Style" => "제목 표시줄 방식",
        "Toggle CSV table view" => "CSV 표 보기 전환",
        "Toggle Markdown preview" => "Markdown 미리보기 전환",
        "Toggle Markdown toolbar" => "Markdown 도구 막대 전환",
        "Toggle color picker" => "색상 선택기 전환",
        "Toggle log view" => "로그 보기 전환",
        "Toolbar" => "도구 막대",
        "Trust and connect" => "신뢰하고 연결",
        "Type a command..." => "명령 입력…",
        "Undo" => "실행 취소",
        "Unknown SSH host" => "처음 연결하는 SSH 호스트",
        "Unknown remote version. Reload or use Save As." => {
            "원격 파일 버전을 확인할 수 없습니다. 다시 읽거나 복사본을 저장하세요."
        }
        "Unlock" => "잠금 해제",
        "Unlock SSH key" => "SSH 키 잠금 해제",
        "Unsaved changes" => "미저장 변경 사항",
        "Untitled" => "제목 없음",
        "Up/Down to navigate" => "위·아래 화살표로 이동",
        "Use Spaces for Tabs" => "탭에 공백 사용",
        "User Themes" => "사용자 테마",
        "Username" => "사용자 이름",
        "Username is required" => "사용자 이름을 입력하세요.",
        "Version" => "버전",
        "View" => "보기",
        "View log" => "로그 보기",
        "Wrap long lines to the next line instead of scrolling." => {
            "긴 줄을 화면 너비에 맞게 줄바꿈합니다."
        }
        "You have unsaved changes in this file. Do you want to load the changes from the file?" => {
            "저장하지 않은 변경 사항이 있습니다. 디스크의 내용으로 다시 읽을까요?"
        }
        "Activate this server" => "이 서버 활성화",
        "Are you sure you want to test the connection to this server?" => {
            "이 서버에 연결을 테스트할까요?"
        }
        "Convert line endings to CRLF" => "줄 끝을 CRLF로 변환",
        "Convert line endings to LF" => "줄 끝을 LF로 변환",
        "Deduplication" => "중복 제거",
        "Delete Theme" => "테마 삭제",
        "Device key is stored in the system keychain. Type a new key to replace it." => {
            "기기 키는 시스템 키체인에 저장됩니다. 바꾸려면 새 키를 입력하세요."
        }
        "Device Key" | "Device key" => "기기 키",
        "Email" => "이메일",
        "Encryption key fingerprint" => "암호화 키 지문",
        "File Changed on Disk" => "디스크에서 변경된 파일",
        "File Changed on Server" => "서버에서 변경된 파일",
        "File Exists on Server" => "서버에 이미 있는 파일",
        "Fold All" | "Fold all" => "모두 접기",
        "Folding" => "코드 접기",
        "Its file is permanently removed. This cannot be undone." => {
            "테마 파일을 영구적으로 삭제합니다. 이 작업은 되돌릴 수 없습니다."
        }
        "Leave empty to keep the saved key" => "저장된 키를 유지하려면 비워 두세요",
        "Load from file" => "파일에서 불러오기",
        "Load from server" => "서버에서 불러오기",
        "Open config folder" => "설정 폴더 열기",
        "Other devices show this fingerprint for this device when sharing. If theirs differs, do not trust the new key." => {
            "공유할 때 다른 기기에 이 기기의 지문이 표시됩니다. 지문이 다르면 새 키를 신뢰하지 마세요."
        }
        "Overwrite" => "덮어쓰기",
        "Portable Mode" => "포터블 모드",
        "Remove the saved key" => "저장된 키 삭제",
        "Replace Theme" => "테마 바꾸기",
        "Replacing it discards its current content, including your edits." => {
            "기존 파일의 내용과 편집한 내용이 모두 사라집니다."
        }
        "Save Replaced Characters?" => "바뀐 문자를 저장할까요?",
        "Server URL cannot contain a query (?) or a fragment (#)." => {
            "서버 URL에는 쿼리(?)나 조각(#)을 넣을 수 없습니다."
        }
        "Server URL must include a host name." => "서버 URL에 호스트 이름을 넣으세요.",
        "Server URL must start with http:// or https://." => {
            "서버 URL은 http:// 또는 https://로 시작해야 합니다."
        }
        "Server URL" => "서버 URL",
        "The configuration folder could not be opened." => "설정 폴더를 열 수 없습니다.",
        "Toggle Fold" | "Toggle fold" => "접기 전환",
        "Trust new key" => "새 키 신뢰",
        "Unfold All" | "Unfold all" => "모두 펼치기",
        _ => en,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn language_tags() {
        for tag in ["ko", "ko-KR", "ko_KR.UTF-8"] {
            assert!(super::is_korean(tag));
        }
        assert!(!super::is_korean("en-KR"));
    }
}
