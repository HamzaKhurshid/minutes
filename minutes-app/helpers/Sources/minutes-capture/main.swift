// minutes-capture: records system audio (everyone else) and the microphone (you) into two
// 16 kHz mono wav files.
//
// Modes
//   --status / --request-mic / --request-screen   permission helpers, never hang
//   --standby            get ready (find the display, prepare the microphone) but record NOTHING.
//                        Then wait on stdin:  "go <folder>"  starts recording into <folder>,
//                                             "stop" (or closing stdin) quits.
//   --out-dir <folder>   record immediately (used for testing)
//
// Output: JSON lines on stdout. Exit codes: 0 ok, 2 screen/audio permission denied, 3 microphone denied, 4 other.
import Foundation
import AVFoundation
import ScreenCaptureKit
import CoreMedia
import CoreGraphics

func emit(_ obj: [String: Any]) {
    if let d = try? JSONSerialization.data(withJSONObject: obj), let s = String(data: d, encoding: .utf8) {
        print(s); fflush(stdout)
    }
}
func fail(_ msg: String, code: Int32) -> Never {
    FileHandle.standardError.write((msg + "\n").data(using: .utf8)!)
    emit(["event": "error", "message": msg, "code": Int(code)])
    exit(code)
}

// ---- permission helpers (never hang: bounded waits) ----
func micStatus() -> String {
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .authorized: return "granted"
    case .denied, .restricted: return "denied"
    default: return "undetermined"
    }
}
func permState() -> [String: Any] { ["event": "permissions", "mic": micStatus(), "screen": CGPreflightScreenCaptureAccess()] }
if CommandLine.arguments.contains("--status") { emit(permState()); exit(0) }
if CommandLine.arguments.contains("--request-mic") {
    let sem = DispatchSemaphore(value: 0)
    AVCaptureDevice.requestAccess(for: .audio) { _ in sem.signal() }
    _ = sem.wait(timeout: .now() + 60)
    emit(permState()); exit(0)
}
if CommandLine.arguments.contains("--request-screen") {
    _ = CGRequestScreenCaptureAccess()
    let end = Date().addingTimeInterval(3)
    while Date() < end && !CGPreflightScreenCaptureAccess() { Thread.sleep(forTimeInterval: 0.3) }
    emit(permState()); exit(0)
}

var outDir = ""
var noSystem = false, noMic = false, maxSeconds: Double = 0, echoCancel = true
let standby = CommandLine.arguments.contains("--standby")
var args = Array(CommandLine.arguments.dropFirst())
while !args.isEmpty {
    let a = args.removeFirst()
    switch a {
    case "--out-dir": outDir = args.removeFirst()
    case "--no-system": noSystem = true
    case "--no-mic": noMic = true
    case "--no-echo-cancel": echoCancel = false
    case "--seconds": maxSeconds = Double(args.removeFirst()) ?? 0
    default: break
    }
}

let target = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false)!
let fileSettings: [String: Any] = [
    AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16000.0, AVNumberOfChannelsKey: 1,
    AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
]

