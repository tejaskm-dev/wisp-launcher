import SwiftUI

/// The way in: a gear at the top right.
struct Gear: View {
    var body: some View {
        Button { Wisp.shared.open(.app) } label: {
            Pic("i-gear").frame(width: 27).frame(width: 44, height: 44).background(Color.ink.opacity(0.6), in: .circle).contentShape(.circle)
        }
        .buttonStyle(IconButton())
        .opens(.app, round: true)
        .accessibilityLabel("App settings")
    }
}

/// How the app itself behaves on this phone. A server's settings are on its own page.
struct AppSettings: View {
    @Bindable private var taste = Taste.shared
    @Environment(\.accessibilityReduceMotion) private var phoneCalm

    var body: some View {
        Page(title: "Wisp on this iPhone") {
            Heading("Sound and touch")
            Frame {
                Switch(title: "Sounds", sub: "Wood, paper doors and a small bell. Your iPhone's silent mode keeps them quiet.", on: taste.sounds) { taste.sounds = $0 }
                if taste.sounds {
                    Pick(title: "How loud", options: [("soft", "Soft"), ("normal", "Normal"), ("loud", "Loud")], now: taste.loud) { new in
                        taste.loud = new
                        Feel.play(.bell, after: 0.15)
                    }
                }
                Switch(title: "Vibration", sub: "A small knock under your finger, shaped like the sound.", on: taste.haptics) { taste.haptics = $0 }
            }
            Heading("Movement")
            Frame {
                Switch(title: "Calmer movement", sub: phoneCalm ? "On already: your iPhone is set to reduce motion." : "Pages fade in place, and the ghost doesn't leap.", on: taste.calm || phoneCalm) { taste.calm = $0 }.disabled(phoneCalm)
                Switch(title: "Falling petals", on: taste.petals && !phoneCalm && !taste.calm) { taste.petals = $0 }.disabled(phoneCalm || taste.calm)
            }
            Heading("In the app")
            Frame {
                Pick(title: "Open Wisp on", options: [("home", "Home"), ("servers", "Servers"), ("friends", "Friends"), ("last", "Where I was")], now: taste.start) { taste.start = $0 }
                Switch(title: "Say who wrote", sub: "A sign drops from the top when a message comes in and you're somewhere else.", on: taste.signs) { taste.signs = $0 }
            }
            Heading("Widgets")
            Small("Hold an empty spot on your home screen, press Edit, then Add Widget, and look for Wisp. For the lock screen, hold it and press Customize.")
            Heading("Privacy and terms")
            Frame {
                Door(icon: "i-lantern", title: "Privacy policy", sub: "What Wisp knows about you, and who else does", route: .legal("privacy"))
                Door(icon: "i-book", title: "Terms of service", sub: "What you can expect, and what we ask of you", route: .legal("terms"))
            }
            Heading("About")
            Frame {
                Line("Version", sub: "\(Self.version), a test build")
                Link(destination: URL(string: "mailto:wisplaunchercontact@gmail.com")!) { Line(title: "Write to us", sub: "wisplaunchercontact@gmail.com") { EmptyView() } end: { Chevron() } }.buttonStyle(RowButton())
            }
            Small("NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.")
        }
    }

    private static var version: String { Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "" }
}
