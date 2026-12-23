import SwiftUI

/// The dock is a beam at the bottom edge. The ghost is where you are: it leaps to the tab you
/// press, the beam gives under it, and the paper name plate slides along underneath.
struct Dock: View {
    @Environment(\.calm) private var calm
    let bottom: CGFloat
    private let wisp = Wisp.shared
    @State private var from = Tab.home
    @State private var hops = 0

    private struct Hop {
        var travel: CGFloat = 1
        var up: CGFloat = 0
        var tilt: Double = 0
        var wide: CGFloat = 1
        var tall: CGFloat = 1
        var beam: CGFloat = 0
        var dust: CGFloat = 0
        var dustSize: CGFloat = 0.5
    }

    static func icon(_ tab: Tab) -> (name: String, icon: String, ghost: String, width: CGFloat) {
        switch tab {
        case .home: ("Home", "i-home", "g-tea", 68)
        case .servers: ("Servers", "i-server", "g-lantern", 84)
        case .friends: ("Friends", "i-friends", "g-pair", 90)
        case .you: ("You", "i-skin", "g-wave", 72)
        }
    }

    private var beamHeight: CGFloat { 44 }
    private var slotWidth: CGFloat { (UIScreen.main.bounds.width - 12) / 4 }

    var body: some View {
        GeometryReader { space in
            let slot = (space.size.width - 12) / 4
            let x = { (tab: Tab) in 6 + slot * (CGFloat(tab.rawValue) + 0.5) }
            let tab = wisp.tab
            ZStack(alignment: .bottomLeading) {
                LinearGradient(stops: [.init(color: .ink.opacity(0), location: 0), .init(color: .ink.opacity(0.88), location: 0.36), .init(color: .ink, location: 0.64)], startPoint: .top, endPoint: .bottom)
                    .opacity(wisp.low ? 0.55 : 1)
                    .animation(.easeOut(duration: 0.3), value: wisp.low)
                    .allowsHitTesting(false)

                // Icons stand behind the beam, and go down behind it.
                HStack(spacing: 0) {
                    ForEach(Tab.allCases, id: \.self) { one in
                        Pic(Self.icon(one).icon)
                            .frame(width: 43, height: 43, alignment: .bottom)
                            .offset(y: one == tab || wisp.low ? 58 : 0)
                            .animation(one == tab ? .easeIn(duration: 0.16) : .spring(duration: 0.38, bounce: 0.35).delay(wisp.low ? 0 : 0.05), value: one == tab || wisp.low)
                            .frame(width: slot)
                    }
                }
                .frame(height: 60, alignment: .bottom)
                .clipped()
                .padding(.leading, 6)
                .offset(y: -(bottom + beamHeight - 3))
                .allowsHitTesting(false)

                KeyframeAnimator(initialValue: Hop(), trigger: hops) { hop in
                    ZStack(alignment: .bottomLeading) {
                        Rectangle().fill(LinearGradient(colors: [Color(red: 0.027, green: 0.02, blue: 0.016), Color(red: 0.07, green: 0.047, blue: 0.04)], startPoint: .top, endPoint: .bottom)).frame(height: bottom + 6)
                        Slice(name: "wood", cut: CGSize(width: 18, height: 17), edge: 14)
                            .frame(width: space.size.width + 26, height: beamHeight)
                            .offset(x: -13, y: -bottom + hop.beam)
                        Parchment(edge: 9)
                            .frame(width: 82, height: 30)
                            .offset(x: x(from) + (x(tab) - x(from)) * ease(hop.travel) - 41, y: -(bottom + 7) + hop.beam)
                        Pic("dust")
                            .frame(width: 46)
                            .scaleEffect(hop.dustSize, anchor: .bottom)
                            .opacity(hop.dust)
                            .offset(x: x(tab) - 23, y: -(bottom + beamHeight - 6))
                        let pose = Self.icon(hop.travel > 0.5 ? tab : from)
                        Pic(pose.ghost)
                            .frame(width: pose.width)
                            .scaleEffect(x: hop.wide, y: hop.tall, anchor: .bottom)
                            .rotationEffect(.degrees(hop.tilt), anchor: .bottom)
                            .offset(x: x(from) + (x(tab) - x(from)) * hop.travel - pose.width / 2, y: -(bottom + beamHeight - 4) - hop.up + hop.beam)
                    }
                    .frame(width: space.size.width, height: space.size.height, alignment: .bottomLeading)
                } keyframes: { _ in
                    let far = abs(x(tab) - x(from)), length = 0.43 + far / 1000 * 0.35, height = 34 + far * 0.09
                    let lean = x(tab) > x(from) ? 9.0 : -9.0
                    KeyframeTrack(\.travel) { MoveKeyframe(0); LinearKeyframe(0, duration: length * 0.14); LinearKeyframe(1, duration: length * 0.58) }
                    KeyframeTrack(\.up) { MoveKeyframe(0); LinearKeyframe(0, duration: length * 0.14); CubicKeyframe(height, duration: length * 0.29); CubicKeyframe(0, duration: length * 0.29); CubicKeyframe(4, duration: length * 0.13); CubicKeyframe(0, duration: length * 0.12) }
                    KeyframeTrack(\.tilt) { MoveKeyframe(0); LinearKeyframe(0, duration: length * 0.14); CubicKeyframe(lean, duration: length * 0.28); CubicKeyframe(0, duration: length * 0.3) }
                    KeyframeTrack(\.wide) { MoveKeyframe(1); CubicKeyframe(1.13, duration: length * 0.14); CubicKeyframe(0.96, duration: length * 0.28); CubicKeyframe(1.16, duration: length * 0.32); CubicKeyframe(0.97, duration: length * 0.14); CubicKeyframe(1, duration: length * 0.12) }
                    KeyframeTrack(\.tall) { MoveKeyframe(1); CubicKeyframe(0.8, duration: length * 0.14); CubicKeyframe(1.07, duration: length * 0.28); CubicKeyframe(0.78, duration: length * 0.32); CubicKeyframe(1.04, duration: length * 0.14); CubicKeyframe(1, duration: length * 0.12) }
                    KeyframeTrack(\.beam) { MoveKeyframe(0); LinearKeyframe(0, duration: length * 0.7); CubicKeyframe(2.5, duration: length * 0.09); SpringKeyframe(0, duration: 0.3, spring: .bouncy) }
                    KeyframeTrack(\.dust) { MoveKeyframe(0); LinearKeyframe(0, duration: length * 0.7); LinearKeyframe(0.7, duration: 0.03); LinearKeyframe(0, duration: 0.3) }
                    KeyframeTrack(\.dustSize) { MoveKeyframe(0.5); LinearKeyframe(0.5, duration: length * 0.7); CubicKeyframe(1.3, duration: 0.33) }
                }
                .allowsHitTesting(false)

                HStack(spacing: 0) {
                    ForEach(Tab.allCases, id: \.self) { one in
                        Button { press(one) } label: {
                            ZStack(alignment: .bottom) {
                                Color.clear
                                Text(Self.icon(one).name)
                                    .font(.fig(14, .semibold))
                                    .dynamicTypeSize(...DynamicTypeSize.large)
                                    .foregroundStyle(one == tab ? Color.paperInk : Color(red: 0.89, green: 0.78, blue: 0.635))
                                    .frame(height: 30)
                                    .padding(.bottom, bottom + 7)
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .overlay(alignment: .top) {
                            if one == .friends, tab != .friends, !wisp.low { Seal(count: wisp.unread).offset(x: 20, y: 2) }
                        }
                        .accessibilityLabel(Self.icon(one).name)
                        .accessibilityAddTraits(one == tab ? [.isSelected] : [])
                    }
                }
                .padding(.horizontal, 6)
                .frame(height: bottom + beamHeight + 44)
                .animation(.easeOut(duration: 0.15), value: tab)
            }
            .frame(maxHeight: .infinity, alignment: .bottom)
        }
        .frame(height: bottom + 122)
        .onChange(of: wisp.tab) { was, _ in
            from = calm ? wisp.tab : was
            guard !calm else { return }
            hops += 1
            let far = CGFloat(abs(wisp.tab.rawValue - was.rawValue)) * slotWidth
            Feel.play(.hop, after: (0.43 + far / 1000 * 0.35) * 0.14)
            Feel.play(.land, after: (0.43 + far / 1000 * 0.35) * 0.72)
        }
    }

    private func ease(_ t: CGFloat) -> CGFloat { t * t * (3 - 2 * t) }

    private func press(_ tab: Tab) {
        Feel.play(.tap)
        if tab == wisp.tab {
            // Pressed again: back to the start of it.
            if !wisp.path.isEmpty { wisp.paths[tab] = [] } else { wisp.toTop += 1 }
            wisp.low = false
            return
        }
        wisp.low = false
        wisp.tab = tab
    }
}
