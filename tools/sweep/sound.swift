// The Mac's sound for sweep.py and ../letters/letters.py, which start this program: one request in JSON on each line of the input, one answer on
// each line of the output. It ends, and with it any sound, when the input ends.
//
// It uses the built-in speakers and the built-in microphone, each by its name, and changes no setting of the Mac. The
// samples stay in memory.
import AVFoundation
import AppKit
import CoreAudio
import Foundation

struct Trouble: Error { let text: String }

/// The loudest that a tone can be, in dB of full scale, whatever is asked for
let ceiling = -30.0
let longest = 1.0
let fade = 0.03

// MARK: Devices

func address(_ selector: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal,
    _ element: AudioObjectPropertyElement = kAudioObjectPropertyElementMain) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(mSelector: selector, mScope: scope, mElement: element)
}
/// A property that is a plain value; nil if the device has none.
func value<T>(_ id: AudioObjectID, _ at: AudioObjectPropertyAddress, _ empty: T) -> T? {
    var at = at, size = UInt32(MemoryLayout<T>.size), result = empty
    let done = withUnsafeMutablePointer(to: &result) { AudioObjectGetPropertyData(id, &at, 0, nil, &size, $0) }
    return done == noErr ? result : nil
}
func text(_ id: AudioObjectID, _ selector: AudioObjectPropertySelector) -> String {
    let none: Unmanaged<CFString>? = nil
    return (value(id, address(selector), none) ?? nil)?.takeRetainedValue() as String? ?? ""
}
func allDevices() -> [AudioObjectID] {
    var at = address(kAudioHardwarePropertyDevices), size = UInt32(0)
    let system = AudioObjectID(kAudioObjectSystemObject)
    guard AudioObjectGetPropertyDataSize(system, &at, 0, nil, &size) == noErr else { return [] }
    var ids = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
    guard AudioObjectGetPropertyData(system, &at, 0, nil, &size, &ids) == noErr else { return [] }
    return ids
}

struct Device {
    let id: AudioObjectID, scope: AudioObjectPropertyScope
    var name: String { text(id, kAudioObjectPropertyName) }
    /// Samples a second: as the device is set, and as measured while it runs
    var rate: Double { value(id, address(kAudioDevicePropertyNominalSampleRate), 0.0) ?? 0 }
    var measured: Double { value(id, address(kAudioDevicePropertyActualSampleRate), 0.0) ?? 0 }

    /// The built-in one of this direction, never another: a headphone socket has an identifier of its own.
    static func builtIn(_ uid: String, _ scope: AudioObjectPropertyScope) throws -> Device {
        for id in allDevices() where text(id, kAudioDevicePropertyDeviceUID) == uid { return Device(id: id, scope: scope) }
        throw Trouble(text: "this Mac has no \(uid)")
    }
    static func speakers() throws -> Device { try builtIn("BuiltInSpeakerDevice", kAudioObjectPropertyScopeOutput) }
    static func microphone() throws -> Device { try builtIn("BuiltInMicrophoneDevice", kAudioObjectPropertyScopeInput) }

    /// Of the whole device, or of its first channel
    private func setting<T>(_ selector: AudioObjectPropertySelector, _ empty: T) -> T? {
        value(id, address(selector, scope), empty) ?? value(id, address(selector, scope, 1), empty)
    }
    var described: [String: Any] {
        var d: [String: Any] = ["name": name, "rate": rate]
        d["volume"] = setting(kAudioDevicePropertyVolumeScalar, Float32(0)).map { Double($0) }
        d["db"] = setting(kAudioDevicePropertyVolumeDecibels, Float32(0)).map { Double($0) }
        d["muted"] = setting(kAudioDevicePropertyMute, UInt32(0)).map { $0 != 0 }
        return d
    }
    func checkFormat() throws {
        let f = value(id, address(kAudioDevicePropertyStreamFormat, scope), AudioStreamBasicDescription())
        guard let f, f.mFormatID == kAudioFormatLinearPCM, f.mFormatFlags & kAudioFormatFlagIsFloat != 0, f.mBitsPerChannel == 32
        else { throw Trouble(text: "\(name): not the usual sample format") }
    }
}

