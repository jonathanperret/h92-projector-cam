import CoreMedia
import ScreenCaptureKit

/// Takes the pictures of one display, when they change, 60 a second at most.
final class Capture: NSObject, SCStreamOutput, SCStreamDelegate {
    private let id: CGDirectDisplayID
    private let pictures: Newest
    private var stream: SCStream?
    private let queue = DispatchQueue(label: "pictures", qos: .userInteractive)

    init(_ id: CGDirectDisplayID, _ pictures: Newest) {
        (self.id, self.pictures) = (id, pictures)
    }
    /// Tries until it works: a new display is not there at once.
    func start() async {
        while true {
            do {
                let all = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
                if let found = all.displays.first(where: { $0.displayID == id }) {
                    let c = SCStreamConfiguration()
                    (c.width, c.height) = display
                    c.pixelFormat = kCVPixelFormatType_32BGRA
                    c.colorSpaceName = CGColorSpace.sRGB
                    c.minimumFrameInterval = CMTime(value: 1, timescale: 60)
                    let filter = SCContentFilter(display: found, excludingWindows: [])
                    let s = SCStream(filter: filter, configuration: c, delegate: self)
                    try s.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
                    try await s.startCapture()
                    stream = s
                    return
                }
            } catch {
                say("The display cannot be captured: \(error.localizedDescription)")
            }
            try? await Task.sleep(for: .milliseconds(500))
        }
    }
    func stream(_: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of _: SCStreamOutputType) {
        // Without a picture if nothing has changed
        if let buffer = sample.imageBuffer, let picture = convert(buffer) { pictures.put(picture) }
    }
    func stream(_: SCStream, didStopWithError error: Error) {
        if (error as? SCStreamError)?.code == .userStopped { exit(0) }
        say("The capture has stopped: \(error.localizedDescription)")
        Task { await start() }
    }
}
