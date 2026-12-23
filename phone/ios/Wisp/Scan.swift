import AVFoundation
import CoreMotion
import SwiftUI

/// Linking a computer. You look out through the shrine's paper doors; the seals fly to the code and
/// stamp it, the doors shut while the computer is found, and a lantern lights for each thing that's
/// done. Then they open on the shrine, lit.
struct LinkComputer: View {
    private enum Stage { case looking, linking, linked }

    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(\.calm) private var calm
    @State private var stage = Stage.looking
    @State private var open = false
    /// How many lanterns are lit: the code is read, the computer answered, its servers are here.
    @State private var lit = 0
    @State private var corners: [CGPoint]?
    @State private var stamped = false
    @State private var typing = false
    @State private var denied = false
    @State private var link = ""
    @State private var problem: String?
    /// The code in view isn't one of Wisp's.
    @State private var strange = false
    @State private var name = ""
    @State private var count = 0
    @State private var hops = 0
    @State private var tried = (code: "", at: Date.distantPast)

    private var shut: Bool { !open }

    var body: some View {
        VStack(spacing: 0) {
            GeometryReader { space in view(space.size) }
            panel
        }
        .background(Color.ink)
        .ignoresSafeArea(.container)
        .task {
            try? await Task.sleep(for: .milliseconds(420))
            if !typing, !denied, stage == .looking { slide(true) }
        }
        .statusBarHidden(false)
    }

    // MARK: The doors, and what's behind them

    private func view(_ size: CGSize) -> some View {
        let top: CGFloat = 104, room = CGSize(width: size.width, height: max(0, size.height - top))
        return ZStack(alignment: .top) {
            ZStack {
                Color.black
                if stage == .linked {
                    Scene(lit: true, up: 24, zoom: 1.12)
                    if !calm { Petals() }
                } else if !typing, !denied {
                    Camera(watching: stage == .looking && open, seen: seen, denied: { denied = true; slide(false) })
                    LinearGradient(stops: [.init(color: .black.opacity(0.5), location: 0), .init(color: .clear, location: 0.22), .init(color: .clear, location: 0.8), .init(color: .black.opacity(0.45), location: 1)], startPoint: .top, endPoint: .bottom).allowsHitTesting(false)
                    Seals(corners: corners, stamped: stamped, room: room)
                }
            }
            .frame(width: room.width, height: room.height)
            .clipped()
            .offset(y: top)
            doors(room).offset(y: top)
            Hung(lit: lit, width: size.width).offset(y: top)
            // The beam they hang from, and the dark above it.
            Color(red: 0.05, green: 0.036, blue: 0.03).frame(height: top - 32)
            Slice(name: "wood", cut: CGSize(width: 18, height: 17), edge: 14).frame(width: size.width + 26, height: 44).offset(y: top - 42)
            HStack {
                Button { dismiss() } label: { Pic("i-close").frame(width: 17).frame(width: 44, height: 44).contentShape(.rect) }.buttonStyle(IconButton()).accessibilityLabel("Close").disabled(stage == .linking)
                Spacer()
            }
            .padding(.leading, 10).padding(.top, 62)
        }
        .frame(width: size.width, height: size.height, alignment: .top)
        .overlay(alignment: .bottomTrailing) { ghost }
    }

    private func doors(_ room: CGSize) -> some View {
        let half = room.width / 2 + 5, away = stage == .linked ? half + 8 : half - 30
        return ZStack {
            Leaf(glow: lit > 0).frame(width: half).offset(x: -room.width / 4 - (shut ? 0 : away) + 2.5)
            Leaf(glow: lit > 0).frame(width: half).offset(x: room.width / 4 + (shut ? 0 : away) - 2.5)
        }
        .frame(width: room.width, height: room.height + 10)
        .offset(y: -5)
        .accessibilityHidden(true)
    }

    private var ghost: some View {
        Pic(problem != nil ? "g-sleep" : stage == .looking ? "g-map" : stage == .linking ? "g-lantern" : "g-wave")
            .frame(width: stage == .linking ? 118 : 104)
            .id(stage)
            .transition(.identity)
            .keyframeAnimator(initialValue: CGSize(width: 1, height: 0), trigger: hops) { view, hop in
                view.scaleEffect(x: 2 - hop.width, y: hop.width, anchor: .bottom).offset(y: -hop.height)
            } keyframes: { _ in
                KeyframeTrack(\.width) { CubicKeyframe(0.82, duration: 0.09); CubicKeyframe(1.07, duration: 0.16); CubicKeyframe(0.82, duration: 0.2); CubicKeyframe(1.03, duration: 0.09); CubicKeyframe(1, duration: 0.09) }
                KeyframeTrack(\.height) { LinearKeyframe(0, duration: 0.09); CubicKeyframe(44, duration: 0.17); CubicKeyframe(0, duration: 0.18) }
            }
            .padding(.trailing, 20)
            .offset(y: 5)
            .accessibilityHidden(true)
    }