// MARK: Playing and listening

final class Running {
    let device: Device
    private var proc: AudioDeviceIOProcID?
    init(_ device: Device, _ work: @escaping AudioDeviceIOBlock) throws {
        self.device = device
        try device.checkFormat()
        guard AudioDeviceCreateIOProcIDWithBlock(&proc, device.id, nil, work) == noErr, AudioDeviceStart(device.id, proc) == noErr
        else { throw Trouble(text: "\(device.name) does not start") }
    }
}

final class Player {
    private let lock = NSLock()
    private var tone: (step: Double, amplitude: Double, count: Int, fade: Int)?
    private var at = 0
    /// Samples given as they are, in slots that begin and end in silence
    private var queue: [Float32] = [], next = 0, slot = 1
    private var running: Running?
    var rate: Double { running!.device.rate }

    func start(_ device: Device) throws {
        running = try Running(device) { [self] _, _, _, output, _ in fill(UnsafeMutableAudioBufferListPointer(output)) }
    }
    func play(hz: Double, level: Double, seconds: Double) throws {
        guard level <= ceiling, seconds <= longest, hz >= 15_000, hz < rate / 2 else { throw Trouble(text: "refused: \(hz) Hz, \(level) dB, \(seconds) s") }
        lock.withLock {
            tone = (2 * .pi * hz / rate, pow(10, level / 20), Int(seconds * rate), Int(fade * rate))
            at = 0
        }
    }
    func play(_ samples: [Float32], slot: Int) throws {
        // A little more, for the rounding
        let most = Float32(pow(10, ceiling / 20) * 1.0001)
        guard slot > 0, samples.allSatisfy({ abs($0) <= most }) else { throw Trouble(text: "refused: too loud") }
        lock.withLock {
            queue.removeFirst(next)
            (next, self.slot) = (0, slot)
            queue += samples
        }
    }
    var left: Double { lock.withLock { Double(queue.count - next) / rate } }
    /// Ends the queue with the slot under way.
    func hush() {
        lock.withLock { queue.removeLast(queue.count - min(queue.count, (next + slot - 1) / slot * slot)) }
    }
    private func fill(_ buffers: UnsafeMutableAudioBufferListPointer) {
        lock.withLock {
            var frames = 0
            for b in buffers {
                guard let data = b.mData?.assumingMemoryBound(to: Float32.self), b.mNumberChannels > 0 else { continue }
                let channels = Int(b.mNumberChannels)
                frames = Int(b.mDataByteSize) / 4 / channels
                for i in 0..<frames {
                    let s = tone == nil && next + i < queue.count ? queue[next + i] : sample(at + i)
                    for c in 0..<channels { data[i * channels + c] = s }
                }
            }
            if tone != nil { at += frames } else { next = min(next + frames, queue.count) }
        }
    }
    private func sample(_ i: Int) -> Float32 {
        guard let t = tone, i < t.count else { return 0 }
        let edge = min(i, t.count - 1 - i)
        let gain = edge < t.fade ? (1 - cos(.pi * Double(edge) / Double(t.fade))) / 2 : 1
        return Float32(sin(t.step * Double(i)) * t.amplitude * gain)
    }
}

final class Listener {
    private let lock = NSLock()
    private var samples: [Float32] = []
    /// Of `samples`, those wanted, and how many are still to be left out before
    private var wanted = 0, skip = 0
    private let full = DispatchSemaphore(value: 0)
    private var running: Running?
    var device: Device { running!.device }