final class Track {
    let name: String
    var url: URL?
    var file: AVAudioFile?
    var converter: AVAudioConverter?
    var converterInput: AVAudioFormat?
    var rms: Float = 0
    var frames: Int64 = 0
    var firstAt: Double = 0
    var recording = false
    /// Seconds since the Mac started, not counting sleep: when sound first and last arrived.
    var firstUp: Double = 0
    var lastUp: Double = 0
    private var interrupted = false
    let lock = NSLock()
    init(name: String) { self.name = name }
    func open(dir: String) {
        lock.lock(); defer { lock.unlock() }
        let u = URL(fileURLWithPath: dir).appendingPathComponent("\(name).wav")
        try? FileManager.default.removeItem(at: u)
        url = u
        file = try? AVAudioFile(forWriting: u, settings: fileSettings, commonFormat: .pcmFormatFloat32, interleaved: false)
        recording = true
    }
    /// The source stopped for a while: fill the hole with silence when sound comes back.
    func markInterrupted() { lock.lock(); interrupted = true; converter = nil; lock.unlock() }
    func secondsSinceSound(_ now: Double) -> Double { lock.lock(); defer { lock.unlock() }; return now - lastUp }
    private func writeSilence(_ count: Int64, to file: AVAudioFile) {
        var left = count
        while left > 0 {
            let n = AVAudioFrameCount(min(left, 16000))
            guard let b = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: n), let d = b.floatChannelData else { return }
            b.frameLength = n
            d[0].update(repeating: 0, count: Int(n))
            do { try file.write(from: b) } catch { return }
            frames += Int64(n)
            left -= Int64(n)
        }
    }
    func write(_ buf: AVAudioPCMBuffer) {
        lock.lock(); defer { lock.unlock() }
        guard recording, let file = file else { return }   // nothing is kept before "go"
        var buf = buf
        // With echo cancellation on, some Macs hand over several microphone channels. Keep the first one.
        if buf.format.channelCount > 1, buf.format.commonFormat == .pcmFormatFloat32, !buf.format.isInterleaved,
           let src = buf.floatChannelData,
           let monoFmt = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: buf.format.sampleRate, channels: 1, interleaved: false),
           let m = AVAudioPCMBuffer(pcmFormat: monoFmt, frameCapacity: buf.frameLength), let dst = m.floatChannelData {
            m.frameLength = buf.frameLength
            dst[0].update(from: src[0], count: Int(buf.frameLength))
            buf = m
        }
        var out: AVAudioPCMBuffer = buf
        if buf.format.sampleRate != 16000 || buf.format.channelCount != 1 || buf.format.commonFormat != .pcmFormatFloat32 || buf.format.isInterleaved {
            if converter == nil || converterInput != buf.format {
                converter = AVAudioConverter(from: buf.format, to: target)
                converterInput = buf.format
            }
            guard let c = converter else { return }
            let cap = AVAudioFrameCount(Double(buf.frameLength) * 16000.0 / buf.format.sampleRate) + 64
            guard let o = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: cap) else { return }
            var consumed = false
            var err: NSError?
            c.convert(to: o, error: &err) { _, status in
                if consumed { status.pointee = .noDataNow; return nil }
                consumed = true; status.pointee = .haveData; return buf
            }
            if err != nil { return }
            out = o
        }
        if out.frameLength == 0 { return }
        if let ch = out.floatChannelData?[0] {
            var s: Float = 0
            let n = Int(out.frameLength)
            for i in 0..<n { s += ch[i] * ch[i] }
            rms = (s / Float(max(n, 1))).squareRoot()
        }
        let now = ProcessInfo.processInfo.systemUptime
        lastUp = now
        if frames == 0 {
            firstAt = Date().timeIntervalSince1970 - Double(out.frameLength) / 16000.0
            firstUp = now - Double(out.frameLength) / 16000.0
        } else if interrupted {
            writeSilence(silenceFrames(startedAt: firstUp, now: now, written: frames, incoming: Int64(out.frameLength)), to: file)
        }
        interrupted = false
        try? file.write(from: out)
        frames += Int64(out.frameLength)
    }
    func close() { lock.lock(); file = nil; recording = false; lock.unlock() }
}

let sys = Track(name: "system")
let mic = Track(name: "mic")
var engine = AVAudioEngine()
var scStream: SCStream?
var startedAt = Date()
var micPrepared = false

