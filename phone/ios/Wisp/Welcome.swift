import SwiftUI

/// Where the camera and the ghost are on the way up: everything here is in shares of the picture
/// (its width and its height), so it stays put in the scene whatever the phone's size.
private struct Climb {
    /// What the camera looks at, and how close it is.
    let look: CGPoint
    let zoom: CGFloat
    /// Where the ghost stands (its feet), and how wide it is.
    let ghost: CGPoint
    let size: CGFloat

    static let stops = [
        Climb(look: CGPoint(x: 0.33, y: 0.585), zoom: 1.7, ghost: CGPoint(x: 0.15, y: 0.707), size: 0.2),
        Climb(look: CGPoint(x: 0.5, y: 0.6), zoom: 1.5, ghost: CGPoint(x: 0.62, y: 0.722), size: 0.17),
        Climb(look: CGPoint(x: 0.5, y: 0.53), zoom: 1.32, ghost: CGPoint(x: 0.56, y: 0.632), size: 0.13),
        Climb(look: CGPoint(x: 0.5, y: 0.4), zoom: 1, ghost: CGPoint(x: 0.47, y: 0.533), size: 0.1),
    ]

    /// Anywhere between two stops, the ghost in mid-hop.
    static func at(_ place: CGFloat) -> Climb {
        let place = min(max(place, 0), CGFloat(stops.count - 1))
        let from = stops[Int(place)], to = stops[min(Int(place) + 1, stops.count - 1)]
        let part = place - place.rounded(.down)
        let mix = { (a: CGFloat, b: CGFloat) in a + (b - a) * part }
        // Two hops from one stop to the next.
        let hop = abs(sin(part * 2 * .pi)) * 0.028
        return Climb(
            look: CGPoint(x: mix(from.look.x, to.look.x), y: mix(from.look.y, to.look.y)), zoom: mix(from.zoom, to.zoom),
            ghost: CGPoint(x: mix(from.ghost.x, to.ghost.x), y: mix(from.ghost.y, to.ghost.y) - hop), size: mix(from.size, to.size)
        )
    }
}

/// The first time Wisp opens on this phone: up the steps to the shrine, one swipe at a time. The
/// camera follows the finger, the ghost hops along, and the lanterns light on the way. At the top
/// is the one thing to do: linking a computer, or going by your gamertag without one. Afterwards only the top is shown.
struct Welcome: View {
    @AppStorage("welcomed") private var welcomed = false
    @State private var place: CGFloat = 0
    @State private var stop: Int? = 0
    @State private var lit = false
    @State private var started = false
    @Environment(\.calm) private var calm
    private let last = Climb.stops.count - 1