    func start(_ device: Device) throws {
        running = try Running(device) { [self] _, input, _, _, _ in take(input.pointee.mBuffers) }
    }
    /// The first channel
    private func take(_ b: AudioBuffer) {
        guard let data = b.mData?.assumingMemoryBound(to: Float32.self), b.mNumberChannels > 0 else { return }
        let channels = Int(b.mNumberChannels), frames = Int(b.mDataByteSize) / 4 / channels
        lock.withLock {
            guard wanted > 0 else { return }
            let from = min(skip, frames)
            skip -= from
            for i in from..<frames where samples.count < wanted { samples.append(data[i * channels]) }
            if samples.count == wanted { wanted = 0; full.signal() }
        }
    }
    /// What comes from `after` seconds from now on
    func hear(after: Double, seconds: Double) throws -> [Double] {
        lock.withLock {
            samples = []
            samples.reserveCapacity(Int(seconds * device.rate))
            (skip, wanted) = (Int(after * device.rate), Int(seconds * device.rate))
        }
        guard full.wait(timeout: .now() + after + seconds + 1) == .success else {
            throw Trouble(text: "no samples come from \(device.name)")
        }
        return lock.withLock { samples.map(Double.init) }
    }
}

/// The question that macOS asks, if it has not been asked yet. Its answer is taken as it is.
func permission() -> String {
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .authorized: return "granted"
    case .notDetermined: return "not asked yet"
    default: return "refused"
    }
}
func askForMicrophone() throws {
    if permission() == "not asked yet" {
        let answered = DispatchSemaphore(value: 0)
        AVCaptureDevice.requestAccess(for: .audio) { _ in answered.signal() }
        _ = answered.wait(timeout: .now() + 30)
    }
    guard permission() == "granted" else {
        throw Trouble(text: "macOS does not let this program use the microphone (\(permission())). "
            + "The owner can allow it for the app that runs this terminal: System Settings, Privacy & Security, Microphone")
    }
}

// MARK: Analysis

/// Half the width of the band around a tone, and where the bands beside it are, in Hz. The clocks of the two devices
/// differ by a few hertz at most.
let half = 20.0, beside = 60.0...150.0
let piece = 0.3

/// The level near `hz`, in dB of a full-scale sine, in a band of 40 Hz: `band` around it, `beside` the mean of what is on
/// both sides, for a band of the same width. The power is the mean over pieces of 0.3 s.
func level(_ samples: [Double], rate: Double, hz: Double) throws -> [String: Double] {
    let n = min(samples.count, Int(piece * rate))
    guard n > 1000, hz + beside.upperBound < rate / 2 else { throw Trouble(text: "\(hz) Hz cannot be told at \(rate) samples a second") }
    let window = (0..<n).map { 0.5 - 0.5 * cos(2 * .pi * (Double($0) + 0.5) / Double(n)) }
    let scale = 4 / (Double(n) * window.reduce(0) { $0 + $1 * $1 })
    let width = rate / Double(n)
    var inside = 0.0, outside = 0.0, bins = (0, 0)
    for start in stride(from: 0, through: samples.count - n, by: n) {
        let x = (0..<n).map { samples[start + $0] * window[$0] }
        for bin in Int((hz - beside.upperBound) / width)...Int((hz + beside.upperBound) / width) {
            let off = abs(Double(bin) * width - hz)
            guard off <= half || beside.contains(off) else { continue }
            // Goertzel's algorithm
            let w = 2 * cos(2 * .pi * Double(bin) / Double(n))
            var a = 0.0, b = 0.0
            for s in x { (a, b) = (s + w * a - b, a) }
            let power = (a * a + b * b - w * a * b) * scale
            if off <= half { inside += power; bins.0 += 1 } else { outside += power; bins.1 += 1 }
        }
    }
    let pieces = Double(samples.count / n)
    let db = { (p: Double) in 10 * log10(max(p, 1e-20)) }
    return ["band": db(inside / pieces), "beside": db(outside / Double(bins.1) * Double(bins.0) / pieces)]
}
func levels(_ samples: [Double], rate: Double, hz: [Double]) throws -> [String: Any] {
    // A converter's samples are never all the same, even in silence
    ["levels": try hz.map { try level(samples, rate: rate, hz: $0) }, "dead": Set(samples.prefix(5000)).count == 1,
        "peak": samples.map(abs).max() ?? 0]
}

