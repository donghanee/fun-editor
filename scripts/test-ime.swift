import AppKit
import Carbon
import Foundation

guard CommandLine.arguments.count == 2 else {
  print("Usage: swift scripts/test-ime.swift /path/to/Fun Editor.app")
  exit(2)
}
let workspace = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
try FileManager.default.createDirectory(at: workspace, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: workspace) }
let fixture = workspace.appendingPathComponent("korean-input.txt")
func pause(_ t: Double) { RunLoop.current.run(until: Date().addingTimeInterval(t)) }
func identifier(_ src: TISInputSource) -> String {
  guard let ptr = TISGetInputSourceProperty(src, kTISPropertyInputSourceID) else { return "" }
  return Unmanaged<CFString>.fromOpaque(ptr).takeUnretainedValue() as String
}
let sources = TISCreateInputSourceList(nil, false).takeRetainedValue() as! [TISInputSource]
guard let ko = sources.first(where: { identifier($0).lowercased().contains("2set") }),
  let en = sources.first(where: { identifier($0) == "com.apple.keylayout.ABC" })
else {
  print(sources.map(identifier))
  exit(2)
}
let original = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
let previous = NSWorkspace.shared.frontmostApplication
func check() throws {
  try Data().write(to: fixture)
  let bundle = URL(fileURLWithPath: CommandLine.arguments[1]).standardizedFileURL
  let options = NSWorkspace.OpenConfiguration()
  options.environment = ["FUNIZ_EDITOR_DATA_DIR": workspace.appendingPathComponent("profile").path]
  options.arguments = [fixture.path]
  options.createsNewApplicationInstance = true
  options.activates = true
  var launched: NSRunningApplication?
  var launchError: Error?
  NSWorkspace.shared.openApplication(at: bundle, configuration: options) { app, error in
    launched = app
    launchError = error
  }
  for _ in 0..<40 {
    pause(0.1)
    if launched != nil || launchError != nil { break }
  }
  guard let app = launched else { throw launchError ?? NSError(domain: "Launch", code: 9) }
  defer {
    _ = app.terminate()
    _ = TISSelectInputSource(original)
    previous?.activate(options: [])
  }
  pause(1.1)
  app.activate(options: [.activateAllWindows])
  pause(0.4)
  func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) throws {
    if NSWorkspace.shared.frontmostApplication?.processIdentifier != app.processIdentifier {
      try focusFixture()
    }
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == app.processIdentifier else {
      throw NSError(domain: "focus changed", code: 2)
    }
    for down in [true, false] {
      guard let ev = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down) else {
        throw NSError(domain: "event", code: 3)
      }
      ev.flags = flags
      ev.post(tap: .cghidEventTap)
    }
    pause(0.06)
  }
  func focusFixture() throws {
    let element = AXUIElementCreateApplication(app.processIdentifier)
    var value: CFTypeRef?
    if AXUIElementCopyAttributeValue(element, kAXWindowsAttribute as CFString, &value) == .success,
      let windows = value as? [AXUIElement], let window = windows.first
    {
      AXUIElementPerformAction(window, kAXRaiseAction as CFString)
    }
    app.activate(options: [.activateAllWindows])
    for _ in 0..<20 {
      if NSWorkspace.shared.frontmostApplication?.processIdentifier == app.processIdentifier {
        return
      }
      pause(0.05)
    }
    throw NSError(domain: "Fixture window could not receive focus", code: 2)
  }
  func layout(_ src: TISInputSource) throws {
    guard TISSelectInputSource(src) == noErr else { throw NSError(domain: "input source", code: 4) }
    pause(0.3)
    try focusFixture()
  }
  func expect(_ want: String) throws {
    try key(1, .maskCommand)
    pause(0.6)
    let got = try String(contentsOf: fixture, encoding: .utf8)
    print("expected", want.debugDescription, "got", got.debugDescription)
    if got != want { throw NSError(domain: "saved text", code: 5) }
  }
  try layout(ko)
  // ㅎㅏㄴㄱㅡㄹ, delete the final consonant, then restore it.
  for code: CGKeyCode in [5, 40, 1, 15, 46, 3, 51, 3, 36] { try key(code) }
  try layout(en)
  try key(0)
  try expect("한글\na")
  try key(0, .maskCommand)
  try layout(ko)
  for code: CGKeyCode in [15, 40, 36] { try key(code) }
  try expect("가\n")
  try key(6, .maskCommand)
  try key(126)
  try layout(en)
  try key(7)
  try key(1, .maskCommand)
  pause(0.5)
  try expect("가x")
}
do { try check() } catch {
  print(error)
  exit(1)
}