final class SysOutput: NSObject, SCStreamOutput, SCStreamDelegate {
    func stream(_ stream: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio, sb.isValid, let fd = CMSampleBufferGetFormatDescription(sb),
              let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(fd) else { return }
        var a = asbd.pointee
        guard let fmt = AVAudioFormat(streamDescription: &a) else { return }
        let n = AVAudioFrameCount(CMSampleBufferGetNumSamples(sb))
        guard n > 0, let buf = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: n) else { return }
        buf.frameLength = n
        let st = CMSampleBufferCopyPCMDataIntoAudioBufferList(sb, at: 0, frameCount: Int32(n), into: buf.mutableAudioBufferList)
        if st == noErr { sys.write(buf) }
    }
    func stream(_ stream: SCStream, didStopWithError error: Error) {
        emit(["event": "warning", "message": "system audio stream stopped: \(error.localizedDescription)"])
        let byUser = (error as? SCStreamError)?.code == .userStopped
        DispatchQueue.main.async { if stream === scStream { systemStopped(byUser: byUser) } }
    }
}
let sysOutput = SysOutput()
var finished = false
var signalSources: [DispatchSourceSignal] = []
var sysRecording = false
var didStart = false

func finish() {
    if finished { return }
    finished = true
    if micPrepared { engine.inputNode.removeTap(onBus: 0); engine.stop() }
    if sysRecording, let s = scStream {
        let done = DispatchSemaphore(value: 0)
        s.stopCapture { _ in done.signal() }
        _ = done.wait(timeout: .now() + 3)
    }
    sys.close(); mic.close()
    if didStart && !outDir.isEmpty {
        let timing: [String: Any] = ["mic": mic.firstAt, "system": sys.firstAt]
        if let d = try? JSONSerialization.data(withJSONObject: timing) { try? d.write(to: URL(fileURLWithPath: outDir).appendingPathComponent("timing.json")) }
        emit(["event": "stopped",
              "system": noSystem ? "" : (sys.url?.path ?? ""), "mic": noMic ? "" : (mic.url?.path ?? ""),
              "systemSeconds": Double(sys.frames) / 16000.0, "micSeconds": Double(mic.frames) / 16000.0,
              "durationSeconds": Date().timeIntervalSince(startedAt)])
    }
    exit(0)
}

// Prepares the microphone without starting it, so "go" is quick.
func prepareMic() {
    if noMic || micPrepared { return }
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .denied, .restricted: fail("Microphone access is denied. Allow it in System Settings, Privacy and Security, Microphone.", code: 3)
    default: break
    }
    let input = engine.inputNode
    enableEchoCancellation(input)
    let fmt = input.outputFormat(forBus: 0)
    input.installTap(onBus: 0, bufferSize: 4096, format: fmt) { buf, _ in mic.write(buf) }
    engine.prepare()
    micPrepared = true
}

// Turns on macOS's voice processing (the echo cancellation FaceTime uses), so sound coming out of the
// Mac's speakers is removed from the microphone and only the person at the Mac is recorded.
// If macOS refuses, recording carries on without it and the app falls back to voice matching.
func enableEchoCancellation(_ input: AVAudioInputNode) {
    if !echoCancel || input.isVoiceProcessingEnabled { return }
    do {
        try input.setVoiceProcessingEnabled(true)
        if #available(macOS 14.0, *) {
            // Do not turn down the meeting or other apps while recording.
            input.voiceProcessingOtherAudioDuckingConfiguration =
                AVAudioVoiceProcessingOtherAudioDuckingConfiguration(enableAdvancedDucking: false, duckingLevel: .min)
        }
        // Note: do not touch engine.mainMixerNode here. Connecting the output side makes the engine fail
        // to start (error -10875) while voice processing is on.
        emit(["event": "echo", "enabled": true])
    } catch {
        emit(["event": "warning", "message": "echo cancellation unavailable: \(error.localizedDescription)"])
        emit(["event": "echo", "enabled": false])
    }
}

func startMicNow() {
    if noMic { return }
    // Re-read the current microphone, in case headphones or another input were connected while standing by.
    if micPrepared {
        engine.inputNode.removeTap(onBus: 0)
        let input = engine.inputNode
        input.installTap(onBus: 0, bufferSize: 4096, format: input.outputFormat(forBus: 0)) { buf, _ in mic.write(buf) }
    }
    do { try engine.start() } catch { fail("Could not start the microphone: \(error.localizedDescription)", code: 4) }
}

var preparedStream: SCStream?

