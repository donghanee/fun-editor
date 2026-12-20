import AppKit
import Foundation
import SQLite3

guard CommandLine.arguments.count == 2 else {
  print("Usage: swift scripts/test-workspace.swift /path/to/Fun Editor.app")
  exit(2)
}
let app = URL(fileURLWithPath: CommandLine.arguments[1]).standardizedFileURL
let binary = app.appendingPathComponent("Contents/MacOS/funiz-editor")
let fm = FileManager.default
let folder = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
defer { try? fm.removeItem(at: folder) }
let profile = folder.appendingPathComponent("profile")
let first = folder.appendingPathComponent("코드 폴더")
let second = folder.appendingPathComponent("Workspace")
let many = folder.appendingPathComponent("Large directory")
let file = first.appendingPathComponent("한글 파일.txt")
let locked = second.appendingPathComponent("read-only.txt")
for dir in [profile, first, second, many] {
  try fm.createDirectory(at: dir, withIntermediateDirectories: true)
}
let settings = #"{"app_settings":{"confirm_exit":false}}"#
try Data(settings.utf8).write(to: profile.appendingPathComponent("settings.json"))
for i in 0..<10000 {
  let f = many.appendingPathComponent(String(format: "entry-%05d.txt", i))
  if !fm.fileExists(atPath: f.path) { try Data().write(to: f) }
}
try Data("abc".utf8).write(to: file)
try Data("original".utf8).write(to: locked)
func spawn(_ args: [String]) throws -> Process {
  let p = Process()
  p.executableURL = binary
  p.arguments = args
  p.environment = ProcessInfo.processInfo.environment.merging([
    "FUNIZ_EDITOR_DATA_DIR": profile.path
  ]) { _, new in new }
  p.standardOutput = FileHandle.nullDevice
  p.standardError = FileHandle.nullDevice
  try p.run()
  return p
}
func read(_ sql: String) -> String? {
  var db: OpaquePointer?
  var st: OpaquePointer?
  defer {
    sqlite3_finalize(st)
    sqlite3_close(db)
  }
  guard
    sqlite3_open_v2(profile.appendingPathComponent("state.db").path, &db, SQLITE_OPEN_READONLY, nil)
      == SQLITE_OK, sqlite3_prepare_v2(db, sql, -1, &st, nil) == SQLITE_OK,
    sqlite3_step(st) == SQLITE_ROW, let p = sqlite3_column_text(st, 0)
  else { return nil }
  return String(cString: p)
}
func check(_ label: String, _ expr: () -> Bool) throws {
  for _ in 0..<80 {
    if expr() {
      print(label)
      fflush(stdout)
      return
    }
    Thread.sleep(forTimeInterval: 0.075)
  }
  throw NSError(domain: label, code: 1)
}
func title(_ p: Process) -> String {
  let w =
    CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    as? [[String: Any]] ?? []
  return w.first(where: {
    ($0[kCGWindowOwnerPID as String] as? Int32) == p.processIdentifier
      && ($0[kCGWindowLayer as String] as? Int) == 0
  })?[kCGWindowName as String] as? String ?? ""
}
func key(_ code: CGKeyCode, _ p: Process, _ flags: CGEventFlags = [], _ char: String? = nil) {
  for down in [true, false] {
    let ev = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
    ev.flags = flags
    if let char, var c = char.utf16.first {
      ev.keyboardSetUnicodeString(stringLength: 1, unicodeString: &c)
    }
    ev.postToPid(p.processIdentifier)
  }
  Thread.sleep(forTimeInterval: 0.08)
}
func run() throws {
  let p = try spawn([first.path, second.path, file.path])
  defer {
    if p.isRunning {
      p.terminate()
      p.waitUntilExit()
    }
  }
  try check("opened both roots and document") {
    title(p).contains(file.lastPathComponent)
      && read("select count(*) from workspace_items where kind='local'") == "2"
  }
  let large = try spawn([many.path, file.path, file.path])
  large.waitUntilExit()
  try check("added directory with 10000 files, deduplicated open") {
    read("select count(*) from workspace_items where kind='local'") == "3"
      && read("select count(*) from tabs where title != 'read-only.txt' AND file_path IS NOT NULL")
        == "1"
  }
  key(124, p, .maskCommand)
  key(11, p, [], "b")
  key(1, p, .maskCommand)
  try check("saved edit") { (try? String(contentsOf: file, encoding: .utf8)) == "abcb" }
  try Data("external".utf8).write(to: file)
  Thread.sleep(forTimeInterval: 1.25)
  key(124, p, .maskCommand)
  key(8, p, [], "c")
  key(1, p, .maskCommand)
  try check("reloaded external edit and saved next edit") {
    (try? String(contentsOf: file, encoding: .utf8)) == "externalc"
  }
  let r = try spawn(["--read-only", locked.path])
  r.waitUntilExit()
  try check("opened protected tab") { title(p).contains("read-only.txt") }
  key(8, p, [], "c")
  key(1, p, .maskCommand)
  try check("protected bytes and tab lock") {
    (try? String(contentsOf: locked, encoding: .utf8)) == "original"
      && read("select read_only from tabs where title='read-only.txt'") == "1"
  }
  let activation = try spawn([file.path])
  activation.waitUntilExit()
  try check("restored editor focus") { title(p).contains(file.lastPathComponent) }
  Thread.sleep(forTimeInterval: 1.8)
  key(12, p, .maskCommand)
  try check("clean quit") { !p.isRunning }
  p.waitUntilExit()
  let restored = try spawn([])
  defer {
    if restored.isRunning {
      restored.terminate()
      restored.waitUntilExit()
    }
  }
  try check("restored active file after relaunch") {
    title(restored).contains(file.lastPathComponent)
  }
  try check("restored workspace roots, lock and saved cursor") {
    read("select count(*) from workspace_items where kind='local'") == "3"
      && read(
        "select cursor_col from tabs where title != 'read-only.txt' AND file_path IS NOT NULL")
        == "9"
      && read("select read_only from tabs where title='read-only.txt'") == "1"
  }
  Thread.sleep(forTimeInterval: 0.3)
  key(6, restored, [], "z")
  key(1, restored, .maskCommand)
  try check("inserted at the restored cursor") {
    (try? String(contentsOf: file, encoding: .utf8)) == "externalcz"
  }
}
do { try run() } catch {
  try? fm.removeItem(at: folder)
  print(error)
  exit(1)
}
