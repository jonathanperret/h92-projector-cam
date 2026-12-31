import Foundation
import SoundDevice

/// Takes the sound from the sound device "H92 projector", a plug-in of macOS that is installed apart, and hands it on. The
/// device is there for macOS as long as this has its connection. Without the plug-in, nothing happens.
final class Sound {
    /// 20 ms in one transfer
    static let part = Int(H92_SOUND_RATE) / 50 * 2
    private let port: UInt16
    private let play: (Data) throws -> Void
    private let lock = NSLock()
    private var file: Int32 = -1
    private var ended = false

    init(port: UInt16 = UInt16(H92_SOUND_PORT), play: @escaping (Data) throws -> Void) {
        (self.port, self.play) = (port, play)
        let thread = Thread { self.run() }
        thread.qualityOfService = .userInteractive
        thread.start()
    }
    /// The device goes.
    func stop() {
        lock.withLock {
            ended = true
            if file >= 0 { shutdown(file, SHUT_RDWR) }
        }
    }
    private func run() {
        while !lock.withLock({ ended }) {
            if connected() {
                say("The sound device \"H92 projector\" is there.")
                do { try passOn() } catch { say("The camera does not take the sound: \(error.localizedDescription)") }
            }
            close()
            // The plug-in is not installed, or macOS's sound server starts again
            Thread.sleep(forTimeInterval: 1)
        }
    }
    private func connected() -> Bool {
        let s = socket(AF_INET, SOCK_STREAM, 0)
        guard s >= 0, lock.withLock({ file = s; return !ended }) else { return false }
        var there = sockaddr_in()
        there.sin_family = sa_family_t(AF_INET)
        there.sin_port = port.bigEndian
        there.sin_addr.s_addr = INADDR_LOOPBACK.bigEndian
        let size = socklen_t(MemoryLayout<sockaddr_in>.size)
        return withUnsafePointer(to: &there) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(s, $0, size) }
        } == 0
    }
    /// Until the connection ends, or the camera fails
    private func passOn() throws {
        var part = Data(count: Sound.part)
        while true {
            let n = part.withUnsafeMutableBytes { recv(file, $0.baseAddress, Sound.part, MSG_WAITALL) }
            guard n == Sound.part else { return }
            try play(part)
        }
    }
    private func close() {
        lock.withLock {
            if file >= 0 { Darwin.close(file) }
            file = -1
        }
    }
}
