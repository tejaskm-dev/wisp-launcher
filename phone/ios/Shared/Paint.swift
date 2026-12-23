import SwiftUI
import UIKit
#if WIDGET
import WidgetKit
#endif

// The colours, letters and pictures the app and its widgets share.

extension Color {
    static let ink = Color(red: 0x12 / 255, green: 0x0E / 255, blue: 0x0C / 255)
    static let lacquer = Color(red: 0x22 / 255, green: 0x18 / 255, blue: 0x15 / 255)
    static let line = Color(red: 0x4A / 255, green: 0x30 / 255, blue: 0x26 / 255)
    static let cream = Color(red: 0xF6 / 255, green: 0xE7 / 255, blue: 0xCC / 255)
    static let soft = Color(red: 0xC4 / 255, green: 0xAB / 255, blue: 0x8C / 255)
    static let ember = Color(red: 0xE2 / 255, green: 0x55 / 255, blue: 0x3B / 255)
    static let emberSoft = Color(red: 1, green: 0x9A / 255, blue: 0x83 / 255)
    static let amber = Color(red: 0xF4 / 255, green: 0xB0 / 255, blue: 0x4E / 255)
    static let paper = Color(red: 0xEF / 255, green: 0xD4 / 255, blue: 0xA9 / 255)
    static let paperInk = Color(red: 0x2A / 255, green: 0x18 / 255, blue: 0x11 / 255)
}

extension Font {
    /// Titles.
    static func pix(_ size: CGFloat, relativeTo style: TextStyle = .title) -> Font { .custom("PixelifySans-Regular_SemiBold", size: size, relativeTo: style) }
    static func fig(_ size: CGFloat, _ weight: Weight = .regular) -> Font {
        let name = switch weight {
        case .medium: "Figtree-Medium"
        case .semibold: "Figtree-SemiBold"
        case .bold: "Figtree-Bold"
        default: "Figtree-Regular"
        }
        return .custom(name, size: size, relativeTo: .body)
    }
}

/// Wisp's pictures, decoded once.
enum Art {
    nonisolated(unsafe) private static let cache = NSCache<NSString, UIImage>()

    static func image(_ name: String, scale: CGFloat = 1) -> UIImage {
        let key = "\(name)@\(scale)" as NSString
        if let known = cache.object(forKey: key) { return known }
        guard let url = ["Art", "WidgetArt"].lazy.compactMap({ Bundle.main.url(forResource: name, withExtension: "webp", subdirectory: $0) }).first,
              let read = UIImage(contentsOfFile: url.path), let ready = read.preparingForDisplay()?.cgImage
        else { return UIImage() }
        let image = UIImage(cgImage: ready, scale: scale, orientation: .up)
        cache.setObject(image, forKey: key)
        return image
    }

    /// A picture sent along as text: a player's face, a server's icon.
    static func inline(_ text: String) -> UIImage? {
        let key = text as NSString
        if let known = cache.object(forKey: key) { return known }
        guard let comma = text.firstIndex(of: ","), let data = Data(base64Encoded: String(text[text.index(after: comma)...])), let image = UIImage(data: data) else { return nil }
        cache.setObject(image, forKey: key)
        return image
    }
}

struct Pic: View {
    let name: String
    init(_ name: String) { self.name = name }
    var body: some View { Image(uiImage: Art.image(name)).resizable().asPainted().scaledToFit().accessibilityHidden(true) }
}

/// A picture whose edges keep their size however big it's drawn. `cut` is in the picture's own
/// dots, `edge` is how big the top and bottom ones come out.
struct Slice: View {
    let name: String
    let cut: CGSize
    let edge: CGFloat
    var tiled = false

    var body: some View {
        let scale = cut.height / edge
        Image(uiImage: Art.image(name, scale: scale))
            .resizable(capInsets: EdgeInsets(top: edge, leading: cut.width / scale, bottom: edge, trailing: cut.width / scale), resizingMode: tiled ? .tile : .stretch)
            .asPainted()
            .accessibilityHidden(true)
    }
}

struct Parchment: View {
    var edge: CGFloat = 11
    var body: some View { Slice(name: "paper", cut: CGSize(width: 18, height: 17), edge: edge).background(Color.paper.padding(edge * 0.75)) }
}

struct Wood: View {
    var edge: CGFloat = 11
    var body: some View { Slice(name: "wood", cut: CGSize(width: 18, height: 17), edge: edge).background(Color(red: 0.26, green: 0.137, blue: 0.1).padding(edge * 0.75)) }
}

struct Cloth: View {
    var body: some View { Slice(name: "cloth", cut: CGSize(width: 22, height: 22), edge: 14, tiled: true) }
}

extension Image {
    /// Pictures keep their own colours when the home screen is tinted or clear.
    @ViewBuilder func asPainted() -> some View {
        #if WIDGET
        widgetAccentedRenderingMode(.fullColor)
        #else
        self
        #endif
    }
}

struct Lantern: View {
    let lit: Bool
    var width: CGFloat = 29
    var body: some View {
        ZStack {
            Image(uiImage: Art.image("lantern-off")).resizable().asPainted()
            Image(uiImage: Art.image("lantern-on")).resizable().asPainted().opacity(lit ? 1 : 0)
        }
        .frame(width: width, height: width * 1.44)
        .animation(.easeInOut(duration: 0.8), value: lit)
        .accessibilityHidden(true)
    }
}

struct Face: View {
    let name: String
    var face: String?
    var size: CGFloat = 44
    private static let ghosts = ["ghost-tea", "ghost-teal", "ghost-red", "ghost-pink"]
    var body: some View {
        Group {
            if let face, let image = Art.inline(face) {
                Image(uiImage: image).interpolation(.none).resizable().asPainted().scaledToFit().padding(size * 0.1)
                    .background { Slice(name: "field", cut: CGSize(width: 13, height: 13), edge: size * 0.12) }
            } else {
                Pic(Self.ghosts[name.lowercased().unicodeScalars.reduce(0) { $0 &+ Int($1.value) } % 4])
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}
