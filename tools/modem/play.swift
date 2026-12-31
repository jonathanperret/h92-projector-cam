// The Mac's sound for modem.py. It plays the samples that come on the input, 32-bit floats, on the built-in speakers, and
// with --record gives what the built-in microphone hears meanwhile on the output, in the same format. What it did is a
// line of JSON on the error output.
//
//     play devices
//     play LIMIT BASE both|left|right PAUSE [--record]
//
// LIMIT is the most that peak and system volume may be together, in dB. It takes the two devices by name and changes no
// setting. **The mute and volume keys are the emergency stop**: if the speakers are muted, or their volume is below BASE,
// in dB, nothing sounds, and what sounds stops within 0.1 s; exit code 3. So does a volume that brings the sum above
// LIMIT, with exit code 1. It keeps watching for PAUSE seconds after the sound. The samples stay in memory.
//
// H92_FAKE_VOLUME, a file with the volume in dB and 0 or 1 for muted, is for tests: no device is started then.
import AVFoundation
import CoreAudio
import Foundation

let rate = 48_000.0

func say(_ d: [String: Any]) {
    FileHandle.standardError.write(try! JSONSerialization.data(withJSONObject: d) + Data("\n".utf8))
}
func fail(_ text: String, code: Int32 = 1) -> Never {
    say(["error": text])
    exit(code)
}

struct Device {
    let id: AudioObjectID, scope: AudioObjectPropertyScope

    static func value<T>(_ id: AudioObjectID, _ what: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope,
        _ element: AudioObjectPropertyElement, _ empty: T) -> T? {
        var at = AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: element)
        var size = UInt32(MemoryLayout<T>.size), result = empty
        let done = withUnsafeMutablePointer(to: &result) { AudioObjectGetPropertyData(id, &at, 0, nil, &size, $0) }
        return done == noErr ? result : nil
    }
    static func text(_ id: AudioObjectID, _ what: AudioObjectPropertySelector) -> String {
        let none: Unmanaged<CFString>? = nil
        return (value(id, what, kAudioObjectPropertyScopeGlobal, 0, none) ?? nil)?.takeRetainedValue() as String? ?? ""
    }
    init(_ uid: String, _ scope: AudioObjectPropertyScope) {
        var at = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDevices, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
        var size = UInt32(0)
        let system = AudioObjectID(kAudioObjectSystemObject)
        AudioObjectGetPropertyDataSize(system, &at, 0, nil, &size)
        var ids = [AudioObjectID](repeating: 0, count: Int(size) / 4)
        AudioObjectGetPropertyData(system, &at, 0, nil, &size, &ids)
        guard let id = ids.first(where: { Device.text($0, kAudioDevicePropertyDeviceUID) == uid }) else { fail("this Mac has no \(uid)") }
        (self.id, self.scope) = (id, scope)
    }
    /// Of the whole device, or the largest of its first two channels
    func most<T: Comparable>(_ what: AudioObjectPropertySelector, _ empty: T) -> T? {
        Device.value(id, what, scope, 0, empty) ?? [1, 2].compactMap { Device.value(id, what, scope, $0, empty) }.max()
    }
    var name: String { Device.text(id, kAudioObjectPropertyName) }
    var nominal: Double { Device.value(id, kAudioDevicePropertyNominalSampleRate, kAudioObjectPropertyScopeGlobal, 0, 0.0) ?? 0 }
    var domain: UInt32 { Device.value(id, kAudioDevicePropertyClockDomain, kAudioObjectPropertyScopeGlobal, 0, UInt32(0)) ?? 0 }
    var decibels: Double? { most(kAudioDevicePropertyVolumeDecibels, Float32(0)).map(Double.init) }
    var scalar: Double? { most(kAudioDevicePropertyVolumeScalar, Float32(0)).map(Double.init) }
    var muted: Bool { most(kAudioDevicePropertyMute, UInt32(0)) == 1 }
    func check() {
        let f = Device.value(id, kAudioDevicePropertyStreamFormat, scope, 0, AudioStreamBasicDescription())
        guard let f, f.mFormatID == kAudioFormatLinearPCM, f.mFormatFlags & kAudioFormatFlagIsFloat != 0, f.mBitsPerChannel == 32
        else { fail("\(name): not the usual sample format") }
        guard nominal == rate else { fail("\(name) runs at \(nominal) samples a second, not 48000, and this program does not change it") }
    }
}
func permission() -> Int { AVCaptureDevice.authorizationStatus(for: .audio).rawValue }

let speakers = Device("BuiltInSpeakerDevice", kAudioObjectPropertyScopeOutput)
let microphone = Device("BuiltInMicrophoneDevice", kAudioObjectPropertyScopeInput)
let words = Array(CommandLine.arguments.dropFirst())

if words.first == "devices" {
    var d: [String: Any] = ["speakers": speakers.name, "microphone": microphone.name, "muted": speakers.muted, "rate": speakers.nominal]
    d["microphone_rate"] = microphone.nominal
    d["same_clock"] = speakers.domain != 0 && speakers.domain == microphone.domain
    d["volume"] = speakers.scalar
    d["db"] = speakers.decibels
    d["gain"] = microphone.decibels
    d["permission"] = ["not asked yet", "restricted", "refused", "granted"][permission()]
    say(d)
    exit(0)
}
guard words.count >= 4, let asked = Double(words[0]), let base = Double(words[1]), let pause = Double(words[3]),
    let channel = ["both", "left", "right"].firstIndex(of: words[2])
