// minutes-detect: watches which apps are using the microphone and reports meetings starting and ending.
// Uses CoreAudio per-process input state (macOS 14.2+). JSON lines on stdout.
//   {"event":"meeting_started","app":"Zoom","bundle":"us.zoom.xos"}
//   {"event":"meeting_ended","app":"Zoom"}
// Flags: --once prints the current state and exits. --ignore <bundle prefix> (repeatable).
import Foundation
import CoreAudio
import AppKit

func emit(_ obj: [String: Any]) {
    if let d = try? JSONSerialization.data(withJSONObject: obj), let s = String(data: d, encoding: .utf8) { print(s); fflush(stdout) }
}

var once = false
var ignore: [String] = ["com.minutes.", "dev.minutes."]
var args = Array(CommandLine.arguments.dropFirst())
while !args.isEmpty {
    let a = args.removeFirst()
    if a == "--once" { once = true }
    else if a == "--ignore", !args.isEmpty { ignore.append(args.removeFirst()) }
}

// Known meeting and calling apps. Prefix match so browser helper processes count too.
let known: [(prefix: String, name: String)] = [
    ("us.zoom.xos", "Zoom"), ("com.microsoft.teams", "Microsoft Teams"), ("com.tinyspeck.slackmacgap", "Slack"),
    ("com.skype.skype", "Skype"), ("com.apple.FaceTime", "FaceTime"), ("Cisco-Systems.Spark", "Webex"),
    ("com.cisco.webexmeetingsapp", "Webex"), ("com.hnc.Discord", "Discord"), ("com.google.Chrome", "Chrome (browser meeting)"),
    ("com.apple.Safari", "Safari (browser meeting)"), ("org.mozilla.firefox", "Firefox (browser meeting)"),
    ("company.thebrowser.Browser", "Arc (browser meeting)"), ("com.microsoft.edgemac", "Edge (browser meeting)"),
    ("com.brave.Browser", "Brave (browser meeting)"), ("com.operasoftware.Opera", "Opera (browser meeting)"),
    ("com.gotomeeting", "GoToMeeting"), ("com.bluejeans", "BlueJeans"), ("com.loom.desktop", "Loom"),
]

func prop32(_ obj: AudioObjectID, _ sel: AudioObjectPropertySelector) -> UInt32? {
    var addr = AudioObjectPropertyAddress(mSelector: sel, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    var v: UInt32 = 0; var size = UInt32(MemoryLayout<UInt32>.size)
    return AudioObjectGetPropertyData(obj, &addr, 0, nil, &size, &v) == noErr ? v : nil
}
func bundleID(_ obj: AudioObjectID) -> String? {
    var addr = AudioObjectPropertyAddress(mSelector: kAudioProcessPropertyBundleID, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    var cf: Unmanaged<CFString>?
    var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
    let st = AudioObjectGetPropertyData(obj, &addr, 0, nil, &size, &cf)
    return st == noErr ? (cf?.takeRetainedValue() as String?) : nil
}
func processObjects() -> [AudioObjectID] {
    var addr = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyProcessObjectList, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size) == noErr, size > 0 else { return [] }
    var ids = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
    guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size, &ids) == noErr else { return [] }
    return ids
}
func activeMicApps() -> [(bundle: String, name: String)] {
    var out: [(String, String)] = []
    for o in processObjects() {
        guard prop32(o, kAudioProcessPropertyIsRunningInput) == 1, let b = bundleID(o) else { continue }
        if ignore.contains(where: { b.hasPrefix($0) }) { continue }
        if let k = known.first(where: { b.hasPrefix($0.prefix) }) { out.append((b, k.name)) }
    }
    return out
}

if once {
    let apps = activeMicApps()
    emit(["event": "state", "apps": apps.map { ["bundle": $0.bundle, "name": $0.name] }])
    exit(0)
}

var current: String? = nil      // app name of the active meeting
var quietTicks = 0, loudTicks = 0
var pending: (bundle: String, name: String)? = nil
let parent = getppid()
emit(["event": "ready"])
Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { _ in
    if getppid() != parent { exit(0) }            // Minutes crashed or was force-quit: don't stay behind
    let apps = activeMicApps()
    if current == nil {
        if let a = apps.first { pending = a; loudTicks += 1 } else { loudTicks = 0; pending = nil }
        if loudTicks >= 3, let a = pending {      // mic held for 3 seconds
            current = a.name; quietTicks = 0
            emit(["event": "meeting_started", "app": a.name, "bundle": a.bundle])
        }
    } else {
        if apps.isEmpty { quietTicks += 1 } else { quietTicks = 0 }
        if quietTicks >= 8, let name = current {  // mic released for 8 seconds
            current = nil; loudTicks = 0
            emit(["event": "meeting_ended", "app": name])
        }
    }
}
RunLoop.main.run()
