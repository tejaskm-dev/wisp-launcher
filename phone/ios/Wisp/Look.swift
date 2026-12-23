import SwiftUI
import UIKit

/// The main thing to press is paper, the rest is wood.
struct ShrineButton: ButtonStyle {
    enum Kind { case paper, wood, danger }
    var kind = Kind.paper
    var small = false
    var wide = false
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.fig(small ? 15 : 17, .bold))
            .lineLimit(1)
            .minimumScaleFactor(0.75)
            .foregroundStyle(kind == .paper ? Color.paperInk : kind == .danger ? .emberSoft : .cream)
            .padding(.horizontal, small ? 16 : 20)
            .frame(maxWidth: wide ? .infinity : nil, minHeight: small ? 40 : 52)
            .background { if kind == .paper { Parchment() } else { Wood() } }
            .contentShape(.rect)
            .opacity(enabled ? 1 : 0.5)
            .scaleEffect(configuration.isPressed ? 0.975 : 1)
            .offset(y: configuration.isPressed ? 2 : 0)
            .animation(.spring(duration: 0.22, bounce: 0.4), value: configuration.isPressed)
            .onChange(of: configuration.isPressed) { if configuration.isPressed { Feel.play(.press) } }
    }
}

extension ButtonStyle where Self == ShrineButton {
    static var paper: ShrineButton { ShrineButton() }
    static var wood: ShrineButton { ShrineButton(kind: .wood) }
    static func shrine(_ kind: ShrineButton.Kind, small: Bool = false, wide: Bool = false) -> ShrineButton { ShrineButton(kind: kind, small: small, wide: wide) }
}

/// A row you can press: it lights up a little.
struct RowButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .contentShape(.rect)
            .background(Color.amber.opacity(configuration.isPressed ? 0.09 : 0).padding(.horizontal, -9))
            .animation(.easeOut(duration: configuration.isPressed ? 0.05 : 0.3), value: configuration.isPressed)
    }
}

/// A walnut frame around rows, with a line between them.
struct Frame<Content: View>: View {
    @ViewBuilder let content: Content
    var body: some View {
        VStack(spacing: 0) {
            Group(subviews: content) { rows in
                ForEach(rows) { row in
                    if row.id != rows.first?.id { Rectangle().fill(Color.line.opacity(0.6)).frame(height: 1) }
                    row
                }
            }
        }
        .padding(.horizontal, 9)
        .padding(8)
        .background {
            LinearGradient(colors: [Color(red: 0.165, green: 0.11, blue: 0.094), Color(red: 0.122, green: 0.082, blue: 0.07)], startPoint: .top, endPoint: .bottom).padding(5)
            FrameEdge()
        }
    }
}

/// Only the frame's edge: its middle would stretch the wood's grain over a tall list.
private struct FrameEdge: View {
    var body: some View {
        Slice(name: "field", cut: CGSize(width: 13, height: 13), edge: 8)
            .mask { Rectangle().overlay { Rectangle().padding(8).blendMode(.destinationOut) }.compositingGroup() }
    }
}

struct Line<Lead: View, End: View>: View {
    let title: String
    var sub: String?
    var bad = false
    var lines = 2
    @ViewBuilder var lead: Lead
    @ViewBuilder var end: End

    var body: some View {
        HStack(spacing: 13) {
            lead
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.fig(16.5, .semibold)).foregroundStyle(Color.cream).lineLimit(2)
                if let sub, !sub.isEmpty { Text(sub).font(.fig(14.5)).foregroundStyle(bad ? Color.emberSoft : .soft).lineLimit(lines) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .multilineTextAlignment(.leading)
            end
        }
        .padding(.vertical, 9)
        .frame(minHeight: 62)
    }
}

extension Line where Lead == EmptyView { init(_ title: String, sub: String? = nil, bad: Bool = false, @ViewBuilder end: () -> End) { self.init(title: title, sub: sub, bad: bad, lead: { EmptyView() }, end: end) } }
extension Line where Lead == EmptyView, End == EmptyView { init(_ title: String, sub: String? = nil, bad: Bool = false) { self.init(title: title, sub: sub, bad: bad, lead: { EmptyView() }, end: { EmptyView() }) } }