else { fail("the words are not understood") }
let recording = words.contains("--record")
// Whatever the command line says: the camera's run, which does not record here, has a lower ceiling than the Mac alone
let highestPeak = recording ? 0.0 : -30.0
let limit = min(asked, recording ? 0.0 : -37.0)
let samples = FileHandle.standardInput.readDataToEndOfFile().withUnsafeBytes { Array($0.bindMemory(to: Float32.self)) }
let peak = 20 * log10(Double(samples.map(abs).max() ?? 0) + 1e-12)
guard !samples.isEmpty, samples.count <= Int(20 * rate), samples.allSatisfy(\.isFinite) else { fail("no samples, or more than 20 s") }
guard peak <= highestPeak + 0.01 else { fail("refused: a peak of \(peak) dB of full scale") }
let fake = ProcessInfo.processInfo.environment["H92_FAKE_VOLUME"]
/// The volume in dB, nil if unknown, and whether it is muted
func volume() -> (Double?, Bool) {
    guard let fake else { return (speakers.decibels, speakers.muted) }
    let words = ((try? String(contentsOfFile: fake, encoding: .utf8)) ?? "").split(separator: " ").compactMap { Double($0) }
    return words.count == 2 ? (words[0], words[1] != 0) : (nil, true)
}
/// Why it may not sound now, if so, and the exit code
func objection() -> (String, Int32)? {
    let (now, muted) = volume()
    if muted { return ("EMERGENCY STOP: the speakers are muted", 3) }
    guard let now else { return ("the system volume is unknown", 1) }
    if now < base - 0.01 { return (String(format: "EMERGENCY STOP: the volume was turned down, from %.1f to %.1f dB", base, now), 3) }
    return peak + now <= limit + 0.01 ? nil : (String(format: "refused: peak and system volume are %.1f dB, above %.1f", peak + now, limit), 1)
}
if let (why, code) = objection() { fail(why, code: code) }
speakers.check()

let lock = NSLock()
var at = 0, stopped = false, heard: [Float32] = []
var gain: Float32 = 1
heard.reserveCapacity(samples.count + 96_000)

func run(_ device: Device, _ work: @escaping AudioDeviceIOBlock) -> () -> Void {
    var proc: AudioDeviceIOProcID?
    guard AudioDeviceCreateIOProcIDWithBlock(&proc, device.id, nil, work) == noErr, AudioDeviceStart(device.id, proc) == noErr
    else { fail("\(device.name) does not start") }
    return { AudioDeviceStop(device.id, proc); AudioDeviceDestroyIOProcID(device.id, proc!) }
}
var ends: [() -> Void] = []
if recording && fake == nil {
    microphone.check()
    if permission() == 0 {
        let answered = DispatchSemaphore(value: 0)
        AVCaptureDevice.requestAccess(for: .audio) { _ in answered.signal() }
        _ = answered.wait(timeout: .now() + 30)
    }
    guard permission() == 3 else { fail("macOS does not let this program use the microphone. The owner can allow it for the app that runs this terminal") }
    ends.append(run(microphone) { _, input, _, _, _ in
        let b = input.pointee.mBuffers, channels = Int(b.mNumberChannels)
        guard let data = b.mData?.assumingMemoryBound(to: Float32.self), channels > 0 else { return }
        lock.withLock { for i in 0..<Int(b.mDataByteSize) / 4 / channels { heard.append(data[i * channels]) } }
    })
    Thread.sleep(forTimeInterval: 0.3)      // the converter settles
    lock.withLock { heard.removeAll(keepingCapacity: true) }
}
let began = Date()
if fake == nil { ends.append(run(speakers) { _, _, _, output, _ in
    lock.withLock {
        var frames = 0
        let start = gain
        for b in UnsafeMutableAudioBufferListPointer(output) {
            guard let data = b.mData?.assumingMemoryBound(to: Float32.self), b.mNumberChannels > 0 else { continue }
            let channels = Int(b.mNumberChannels)
            frames = Int(b.mDataByteSize) / 4 / channels
            gain = start
            for i in 0..<frames {
                // Faded over 20 ms when it must stop
                if stopped { gain = max(0, gain - 1 / 960) }
                let s = at + i < samples.count ? samples[at + i] * gain : 0
                for c in 0..<channels { data[i * channels + c] = channel == 0 || c == channel - 1 ? s : 0 }
            }
        }
        at += frames
    }
}) }
// Half a second more: what still sounds, and the delay of the devices
var why: (String, Int32)?
while lock.withLock({ at < samples.count + 24_000 }) && why == nil {
    Thread.sleep(forTimeInterval: 0.05)
    if fake != nil { at = Int(-began.timeIntervalSinceNow * rate) }
    why = objection()
    if why != nil { lock.withLock { stopped = true } }
}
if why != nil { Thread.sleep(forTimeInterval: 0.1) }
ends.reversed().forEach { $0() }
if let (text, code) = why { fail("stopped while it played. " + text, code: code) }
let over = Date()
while -over.timeIntervalSinceNow < pause {
    if let (text, code) = objection() { fail("after the sound. " + text, code: code) }
    Thread.sleep(forTimeInterval: 0.05)
}
say(["peak": peak, "db": volume().0 ?? 0, "heard": heard.count])
if recording { FileHandle.standardOutput.write(heard.withUnsafeBytes { Data($0) }) }
