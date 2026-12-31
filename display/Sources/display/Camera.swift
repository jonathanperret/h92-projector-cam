import Foundation
import IOKit
import IOUSBHost

/// Where the pictures go. Any error ends it: a new one is made then.
protocol Link {
    func send(_ picture: NSMutableData) throws
}

/// The packet that begins each unit for the camera, as sdk/h92/src/usb/pictures.rs has it
enum Unit {
    static let head = 512
    /// Samples in one: 5 ms
    static let samples = 240

    private static func write(_ kind: UInt32, _ value: UInt32, to d: NSMutableData, at: Int) {
        d.replaceBytes(in: NSRange(location: at, length: 8), withBytes: Array("H92 unit".utf8))
        d.replaceBytes(in: NSRange(location: at + 8, length: 8), withBytes: [kind.littleEndian, value.littleEndian])
    }
    static func picture(_ p: NSMutableData) -> NSMutableData {
        let d = NSMutableData(length: head)!
        write(0, 0, to: d, at: 0)
        d.append(p as Data)
        return d
    }
    /// Samples of 16 bits, as many units as they need
    static func sound(_ s: Data) -> NSMutableData {
        let bytes = 2 * samples
        let count = (s.count + bytes - 1) / bytes
        let d = NSMutableData(length: count * head)!
        for i in 0..<count {
            let part = Array(s.dropFirst(i * bytes).prefix(bytes))
            write(1, UInt32(part.count / 2), to: d, at: i * head)
            d.replaceBytes(in: NSRange(location: i * head + 16, length: part.count), withBytes: part)
        }
        return d
    }
}

/// The app `display` on the camera: sdk/h92/src/usb/pictures.rs says what it wants. macOS has no driver for its interface,
/// so any program can open it.
final class Camera: Link {
    private let interface: IOUSBHostInterface
    private let pipe: IOUSBHostPipe
    /// Pictures and sound come from two threads, and a unit must not be interrupted: sound waits for one picture, 4 ms
    private let lock = NSLock()

    /// Nil if there is no camera with the app.
    init?() throws {
        // As the camera's app describes itself
        let wanted = IOUSBHostInterface.__createMatchingDictionary(
            withVendorID: 0x1209, productID: 1, bcdDevice: nil, interfaceNumber: nil, configurationValue: nil,
            interfaceClass: 0xFF, interfaceSubclass: 0x93, interfaceProtocol: 2, speed: nil, productIDArray: nil
        ).takeRetainedValue()
        let service = IOServiceGetMatchingService(kIOMainPortDefault, wanted)
        guard service != 0 else { return nil }
        defer { IOObjectRelease(service) }
        interface = try IOUSBHostInterface(__ioService: service, options: [], queue: nil, interestHandler: nil)
        pipe = try interface.copyPipe(withAddress: 2)
        // Whole units follow: forget the part of one that may have come before
        let number = UInt16(interface.interfaceDescriptor.pointee.bInterfaceNumber)
        let begin = IOUSBDeviceRequest(bmRequestType: 0x41, bRequest: 1, wValue: 0, wIndex: number, wLength: 0)
        try interface.__send(begin, data: nil, bytesTransferred: nil, completionTimeout: 1)
    }
    /// Why there is none. Our firmware and all its apps identify themselves alike, but only this app has the interface.
    static func missing() -> String {
        let any = IOUSBHostDevice.__createMatchingDictionary(
            withVendorID: 0x1209, productID: 1, bcdDevice: nil, deviceClass: nil, deviceSubclass: nil,
            deviceProtocol: nil, speed: nil, productIDArray: nil
        ).takeRetainedValue()
        let service = IOServiceGetMatchingService(kIOMainPortDefault, any)
        guard service != 0 else { return "There is no camera on USB. Waiting for it." }
        IOObjectRelease(service)
        return "The camera is on USB, but its app \"display\" does not run. Waiting for it."
    }
    /// Samples as SoundDevice.h has them. Beside the pictures, from another thread
    func play(_ samples: Data) throws { try pass(Unit.sound(samples)) }
    func send(_ picture: NSMutableData) throws { try pass(Unit.picture(picture)) }
    private func pass(_ units: NSMutableData) throws {
        try lock.withLock { try pipe.__sendIORequest(with: units, bytesTransferred: nil, completionTimeout: 1) }
    }
    deinit {
        interface.destroy()
    }
}

/// For tests: a Unix socket in the place of the camera, which gets the pictures alone.
final class Socket: Link {
    private let file: FileHandle

    init(_ path: String) throws {
        let s = socket(AF_UNIX, SOCK_STREAM, 0)
        file = FileHandle(fileDescriptor: s, closeOnDealloc: true)
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { path.utf8CString.withUnsafeBytes($0.copyMemory) }
        let size = socklen_t(MemoryLayout<sockaddr_un>.size)
        let result = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(s, $0, size) }
        }
        if result != 0 { throw POSIXError(.init(rawValue: errno) ?? .EIO) }
    }
    func send(_ picture: NSMutableData) throws {
        try file.write(contentsOf: picture as Data)
    }
}

/// Sends the newest picture for as long as the program runs, whenever a camera is there.
func sendForever(_ pictures: Newest) {
    let path = ProcessInfo.processInfo.environment["H92_DISPLAY"]
    say("Looking for the camera, with its app \"display\".")
    /// What was last said of a camera that is not there
    var told = ""
    while true {
        do {
            if let link: Link = try path.map(Socket.init) ?? Camera() {
                say("The camera is there.")
                told = ""
                let sound = (link as? Camera).map { camera in Sound(play: camera.play) }
                defer { sound?.stop() }
                while true {
                    if let picture = pictures.next() { try autoreleasepool { try link.send(picture) } }
                }
            }
            let why = Camera.missing()
            if why != told { say(why) }
            told = why
        } catch {
            let e = error as NSError
            let code = String(UInt32(truncatingIfNeeded: e.code), radix: 16)
            say("The camera is lost: \(e.localizedDescription) (\(e.domain), 0x\(code)). Looking for it again.")
        }
        Thread.sleep(forTimeInterval: 0.5)
    }
}