struct Chevron: View { var body: some View { Pic("i-chevron").frame(width: 15).opacity(0.75) } }

/// A row that opens a screen, with its picture.
struct Door: View {
    let icon: String
    let title: String
    var sub: String?
    var bad = false
    var count = 0
    let route: Route
    var body: some View {
        Button { Wisp.shared.open(route) } label: {
            Line(title: title, sub: sub, bad: bad) { Pic(icon).frame(width: 34, height: 34) } end: {
                Seal(count: count)
                Chevron()
            }
        }
        .buttonStyle(RowButton())
        .opens(route)
    }
}

/// A switch: the lantern slides over and lights.
struct LanternToggle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button {
            configuration.isOn.toggle()
            Feel.play(configuration.isOn ? .on : .off)
        } label: {
            HStack(spacing: 13) {
                configuration.label.frame(maxWidth: .infinity, alignment: .leading)
                Slice(name: "track", cut: CGSize(width: 17, height: 12), edge: 9)
                    .frame(width: 62, height: 34)
                    .overlay(alignment: .leading) {
                        Lantern(lit: configuration.isOn, width: 24)
                            .offset(x: configuration.isOn ? 31 : 7)
                            .animation(.spring(duration: 0.34, bounce: 0.35), value: configuration.isOn)
                    }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityRepresentation { Toggle(isOn: configuration.$isOn) { configuration.label } }
    }
}

/// A switch in a row.
struct Switch: View {
    let title: String
    var sub: String?
    let on: Bool
    let set: (Bool) -> Void
    /// Where it was put, until the computer says so too.
    @State private var wanted: Bool?
    var body: some View {
        Toggle(isOn: Binding { wanted ?? on } set: { wanted = $0; set($0) }) { Line(title: title, sub: sub, lines: 6, lead: { EmptyView() }, end: { EmptyView() }) }
            .toggleStyle(LanternToggle())
            .onChange(of: on) { wanted = nil }
            .task(id: wanted) {
                guard wanted != nil else { return }
                try? await Task.sleep(for: .seconds(6))
                if !Task.isCancelled { wanted = nil }
            }
    }
}

struct Seal: View {
    let count: Int
    var body: some View {
        if count > 0 {
            Text(count > 99 ? "99+" : "\(count)")
                .font(.fig(12.5, .bold))
                .foregroundStyle(Color(red: 1, green: 0.95, blue: 0.89))
                .padding(.horizontal, 6)
                .frame(minWidth: 22, minHeight: 22)
                .background { Slice(name: "seal", cut: CGSize(width: 14, height: 14), edge: 5) }
                .contentTransition(.numericText())
                .transition(.scale.combined(with: .opacity))
                .accessibilityLabel("\(count) unread")
        }
    }
}

/// Someone: their Minecraft face when it's known, or one of the ghosts, always the same one.
struct Heading: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View { Text(text).font(.pix(18, relativeTo: .headline)).foregroundStyle(Color.cream).padding(.top, 26).padding(.bottom, 9).frame(maxWidth: .infinity, alignment: .leading).accessibilityAddTraits(.isHeader) }
}

struct Small: View {
    let text: String
    var color: Color
    init(_ text: String, color: Color = .soft) { self.text = text; self.color = color }
    var body: some View { Text(text).font(.fig(13.5)).foregroundStyle(color).frame(maxWidth: .infinity, alignment: .leading).padding(.top, 8) }
}

/// The shrine at night, and with its lanterns lit.
struct Scene: View {
    let lit: Bool
    /// How far up the picture is moved, and how wide it is next to the space it has.
    var up: CGFloat = 0
    var zoom: CGFloat = 1
    var body: some View {
        GeometryReader { space in
            let width = space.size.width * zoom
            ZStack(alignment: .top) {
                Image(uiImage: Art.image("night")).resizable()
                Image(uiImage: Art.image("lit")).resizable().opacity(lit ? 1 : 0).animation(.timingCurve(0.3, 0, 0.2, 1, duration: lit ? 1.5 : 0.6), value: lit)
            }
            .frame(width: width, height: width * 941 / 680)
            .offset(x: (space.size.width - width) / 2, y: -up)
        }
        .clipped()
        .accessibilityHidden(true)
    }
}