    var body: some View {
        GeometryReader { space in
            let size = space.size
            ZStack(alignment: .top) {
                Hillside(place: place, lit: lit ? max(0.62, min(1, place)) : min(1, place))
                Petals()
                LinearGradient(stops: [.init(color: .ink.opacity(0.62), location: 0), .init(color: .ink.opacity(0), location: 0.17), .init(color: .ink.opacity(0), location: 0.4), .init(color: .ink.opacity(0.88), location: 0.6), .init(color: .ink, location: 0.7)], startPoint: .top, endPoint: .bottom)
                    .allowsHitTesting(false)
                ScrollView(.horizontal) {
                    HStack(spacing: 0) {
                        Leaf(size: size) { hello(size) }.id(0)
                        Leaf(size: size) { servers }.id(1)
                        Leaf(size: size) { friends }.id(2)
                        Leaf(size: size) { top }.id(3)
                    }
                    .scrollTargetLayout()
                }
                .scrollIndicators(.hidden)
                .scrollTargetBehavior(.paging)
                .scrollPosition(id: $stop)
                .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.x / max(1, $0.containerSize.width) } action: { _, now in
                    if started { place = now }
                }
                if (stop ?? 0) < last {
                    Button("Skip") { go(last) }.font(.fig(15.5, .bold)).foregroundStyle(Color.cream.opacity(0.85))
                        .padding(.horizontal, 22).frame(minHeight: 44).contentShape(.rect)
                        .frame(maxWidth: .infinity, alignment: .trailing).padding(.top, 58).transition(.opacity)
                }
            }
        }
        .onAppear {
            // Been here before: straight to the top, with the lanterns on.
            if welcomed {
                stop = last
                place = CGFloat(last)
                lit = true
            }
            DispatchQueue.main.async { started = true }
        }
        .onChange(of: stop) { was, now in
            guard started, let now, was != now else { return }
            if now > 0, !lit { light() } else { Feel.play(now > (was ?? 0) ? .hop : .tick) }
            if now == last {
                welcomed = true
                Feel.play(.chime, after: 0.25)
            }
        }
    }

    private func go(_ to: Int) { withAnimation(calm ? nil : .timingCurve(0.45, 0, 0.2, 1, duration: 0.9)) { stop = to } }

    private func light() {
        Feel.play(.bell)
        withAnimation(.easeOut(duration: 1.3)) { lit = true }
    }

    private func begin() {
        light()
        Task {
            try? await Task.sleep(for: .seconds(calm ? 0.2 : 1.1))
            if stop == 0 { go(1) }
        }
    }

    // MARK: What each stop says

    @ViewBuilder private func hello(_ size: CGSize) -> some View {
        Pic("wordmark").frame(height: 76)
        Text("Your Minecraft servers and friends, wherever you are.").font(.fig(18)).foregroundStyle(Color.cream).padding(.top, 14)
        Button("Light the lantern") { begin() }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 26)
    }

    private var servers: some View {
        Stop(title: "Run your servers", say: "Start one from the bus, let a friend in, read the console, add a mod. Try the switch:", next: { go(2) }) {
            TryServer()
        }
    }

    private var friends: some View {
        Stop(title: "Never miss a night", say: "Talk to friends and to everyone on a server, whatever they play on.", next: { go(3) }) {
            TryChat(here: stop == 2)
        }
    }

    private var top: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Link your computer").font(.pix(30, relativeTo: .title)).foregroundStyle(Color.cream).accessibilityAddTraits(.isHeader)
            Text("Open Wisp on it, go to Settings, then Phone, and press Link a phone. Then point this phone at the code.").font(.fig(16)).foregroundStyle(Color.soft).padding(.top, 8)
            Button("Scan the code") { Wisp.shared.linking = true }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 26)
            Button("I only play on this iPhone") { Wisp.shared.naming = true }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 12)
            Text("Without a computer you still have friends, groups and chats, and can join friends' servers.").font(.fig(14.5)).foregroundStyle(Color.soft).padding(.top, 12)
            AgreeLine(to: "start").padding(.top, 12)
        }
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// The scene from where the camera is, night and lit, and the ghost on its way up it.
private struct Hillside: View {
    let place: CGFloat
    let lit: CGFloat
    var body: some View {
        GeometryReader { space in
            let climb = Climb.at(place)
            let width = space.size.width * climb.zoom, height = width * 941 / 680
            // What it looks at goes a third of the way down, without ever showing the picture's edge.
            let x = min(0, max(space.size.width - width, space.size.width / 2 - climb.look.x * width))
            let y = min(0, space.size.height * 0.34 - climb.look.y * height)
            let ghost = climb.size * width
            ZStack(alignment: .topLeading) {
                Image(uiImage: Art.image("night")).resizable().frame(width: width, height: height)
                Image(uiImage: Art.image("lit")).resizable().frame(width: width, height: height).opacity(lit)
                Mascot(awake: true).frame(width: ghost)
                    .alignmentGuide(.top) { $0[.bottom] - climb.ghost.y * height }
                    .alignmentGuide(.leading) { $0[HorizontalAlignment.center] - climb.ghost.x * width }
            }
            .offset(x: x, y: y)
        }
        .clipped()
        .accessibilityHidden(true)
    }
}

/// A page as wide as the phone, its words at the bottom.
private struct Leaf<Content: View>: View {
    let size: CGSize
    @ViewBuilder let content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 22)
            .padding(.bottom, 52)
            .frame(width: size.width, height: size.height, alignment: .bottom)
    }
}

private struct Stop<Try: View>: View {
    let title: String
    let say: String
    let next: () -> Void
    @ViewBuilder let attempt: Try
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(title).font(.pix(30, relativeTo: .title)).foregroundStyle(Color.cream).accessibilityAddTraits(.isHeader)
            Text(say).font(.fig(16)).foregroundStyle(Color.soft).padding(.top, 8)
            attempt.padding(.top, 16)
            Button("Next", action: next).buttonStyle(.shrine(.paper, wide: true)).padding(.top, 18)
        }
    }
}

/// A server to switch on and off. It isn't a real one: it only shows how it feels.
private struct TryServer: View {
    @State private var on = false
    var body: some View {
        Frame {
            Toggle(isOn: $on) {
                Line(title: "Friday night survival", sub: on ? "Running. 3 playing" : "Asleep", lead: { Pic(on ? "g-wave" : "g-sleep").frame(width: 40, height: 40) }, end: { EmptyView() })
            }
            .toggleStyle(LanternToggle())
        }
    }
}

/// Two messages that come in when you get here.
private struct TryChat: View {
    let here: Bool
    @State private var shown = 0
    private let lines = [("ghost-teal", "Mira", "The nether hub is done, come see"), ("ghost-pink", "Theo", "On my way!")]
    var body: some View {
        Frame {
            ForEach(lines.indices, id: \.self) { index in
                Line(title: lines[index].1, sub: lines[index].2, lead: { Pic(lines[index].0).frame(width: 40, height: 40) }, end: { EmptyView() })
                    .opacity(index < shown ? 1 : 0)
                    .offset(y: index < shown ? 0 : 12)
            }
        }
        .task(id: here) {
            guard here, shown == 0 else { return }
            for index in 1...lines.count {
                try? await Task.sleep(for: .seconds(index == 1 ? 0.7 : 1))
                guard !Task.isCancelled else { return }
                Feel.play(.tick)
                withAnimation(.spring(duration: 0.45, bounce: 0.3)) { shown = index }
            }
        }
    }
}