/// Sets up system audio capture without starting it. Calls back with the stream, or with what went wrong.
func makeStream(_ completion: @escaping (SCStream?, _ problem: String, _ code: Int32) -> Void) {
    SCShareableContent.getExcludingDesktopWindows(false, onScreenWindowsOnly: true) { content, error in
        guard let content = content, let display = content.displays.first else {
            completion(nil, "System audio capture needs Screen and System Audio Recording permission. Allow it in System Settings, Privacy and Security. (\(error?.localizedDescription ?? "no display"))", 2)
            return
        }
        let filter = SCContentFilter(display: display, excludingApplications: [], exceptingWindows: [])
        let cfg = SCStreamConfiguration()
        cfg.width = 2; cfg.height = 2
        cfg.minimumFrameInterval = CMTime(value: 1, timescale: 1)
        cfg.capturesAudio = true
        cfg.sampleRate = 16000
        cfg.channelCount = 1
        cfg.excludesCurrentProcessAudio = true
        let s = SCStream(filter: filter, configuration: cfg, delegate: sysOutput)
        do {
            try s.addStreamOutput(sysOutput, type: .audio, sampleHandlerQueue: DispatchQueue(label: "minutes.sys.audio"))
        } catch { completion(nil, "Could not attach to system audio: \(error.localizedDescription)", 4); return }
        completion(s, "", 0)
    }
}

func prepareSystem(_ completion: @escaping () -> Void) {
    if noSystem || preparedStream != nil { completion(); return }
    makeStream { stream, problem, code in
        guard let stream = stream else { fail(problem, code: code) }
        preparedStream = stream
        completion()
    }
}

// ---- bringing sound back when it stops during a recording (all on the main thread) ----

/// Keeps count of attempts for one source, and tells the app only when quick retries did not help.
final class Recovery {
    let source: String, message: String
    var tries = 0, lastTry = 0.0, reported = false
    init(source: String, message: String) { self.source = source; self.message = message }
    func due(_ now: Double) -> Bool { now - lastTry >= 4 }
    func began(_ now: Double) {
        tries += 1; lastTry = now
        if tries > 2 { report(message) }
    }
    func report(_ text: String) {
        if reported { return }
        reported = true
        emit(["event": "lost", "source": source, "message": text])
    }
    func soundIsBack() {
        if tries == 0 && !reported { return }
        emit(["event": "warning", "message": "\(source) sound is back after \(tries) tries"])
        tries = 0; lastTry = 0
        if reported { reported = false; if !micRecovery.reported && !sysRecovery.reported { emit(["event": "restored", "source": source]) } }
    }
}
let micRecovery = Recovery(source: "mic", message: "Your microphone stopped working, so your voice is not being recorded. Check that it is connected. Minutes keeps trying.")
let sysRecovery = Recovery(source: "system", message: "The meeting sound stopped, so only your microphone is being recorded. Minutes keeps trying.")
var systemDown = false, systemStoppedByUser = false, systemStarting = false

/// Starts again with the current microphone, for example after headphones were connected or removed.
func restartMic() {
    mic.markInterrupted()
    engine.inputNode.removeTap(onBus: 0)
    engine.stop()
    engine = AVAudioEngine()
    let input = engine.inputNode
    enableEchoCancellation(input)
    let fmt = input.outputFormat(forBus: 0)
    guard fmt.sampleRate > 0, fmt.channelCount > 0 else { return }   // no microphone right now
    input.installTap(onBus: 0, bufferSize: 4096, format: fmt) { buf, _ in mic.write(buf) }
    do { try engine.start() } catch { emit(["event": "warning", "message": "microphone restart failed: \(error.localizedDescription)"]) }
}

func systemStopped(byUser: Bool) {
    if finished || systemDown { return }
    systemDown = true
    sysRecording = false
    sys.markInterrupted()
    if byUser {
        // Stopped from the macOS menu bar. Respect that, but say what it means.
        systemStoppedByUser = true
        sysRecovery.report("Screen and system audio sharing was stopped in macOS, so only your microphone is being recorded. To record everyone again, stop this recording and start a new one.")
    }
}