/// Petals, drawn by the system's particle engine: they cost next to nothing.
struct Petals: UIViewRepresentable {
    final class Falling: UIView {
        override class var layerClass: AnyClass { CAEmitterLayer.self }
        override func layoutSubviews() {
            super.layoutSubviews()
            guard let layer = layer as? CAEmitterLayer else { return }
            layer.emitterShape = .line
            layer.emitterPosition = CGPoint(x: bounds.midX + 60, y: -14)
            layer.emitterSize = CGSize(width: bounds.width + 80, height: 1)
            guard layer.emitterCells == nil else { return }
            layer.emitterCells = (1...3).map { n in
                let petal = CAEmitterCell()
                petal.contents = Art.image("petal\(n)").cgImage
                petal.birthRate = 0.16
                petal.lifetime = 15
                petal.velocity = 34
                petal.velocityRange = 14
                petal.emissionLongitude = .pi * 0.58
                petal.emissionRange = 0.3
                petal.spin = 0.7
                petal.spinRange = 1.4
                petal.scale = 11 / max(1, Art.image("petal\(n)").size.width)
                petal.scaleRange = petal.scale * 0.35
                petal.alphaSpeed = -0.055
                return petal
            }
            layer.beginTime = CACurrentMediaTime() - 9
        }
    }
    func makeUIView(context: Context) -> Falling {
        let view = Falling()
        view.isUserInteractionEnabled = false
        view.clipsToBounds = true
        return view
    }
    func updateUIView(_ view: Falling, context: Context) {}
}

/// A tab's top: its name over a strip of the scene.
struct Top<End: View>: View {
    let title: String
    let lit: Bool
    @ViewBuilder var end: End
    var body: some View {
        ZStack(alignment: .bottom) {
            Scene(lit: lit, up: 40)
                .overlay { LinearGradient(stops: [.init(color: .ink.opacity(0.25), location: 0), .init(color: .ink.opacity(0.75), location: 0.6), .init(color: .ink, location: 1)], startPoint: .top, endPoint: .bottom) }
                .stretches()
            HStack(alignment: .bottom) {
                Text(title).font(.pix(35, relativeTo: .largeTitle)).foregroundStyle(Color.cream).shadow(color: .black.opacity(0.5), radius: 0, y: 3).accessibilityAddTraits(.isHeader)
                Spacer()
                end
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 6)
        }
        .frame(height: 176)
    }
}

extension Top where End == EmptyView { init(title: String, lit: Bool) { self.init(title: title, lit: lit) { EmptyView() } } }

extension View {
    /// Grows with a pull at the top instead of leaving a gap.
    func stretches() -> some View {
        visualEffect { content, space in
            let pull = max(0, space.frame(in: .scrollView(axis: .vertical)).minY), height = max(1, space.size.height)
            return content.scaleEffect(1 + pull / height, anchor: .bottom)
        }
    }

    /// Once the picture at the top has gone by, its name stays, and nothing runs under the clock.
    func keepsName(_ name: String, after: CGFloat) -> some View { modifier(KeptName(name: name, after: after)) }

    /// Scrolling down tucks the dock's icons away; scrolling up brings them back.
    func ducksDock() -> some View {
        onScrollGeometryChange(for: CGFloat.self) { ($0.contentOffset.y + $0.contentInsets.top).rounded() } action: { was, now in
            let wisp = Wisp.shared
            if now > was + 3, now > 40 { if !wisp.low { wisp.low = true } } else if now < was - 3 || now < 10 { if wisp.low { wisp.low = false } }
        }
    }

    /// A bottom sheet of cloth, as tall as what's in it.
    func clothSheet<Content: View>(isPresented: Binding<Bool>, @ViewBuilder content: @escaping () -> Content) -> some View {
        sheet(isPresented: isPresented) { ClothSheet(content: content) }
    }
    func clothSheet<Item: Identifiable, Content: View>(item: Binding<Item?>, @ViewBuilder content: @escaping (Item) -> Content) -> some View {
        sheet(item: item) { item in ClothSheet { content(item) } }
    }
}