// MARK: Chart

/// `ways`: for each a title, a remark, and the points: hz, noise and, but for a run without tones, tone.
func chart(_ ways: [[String: Any]], title: String, file: String) throws {
    let size = CGSize(width: 1120, height: 500), factor = 2.0
    guard let c = CGContext(data: nil, width: Int(size.width * factor), height: Int(size.height * factor), bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    else { throw Trouble(text: "no room for the chart") }
    c.scaleBy(x: factor, y: factor)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: false)
    func color(_ hex: Int) -> NSColor {
        NSColor(srgbRed: Double(hex >> 16) / 255, green: Double(hex >> 8 & 255) / 255, blue: Double(hex & 255) / 255, alpha: 1)
    }
    let ink = color(0x191919), second = color(0x666666), grid = color(0xe4e4e4), surface = color(0xffffff)
    let series = [("tone", "Tone", color(0x257de0)), ("noise", "Noise in the same 40 Hz", color(0xf47230))]
    func write(_ s: String, _ x: Double, _ y: Double, _ size: Double, _ color: NSColor, bold: Bool = false, align: Double = 0) {
        let font = NSFont.monospacedDigitSystemFont(ofSize: size, weight: bold ? .semibold : .regular)
        let t = NSAttributedString(string: s, attributes: [.font: font, .foregroundColor: color])
        t.draw(at: CGPoint(x: x - align * t.size().width, y: y))
    }
    surface.setFill()
    CGRect(origin: .zero, size: size).fill()
    write(title, 24, size.height - 40, 17, ink, bold: true)
    let points = ways.map { $0["points"] as? [[String: Double]] ?? [] }
    let all = points.joined()
    let values = all.flatMap { p in series.compactMap { p[$0.0] } }
    guard let low = values.min(), let high = values.max(), let first = all.map({ $0["hz"]! }).min(), let last = all.map({ $0["hz"]! }).max()
    else { throw Trouble(text: "nothing to draw") }
    let bottom = (low / 10).rounded(.down) * 10, top = max((high / 10).rounded(.up) * 10, bottom + 20)
    var x = 24.0
    for (key, name, tint) in series where all.contains(where: { $0[key] != nil }) {
        tint.setFill()
        NSBezierPath(roundedRect: CGRect(x: x, y: size.height - 62, width: 18, height: 3), xRadius: 1.5, yRadius: 1.5).fill()
        write(name, x + 25, size.height - 69, 12, second)
        x += 60 + 6.6 * Double(name.count)
    }
    for (i, way) in ways.enumerated() {
        let plot = CGRect(x: 70 + Double(i) * 540, y: 56, width: 470, height: 310)
        write(way["title"] as? String ?? "", plot.minX, plot.maxY + 34, 14, ink, bold: true)
        write(way["remark"] as? String ?? "", plot.minX, plot.maxY + 15, 12, second)
        let place = { (hz: Double, db: Double) in
            CGPoint(x: plot.minX + 10 + (hz - first) / max(last - first, 1) * (plot.width - 20), y: plot.minY + (db - bottom) / (top - bottom) * plot.height)
        }
        for db in stride(from: bottom, through: top, by: top - bottom > 80 ? 20 : 10) {
            grid.setFill()
            CGRect(x: plot.minX, y: place(first, db).y, width: plot.width, height: 1).fill()
            write(String(format: "%.0f", db), plot.minX - 8, place(first, db).y - 7, 11, second, align: 1)
        }
        for hz in stride(from: (first / 1000).rounded(.up) * 1000, through: last, by: 1000) {
            write(String(format: "%.0f", hz / 1000), place(hz, bottom).x, plot.minY - 20, 11, second, align: 0.5)
        }
        write("kHz", plot.maxX, plot.minY - 38, 11, second, align: 1)
        if i == 0 { write("dB of full scale", plot.minX - 46, plot.minY - 38, 11, second) }
        // The tone last, on top
        for (key, _, tint) in series.reversed() {
            let line = NSBezierPath(), here = points[i].filter { $0[key] != nil }.sorted { $0["hz"]! < $1["hz"]! }.map { place($0["hz"]!, $0[key]!) }
            guard let start = here.first else { continue }
            line.move(to: start)
            here.dropFirst().forEach { line.line(to: $0) }
            line.lineWidth = 2
            line.lineJoinStyle = .round
            tint.setStroke()
            line.stroke()
            for p in here {
                for (r, fill) in [(6.0, surface), (4.0, tint)] {
                    fill.setFill()
                    NSBezierPath(ovalIn: CGRect(x: p.x - r, y: p.y - r, width: 2 * r, height: 2 * r)).fill()
                }
            }
        }
    }
    guard let image = c.makeImage(), let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    else { throw Trouble(text: "no picture") }
    try png.write(to: URL(fileURLWithPath: file))
}