    // MARK: Under the sill

    private var panel: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).font(.pix(27, relativeTo: .title2)).foregroundStyle(Color.cream).contentTransition(.opacity).accessibilityAddTraits(.isHeader)
            Text(words).foregroundStyle(problem == nil ? Color.soft : .emberSoft).fixedSize(horizontal: false, vertical: true).frame(minHeight: 42, alignment: .top).contentTransition(.opacity)
            switch stage {
            case .looking:
                if typing {
                    HStack(spacing: 8) {
                        Field(placeholder: "wisp://link/", text: $link).textInputAutocapitalization(.never).autocorrectionDisabled().submitLabel(.go).onSubmit { use(link) }
                        Button("Link") { use(link) }.buttonStyle(.shrine(.paper)).disabled(link.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                    Button("Scan the code instead") { typing = false; problem = nil; if !denied { slide(true) } }.buttonStyle(.shrine(.wood, wide: true))
                } else {
                    if denied { Button("Open Settings") { if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) } }.buttonStyle(.shrine(.paper, wide: true)) }
                    Button("Paste a link instead") { typing = true; problem = nil; slide(false) }.buttonStyle(.shrine(.wood, wide: true))
                }
            case .linking: Color.clear.frame(height: 52)
            case .linked: Button("Come in") { dismiss() }.buttonStyle(.shrine(.paper, wide: true))
            }
        }
        .font(.fig(16))
        .padding(.horizontal, 22).padding(.top, 36).padding(.bottom, 38)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background { Cloth().padding(EdgeInsets(top: 0, leading: -12, bottom: -40, trailing: -12)) }
        .overlay(alignment: .top) { Slice(name: "wood", cut: CGSize(width: 18, height: 17), edge: 12).frame(height: 34).padding(.horizontal, -13).offset(y: -12) }
        .animation(.easeOut(duration: 0.22), value: words)
        .animation(.easeOut(duration: 0.22), value: typing)
        .clipped(antialiased: false)
        .zIndex(-1)
    }

    private var title: String {
        switch stage {
        case .looking: "Link a computer"
        case .linking: lit < 2 ? "Knocking" : "It opened"
        case .linked: "\(name) is linked"
        }
    }

    private var words: String {
        if let problem { return problem }
        return switch stage {
        case .looking: typing ? "On your computer, press Copy as a link instead, and paste it here." : denied ? "Wisp can't use the camera. Allow it in Settings, or paste the link your computer shows." : "Hold it up to the code on your computer: Settings, Phone, Link a phone."
        case .linking: lit < 2 ? "Finding your computer. This takes a few seconds." : "Fetching what's on \(name)."
        case .linked: count == 0 ? "You can make a server on it from here." : count == 1 ? "Its server is ready for you." : "Its \(count) servers are ready for you."
        }
    }

    // MARK: What happens

    private func slide(_ to: Bool, gently: Bool = false) {
        guard open != to else { return }
        Feel.play(to ? .open : .close)
        if !to { Feel.play(.land, volume: 0.6, after: 0.3) }
        withAnimation(calm ? .easeInOut(duration: 0.3) : .timingCurve(0.5, 0, 0.12, 1, duration: gently ? 0.95 : 0.46)) { open = to }
    }

    private func seen(_ code: String?, _ at: [CGPoint]) {
        guard stage == .looking, !stamped else { return }
        guard let code else {
            if corners != nil { withAnimation(.spring(duration: 0.6, bounce: 0.25)) { corners = nil } }
            if strange { (strange, problem) = (false, nil) }
            return
        }
        if corners == nil { Feel.play(.tick) }
        withAnimation(.spring(duration: 0.3, bounce: 0.25)) { corners = at }
        guard code.hasPrefix("wisp://link/") else {
            strange = true
            problem = "That's some other code. Wisp's is under Settings, Phone, on your computer."
            return
        }
        // The one that just didn't work gets a rest before it's tried again.
        guard tried.code != code || tried.at.timeIntervalSinceNow < -6 else { return }
        stamped = true
        problem = nil
        Task {
            try? await Task.sleep(for: .milliseconds(330))
            Feel.play(.land)
            try? await Task.sleep(for: .milliseconds(260))
            use(code)
        }
    }

    private func use(_ code: String) {
        guard stage == .looking, !code.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        problem = nil
        stage = .linking
        hops += 1
        light(1)
        slide(false)
        Task {
            do {
                async let shown: Void? = try? Task.sleep(for: .milliseconds(900))
                let made = try await Wisp.shared.computer(from: code)
                await shown
                name = made.name
                light(2)
                let end = Date.now + 5
                async let pause: Void? = try? Task.sleep(for: .milliseconds(700))
                while Wisp.shared.servers[made.id] == nil, Date.now < end { try? await Task.sleep(for: .milliseconds(80)) }
                await pause
                count = Wisp.shared.servers[made.id]?.count ?? 0
                light(3)
                try? await Task.sleep(for: .milliseconds(520))
                stage = .linked
                hops += 1
                Feel.play(.bell)
                slide(true, gently: true)
                try? await Task.sleep(for: .seconds(4))
                dismiss()
            } catch {
                tried = (code, .now)
                problem = error.localizedDescription
                Feel.play(.wrong)
                stage = .looking
                withAnimation(.easeOut(duration: 0.4)) { lit = 0 }
                stamped = false
                corners = nil
                if !typing, !denied { slide(true) }
            }
        }
    }

    private func light(_ number: Int) {
        Feel.play(.on)
        withAnimation(.easeOut(duration: 0.5)) { lit = number }
    }
}