func restartSystem() {
    systemStarting = true
    makeStream { stream, problem, _ in
        guard let stream = stream else {
            emit(["event": "warning", "message": "system audio restart failed: \(problem)"])
            DispatchQueue.main.async { systemStarting = false }
            return
        }
        DispatchQueue.main.async {
            if finished { return }
            scStream = stream
            stream.startCapture { err in
                DispatchQueue.main.async {
                    systemStarting = false
                    if let err = err { emit(["event": "warning", "message": "system audio restart failed: \(err.localizedDescription)"]); return }
                    if finished { stream.stopCapture { _ in }; return }
                    sysRecording = true
                    systemDown = false
                    sysRecovery.soundIsBack()
                }
            }
        }
    }
}

/// Runs every second during a recording.
func checkSources() {
    if finished { return }
    let now = ProcessInfo.processInfo.systemUptime
    if !noMic {
        // A working microphone delivers sound many times a second, even when it is quiet or muted.
        if mic.secondsSinceSound(now) < 2 { micRecovery.soundIsBack() }
        else if micRecovery.due(now) { micRecovery.began(now); restartMic() }
    }
    if systemDown && !systemStoppedByUser && !systemStarting && sysRecovery.due(now) { sysRecovery.began(now); restartSystem() }
}

func startSystemNow(_ completion: @escaping () -> Void) {
    guard !noSystem, let s = preparedStream else { completion(); return }
    s.startCapture { err in
        if let err = err { fail("Could not start system audio capture. Allow Screen and System Audio Recording in System Settings. (\(err.localizedDescription))", code: 2) }
        DispatchQueue.main.async {
            scStream = s
            sysRecording = true
            completion()
        }
    }
}

var recordingBegan = false
func beginRecording(into dir: String) {
    if recordingBegan { return }
    recordingBegan = true
    outDir = dir
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    if !noMic { mic.open(dir: dir) }
    if !noSystem { sys.open(dir: dir) }
    startedAt = Date()
    mic.lastUp = ProcessInfo.processInfo.systemUptime + 3   // the first sound may take a moment
    startMicNow()
    startSystemNow {
        didStart = true
        emit(["event": "started", "system": noSystem ? "" : (sys.url?.path ?? ""), "mic": noMic ? "" : (mic.url?.path ?? "")])
        Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { _ in
            let el = Date().timeIntervalSince(startedAt)
            emit(["event": "level", "system": Double(sys.rms), "mic": Double(mic.rms), "elapsed": el])
            checkSources()
            if maxSeconds > 0 && el >= maxSeconds { finish() }
        }
    }
}

// A recording that never starts gets 20 s; a standby helper that is never used is stopped by the app.
DispatchQueue.global().asyncAfter(deadline: .now() + 20) {
    if !didStart && recordingBegan { fail("The recorder could not start. Check that Minutes is allowed under Microphone and Screen and System Audio Recording in System Settings.", code: 2) }
}

// ---- signals and stdin commands ----
for sig in [SIGINT, SIGTERM] {
    signal(sig, SIG_IGN)
    let src = DispatchSource.makeSignalSource(signal: sig, queue: .main)
    src.setEventHandler { finish() }
    src.resume()
    signalSources.append(src)
}
Thread.detachNewThread {
    while let line = readLine() {
        let t = line.trimmingCharacters(in: .whitespaces)
        if t == "stop" { DispatchQueue.main.async { finish() }; return }
        if t.hasPrefix("go ") {
            let dir = String(t.dropFirst(3))
            DispatchQueue.main.async { beginRecording(into: dir) }
        }
    }
    DispatchQueue.main.async { finish() }   // stdin closed
}

// ---- start ----
if standby {
    prepareMic()
    prepareSystem { emit(["event": "ready"]) }
} else {
    if outDir.isEmpty { outDir = FileManager.default.currentDirectoryPath }
    prepareMic()
    prepareSystem { beginRecording(into: outDir) }
}
RunLoop.main.run()