// MARK: Requests

let player = Player(), listener = Listener()

func answer(_ r: [String: Any]) throws -> [String: Any] {
    func number(_ name: String) throws -> Double {
        guard let n = r[name] as? Double else { throw Trouble(text: "\(name) is missing") }
        return n
    }
    let hz = r["hz"] as? [Double] ?? []
    switch r["do"] as? String {
    case "devices":
        // The default output is told, never changed
        let chosen = value(AudioObjectID(kAudioObjectSystemObject), address(kAudioHardwarePropertyDefaultOutputDevice), AudioObjectID(0)) ?? 0
        return ["speakers": try Device.speakers().described, "microphone": try Device.microphone().described,
            "chosen": text(chosen, kAudioObjectPropertyName), "permission": permission()]
    case "start":
        if r["listen"] as? Bool != false {
            try askForMicrophone()
            try listener.start(Device.microphone())
        }
        if r["play"] as? Bool == true { try player.start(Device.speakers()) }
        Thread.sleep(forTimeInterval: 0.5)
        return ["microphone": try Device.microphone().measured, "speakers": try Device.speakers().measured]
    case "tone":
        try player.play(hz: number("at"), level: number("level"), seconds: number("seconds"))
        return [:]
    case "samples":
        guard let d = Data(base64Encoded: r["samples"] as? String ?? "") else { throw Trouble(text: "no samples") }
        try player.play(d.withUnsafeBytes { Array($0.bindMemory(to: Float32.self)) }, slot: Int(number("slot")))
        return [:]
    case "left": return ["seconds": player.left]
    case "hush":
        player.hush()
        return [:]
    case "hear":
        return try levels(listener.hear(after: number("after"), seconds: number("seconds")), rate: listener.device.rate, hz: hz)
    case "levels":
        guard let d = Data(base64Encoded: r["samples"] as? String ?? "") else { throw Trouble(text: "no samples") }
        let samples = d.withUnsafeBytes { $0.bindMemory(to: Int16.self).map { Double(Int16(littleEndian: $0)) / 32768 } }
        return try levels(samples, rate: number("rate"), hz: hz)
    case "chart":
        try chart(r["ways"] as? [[String: Any]] ?? [], title: r["title"] as? String ?? "", file: r["file"] as? String ?? "")
        return [:]
    default: throw Trouble(text: "an unknown request")
    }
}
while let line = readLine() {
    var result: [String: Any]
    do { result = try answer(try JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any] ?? [:]) }
    catch let t as Trouble { result = ["error": t.text] }
    catch { result = ["error": "\(error)"] }
    FileHandle.standardOutput.write(try JSONSerialization.data(withJSONObject: result) + Data("\n".utf8))
}