private struct KeptName: ViewModifier {
    let name: String
    let after: CGFloat
    @State private var gone = false
    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.contentInsets.top > after } action: { gone = $1 }
            .overlay(alignment: .top) {
                Text(name).font(.pix(20, relativeTo: .title3)).foregroundStyle(Color.cream).lineLimit(1)
                    .padding(.horizontal, 60)
                    .frame(maxWidth: .infinity, minHeight: 46)
                    .background { LinearGradient(stops: [.init(color: .ink, location: 0), .init(color: .ink.opacity(0.96), location: 0.82), .init(color: .ink.opacity(0), location: 1)], startPoint: .top, endPoint: .bottom).padding(.bottom, -14).ignoresSafeArea(edges: .top) }
                    .opacity(gone ? 1 : 0)
                    .animation(.easeOut(duration: 0.18), value: gone)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
    }
}

struct ClothSheet<Content: View>: View {
    @ViewBuilder let content: Content
    @State private var height: CGFloat = 320
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content }
                .padding(EdgeInsets(top: 34, leading: 22, bottom: 16, trailing: 22))
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        // The app's own sign is behind the sheet.
        .overlay(alignment: .bottom) { Notice(onlyBad: true).padding(.bottom, 14) }
        .foregroundStyle(Color.cream)
        .font(.fig(16))
        .presentationDetents([.height(height)])
        .presentationCornerRadius(0)
        .presentationDragIndicator(.hidden)
        .onAppear { Feel.play(.sheet) }
        .onDisappear { Feel.play(.sheet, volume: 0.5) }
        .presentationBackground {
            Cloth().padding(EdgeInsets(top: 8, leading: -12, bottom: -40, trailing: -12))
                .overlay(alignment: .top) { Slice(name: "rod-bottom", cut: CGSize(width: 18, height: 11), edge: 10).frame(height: 21) }
                .ignoresSafeArea()
        }
    }
}

struct SheetTitle: View {
    let title: String
    var sub: String?
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.pix(25, relativeTo: .title2)).foregroundStyle(Color.cream).accessibilityAddTraits(.isHeader)
            if let sub, !sub.isEmpty { Text(sub).font(.fig(16)).foregroundStyle(Color(red: 0.86, green: 0.77, blue: 0.64)) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.bottom, 14)
    }
}

/// A place to type, in a walnut frame.
struct Field: View {
    let placeholder: String
    @Binding var text: String
    var multiline = false
    @FocusState private var focused: Bool
    var body: some View {
        TextField("", text: $text, prompt: Text(placeholder).foregroundStyle(Color(red: 0.71, green: 0.61, blue: 0.49)), axis: multiline ? .vertical : .horizontal)
            .focused($focused)
            .font(.fig(17))
            .foregroundStyle(Color.cream)
            .tint(.amber)
            .lineLimit(1...5)
            .padding(.horizontal, 18)
            .padding(.vertical, 13)
            .frame(minHeight: 50)
            .background {
                Color.lacquer.padding(5)
                Slice(name: focused ? "field-on" : "field", cut: CGSize(width: 13, height: 13), edge: 9)
            }
            .accessibilityLabel(placeholder)
    }
}

/// Something isn't there, and what to do about it.
struct Empty: View {
    let ghost: String
    let title: String
    var sub: String?
    var body: some View {
        HStack(spacing: 16) {
            Pic(ghost).frame(width: 92)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.fig(16.5, .semibold)).foregroundStyle(Color.cream)
                if let sub { Text(sub).font(.fig(15)).foregroundStyle(Color.soft) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.top, 30)
        .padding(.bottom, 10)
    }
}

struct Waiting: View {
    @State private var lit = false
    var body: some View {
        Lantern(lit: lit, width: 26).frame(maxWidth: .infinity).padding(.vertical, 34)
            .task { while !Task.isCancelled { lit.toggle(); try? await Task.sleep(for: .seconds(0.9)) } }
            .accessibilityLabel("Loading")
    }
}
