// A display of macOS whose picture the camera projects. It is there while this program runs.
import AppKit
import VirtualDisplay

func say(_ text: String) {
    print(text)
    fflush(stdout)
}

// A shell script starts its background programs with SIGINT ignored
signal(SIGINT, SIG_DFL)
signal(SIGTERM, SIG_DFL)

// The connection to the window server, which the capture needs, without a place in the Dock
let application = NSApplication.shared
application.setActivationPolicy(.prohibited)

guard CGPreflightScreenCaptureAccess() else {
    CGRequestScreenCaptureAccess()
    say(
        """
        macOS must first allow this program to record the screen: System Settings > Privacy & Security >
        Screen & System Audio Recording. Switch on the app that you have started it from, such as Terminal,
        quit that app, and start this program again.
        """)
    exit(1)
}
// The smallest 4:3 display that System Settings lists, to place it. The capture reduces its picture.
guard let made = VirtualDisplay(name: "H92 projector", width: 800, height: 600) else {
    say("This version of macOS does not let the program make a display.")
    exit(1)
}
say("The display \"H92 projector\" is there. Control-C ends the program and removes it.")

let pictures = Newest()
let capture = Capture(made.displayID, pictures)
// Else macOS slows down a program without windows
let activity = ProcessInfo.processInfo.beginActivity(
    options: [.userInitiatedAllowingIdleSystemSleep, .latencyCritical], reason: "Pictures for the projector")
Task { await capture.start() }
let sender = Thread { sendForever(pictures) }
sender.qualityOfService = .userInteractive
sender.start()
application.run()