/// One paper door: panes in a wooden frame, lit from behind once there's light.
private struct Leaf: View {
    let glow: Bool
    var body: some View {
        ZStack {
            Wood(edge: 10)
            VStack(spacing: 5) {
                ForEach(0..<4, id: \.self) { row in
                    HStack(spacing: 5) {
                        ForEach(0..<2, id: \.self) { _ in
                            Parchment(edge: 6)
                                .overlay {
                                    ZStack {
                                        Color(red: 0.11, green: 0.07, blue: 0.09).opacity(glow ? 0 : 0.42)
                                        LinearGradient(colors: [.amber.opacity(0.12 + Double(row) * 0.07), .amber.opacity(0.2 + Double(row) * 0.09)], startPoint: .top, endPoint: .bottom).opacity(glow ? 1 : 0)
                                    }
                                    .padding(4)
                                }
                        }
                    }
                }
                Slice(name: "field", cut: CGSize(width: 13, height: 13), edge: 7).frame(height: 62)
            }
            .padding(12)
        }
        .shadow(color: .black.opacity(0.55), radius: 9)
    }
}

/// The shrine's red seals. They drift where the code should go, and land on its corners.
private struct Seals: View {
    let corners: [CGPoint]?
    let stamped: Bool
    let room: CGSize
    @Environment(\.calm) private var calm
    var body: some View {
        TimelineView(.animation(paused: corners != nil || calm)) { time in
            let t = time.date.timeIntervalSinceReferenceDate, side = min(room.width - 150, 230.0) / 2
            ZStack {
                ForEach(0..<4, id: \.self) { n in
                    let idle = CGPoint(x: room.width / 2 + (n == 0 || n == 3 ? -side : side), y: room.height * 0.5 + (n < 2 ? -side : side))
                    let drift = calm || corners != nil ? .zero : CGSize(width: sin(t * 1.1 + Double(n) * 1.7) * 5, height: cos(t * 0.9 + Double(n) * 2.1) * 5)
                    let at = corners.flatMap { $0.count == 4 ? $0[n] : nil } ?? idle
                    Pic("seal")
                        .frame(width: 30)
                        .rotationEffect(.degrees(corners == nil ? sin(t * 0.8 + Double(n)) * 9 : Double(n) * 90))
                        .scaleEffect(stamped ? 1.25 : 1)
                        .shadow(color: .black.opacity(0.5), radius: stamped ? 1 : 5, y: stamped ? 1 : 5)
                        .position(at)
                        .offset(drift)
                        .animation(.spring(duration: 0.24, bounce: 0.55), value: stamped)
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Three lanterns on a rope. They hang down whichever way the phone is held, and swing with it.
private struct Hung: View {
    let lit: Int
    let width: CGFloat
    @State private var swing = Swing()
    @Environment(\.calm) private var calm
    var body: some View {
        TimelineView(.animation(paused: calm)) { time in
            let angles = calm ? [0, 0, 0] : swing.step(to: time.date)
            ZStack(alignment: .top) {
                Image(uiImage: Art.image("rope", scale: 1.5)).resizable(resizingMode: .tile).frame(width: width, height: 8.6)
                ForEach(0..<3, id: \.self) { n in
                    Lantern(lit: lit > n, width: 40)
                        .background { RadialGradient(colors: [.amber.opacity(0.5), .clear], center: .center, startRadius: 4, endRadius: 78).frame(width: 160, height: 160).opacity(lit > n ? 1 : 0) }
                        .rotationEffect(.radians(angles[n]), anchor: UnitPoint(x: 0.5, y: 0.04))
                        .position(x: width * (0.25 + 0.25 * CGFloat(n)), y: 32)
                }
            }
            .frame(width: width, height: 70)
        }
        .onAppear { swing.start() }
        .onDisappear { swing.stop() }
        .onChange(of: lit) { if lit > 0 { swing.push(lit - 1) } }
        .allowsHitTesting(false)
        .accessibilityElement()
        .accessibilityLabel("\(lit) of 3 lanterns lit")
    }
}

/// Pendulums pulled by where down is.
private final class Swing {
    private let motion = CMMotionManager()
    private var at = [0.0, 0, 0], speed = [0.0, 0, 0]
    private var last: Date?

    func start() {
        guard motion.isDeviceMotionAvailable else { return }
        motion.deviceMotionUpdateInterval = 1 / 60
        motion.startDeviceMotionUpdates()
    }
    func stop() { motion.stopDeviceMotionUpdates() }
    func push(_ n: Int) { speed[n] += n == 1 ? -3.2 : 3.2 }

    func step(to now: Date) -> [Double] {
        let passed = min(0.05, max(0, now.timeIntervalSince(last ?? now)))
        last = now
        // Lying flat there's no down to hang to, so they go back to straight.
        var down = sin(now.timeIntervalSinceReferenceDate * 1.3) * 0.03
        if let pull = motion.deviceMotion?.gravity { down = max(-0.9, min(0.9, -atan2(pull.x, max(0.25, -pull.y)))) }
        for n in 0..<3 {
            let stiff = 62.0 + Double(n) * 9
            for _ in 0..<2 {
                speed[n] += ((down - at[n]) * stiff - speed[n] * 2.6) * passed / 2
                at[n] += speed[n] * passed / 2
            }
        }
        return at
    }
}

/// What the camera sees, and where in it a code is.
private struct Camera: UIViewRepresentable {
    let watching: Bool
    let seen: (String?, [CGPoint]) -> Void
    let denied: () -> Void

    #if targetEnvironment(simulator)
    func makeUIView(context: Context) -> PretendCamera { PretendCamera() }
    func updateUIView(_ view: PretendCamera, context: Context) { view.seen = watching ? seen : { _, _ in } }
    #else
    final class Finder: UIView, AVCaptureMetadataOutputObjectsDelegate {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        private let session = AVCaptureSession()
        private var preview: AVCaptureVideoPreviewLayer? { layer as? AVCaptureVideoPreviewLayer }
        private var lost: DispatchWorkItem?
        var watching = false
        var seen: (String?, [CGPoint]) -> Void = { _, _ in }

        func start(denied: @escaping () -> Void) {
            AVCaptureDevice.requestAccess(for: .video) { allowed in
                DispatchQueue.main.async {
                    guard allowed, let camera = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: camera), self.session.canAddInput(input) else { return denied() }
                    self.session.addInput(input)
                    let output = AVCaptureMetadataOutput()
                    self.session.addOutput(output)
                    output.setMetadataObjectsDelegate(self, queue: .main)
                    output.metadataObjectTypes = [.qr]
                    self.preview?.session = self.session
                    self.preview?.videoGravity = .resizeAspectFill
                    DispatchQueue.global(qos: .userInitiated).async { self.session.startRunning() }
                }
            }
        }

        func stop() { DispatchQueue.global().async { [session] in session.stopRunning() } }

        func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from connection: AVCaptureConnection) {
            guard watching else { return }
            let codes = objects.compactMap { preview?.transformedMetadataObject(for: $0) as? AVMetadataMachineReadableCodeObject }
            guard let code = codes.first(where: { $0.stringValue?.hasPrefix("wisp://link/") == true }) ?? codes.first, let text = code.stringValue else { return }
            // Corners come from the top left, the other way round than a clock.
            let at = code.corners.count == 4 ? [code.corners[0], code.corners[3], code.corners[2], code.corners[1]] : []
            seen(text, at)
            lost?.cancel()
            let work = DispatchWorkItem { [weak self] in self?.seen(nil, []) }
            lost = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: work)
        }
    }

    func makeUIView(context: Context) -> Finder {
        let view = Finder()
        view.start(denied: denied)
        return view
    }
    func updateUIView(_ view: Finder, context: Context) {
        view.watching = watching
        view.seen = seen
    }
    static func dismantleUIView(_ view: Finder, coordinator: ()) { view.stop() }
    #endif
}
