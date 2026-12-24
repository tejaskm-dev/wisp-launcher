import SwiftUI
import UIKit

@main
struct WispApp: App {
    @UIApplicationDelegateAdaptor(Turning.self) private var turning
    @Environment(\.scenePhase) private var phase
    private let wisp = Wisp.shared

    var body: some SwiftUI.Scene {
        WindowGroup {
            Root()
                .preferredColorScheme(.dark)
                .tint(.amber)
                .dynamicTypeSize(...DynamicTypeSize.accessibility1)
                .onAppear { wisp.start() }
                .onOpenURL { wisp.visit($0) }
        }
        .onChange(of: phase) { was, now in
            // Links are dropped when the app leaves the screen, and found again when it's back.
            if now == .active, was != .active { Task { await wisp.wake() } }
            if now == .background {
                wisp.left()
                Task { await wisp.rest() }
            }
        }
        .backgroundTask(.appRefresh(Wisp.look)) {
            await Wisp.shared.quietly()
            await Wisp.lookLater()
        }
    }
}

/// Which ways up the app may be: only upright, except where the world is watched.
final class Turning: NSObject, UIApplicationDelegate {
    private static var allowed = UIInterfaceOrientationMask.portrait

    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask { Self.allowed }

    /// `now` turns it even when the phone's own rotation lock is on.
    static func allow(_ ways: UIInterfaceOrientationMask, now: Bool = false) {
        allowed = ways
        for scene in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }) {
            var page = scene.keyWindow?.rootViewController
            while let one = page {
                one.setNeedsUpdateOfSupportedInterfaceOrientations()
                page = one.presentedViewController
            }
            if now { scene.requestGeometryUpdate(.iOS(interfaceOrientations: ways)) }
        }
    }
}

struct Root: View {
    @State private var wisp = Wisp.shared
    private let taste = Taste.shared
    @Environment(\.accessibilityReduceMotion) private var phoneCalm
    private var calm: Bool { phoneCalm || taste.calm }

    var body: some View {
        GeometryReader { space in
            let bottom = max(space.safeAreaInsets.bottom - 8, 10)
            ZStack(alignment: .bottom) {
                Color.ink
                if wisp.isNew, wisp.ready {
                    Welcome().transition(.opacity)
                } else {
                    tabs
                    Dock(bottom: bottom)
                        .offset(y: wisp.hidesDock ? bottom + 140 : 0)
                        .animation(calm ? nil : .spring(duration: 0.42, bounce: 0.12), value: wisp.hidesDock)
                }
            }
            .ignoresSafeArea()
            .animation(.easeInOut(duration: 0.4), value: wisp.isNew)
        }
        .background(Color.ink)
        .ignoresSafeArea(.keyboard)
        .overlay(alignment: .top) { Notice() }
        .clothSheet(item: $wisp.question) { Asking(question: $0) }
        .clothSheet(item: $wisp.joining) { JoinSheet(id: $0) }
        .clothSheet(isPresented: $wisp.choosing) { ChooseAccount() }
        .clothSheet(isPresented: $wisp.naming) { GamertagSheet() }
        .clothSheet(item: $wisp.reporting) { ReportSheet(who: $0) }
        .clothSheet(item: $wisp.door) { JoinFriend(door: $0) }
        .clothSheet(item: $wisp.inviting) { InviteSheet(to: $0) }
        // One opened before Wisp is set up waits for the welcome to be over.
        .clothSheet(item: Binding { wisp.ready && !wisp.isNew ? wisp.invited : nil } set: { wisp.invited = $0 }) { Invited(code: $0.name) }
        .fullScreenCover(isPresented: $wisp.linking) { LinkComputer().environment(\.calm, calm) }
        .environment(\.calm, calm)
        .onAppear { Feel.warm() }
        // Pages slide like doors: one sound in, one out.
        .onChange(of: wisp.paths) { was, now in
            let deep = { (paths: [Tab: [Route]]) in paths.values.reduce(0) { $0 + $1.count } }
            if deep(now) != deep(was) { Feel.play(deep(now) > deep(was) ? .open : .close) }
            // The sign about a chat goes once you're in it.
            if let open = wisp.toast?.open, open == wisp.path.last { wisp.toast = nil }
        }
        .onChange(of: wisp.tab) {
            taste.was(on: wisp.tab)
            // The tabs are kept, and so would be a keyboard that was open in the one you left.
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        }
    }

    private var tabs: some View {
        ZStack {
            ForEach(Tab.allCases, id: \.self) { tab in
                Kept(tab: tab, now: wisp.tab) { pages in
                    NavigationStack(path: wisp.binding(tab)) {
                        Group {
                            switch tab {
                            case .home: Home()
                            case .servers: Servers()
                            case .friends: Friends()
                            case .you: You()
                            }
                        }
                        .plain()
                        .navigationDestination(for: Route.self) { Screen(route: $0).plain().modifier(Grows(route: $0, pages: pages)) }
                    }
                }
            }
        }
    }
}

/// A tab is made the first time it's opened, and kept as it was left. The tabs lie side by side the
/// way the dock has them, so pressing one further right brings it in from the right.
private struct Kept<Content: View>: View {
    let tab: Tab
    let now: Tab
    @ViewBuilder let content: (Namespace.ID) -> Content
    @State private var made = false
    @Namespace private var pages
    @Environment(\.calm) private var calm

    var body: some View {
        let shown = tab == now, side: CGFloat = shown ? 0 : tab.rawValue < now.rawValue ? -1 : 1
        ZStack { if made || shown { content(pages).environment(\.pages, pages) } }
            .opacity(shown ? 1 : 0)
            .animation(shown ? .easeOut(duration: 0.26).delay(0.05) : .easeOut(duration: 0.17), value: shown)
            .scaleEffect(calm || shown ? 1 : 0.965)
            .offset(x: calm ? 0 : side * 120)
            .animation(calm ? nil : .spring(duration: 0.46, bounce: 0.16), value: side)
            .zIndex(shown ? 1 : 0)
            .allowsHitTesting(shown)
            .accessibilityHidden(!shown)
            .onChange(of: shown, initial: true) { if shown { made = true } }
            // Built before it's needed, so nothing is still being laid out while it glides in.
            .task {
                try? await Task.sleep(for: .milliseconds(500 + 200 * tab.rawValue))
                made = true
            }
    }
}

extension EnvironmentValues { @Entry var pages: Namespace.ID? }

/// What was pressed grows into the page it opens, and the page goes back into it.
private struct Opens: ViewModifier {
    let route: Route
    let round: Bool
    @Environment(\.pages) private var pages
    func body(content: Content) -> some View {
        if let pages { content.matchedTransitionSource(id: route, in: pages) { $0.background(.clear).clipShape(.rect(cornerRadius: round ? 22 : 6)) } } else { content }
    }
}

/// The page's side of it. With calmer movement it's only a fade.
private struct Grows: ViewModifier {
    let route: Route
    let pages: Namespace.ID
    @Environment(\.calm) private var calm
    func body(content: Content) -> some View {
        if calm { content } else { content.navigationTransition(.zoom(sourceID: route, in: pages)) }
    }
}

extension View { func opens(_ route: Route, round: Bool = false) -> some View { modifier(Opens(route: route, round: round)) } }

struct Screen: View {
    let route: Route
    var body: some View {
        switch route {
        case .server(let id): ServerPage(id: id)
        case .players(let id): Players(id: id)
        case .role(let id, let role): RolePage(id: id, role: role)
        case .mods(let id): Mods(id: id)
        case .addMods(let id): AddMods(id: id)
        case .world(let id): World(id: id)
        case .look(let id): ServerLook(id: id)
        case .connections(let id): Connections(id: id)
        case .settings(let id): Settings(id: id)
        case .allSettings(let id): AllSettings(id: id)
        case .console(let id): Console(id: id)
        case .newServer(let computer): NewServer(computer: computer)
        case .moderate(let computer, let server): Moderate(computer: computer, server: server)
        case .chat(let conversation): Chat(conversation: conversation)
        case .friend(let code): FriendPage(code: code)
        case .app: AppSettings()
        case .legal(let id): LegalPage(id: id)
        }
    }
}

extension View {
    /// Wisp draws its own tops; the swipe back from the edge stays.
    func plain() -> some View { toolbarVisibility(.hidden, for: .navigationBar).background(Color.ink.ignoresSafeArea()) }
}

extension UINavigationController: @retroactive UIGestureRecognizerDelegate {
    override open func viewDidLoad() {
        super.viewDidLoad()
        interactivePopGestureRecognizer?.delegate = self
    }
    public func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool { viewControllers.count > 1 }
}

/// A screen that's been pushed: a way back, its name, and what's in it.
struct Page<Content: View, End: View>: View {
    let title: String
    var sub: String?
    @ViewBuilder var content: Content
    @ViewBuilder var end: End
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content }
                .padding(.horizontal, 18)
                .padding(.top, 8)
                .padding(.bottom, 130)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .scrollDismissesKeyboard(.interactively)
        .ducksDock()
        .safeAreaInset(edge: .top, spacing: 0) {
            HStack(spacing: 6) {
                BackButton()
                VStack(alignment: .leading, spacing: 0) {
                    Text(title).font(.pix(23, relativeTo: .title2)).foregroundStyle(Color.cream).lineLimit(1).accessibilityAddTraits(.isHeader)
                    if let sub { Text(sub).font(.fig(13.5)).foregroundStyle(Color.soft).lineLimit(1) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                end
            }
            .padding(.horizontal, 10)
            .padding(.trailing, 6)
            .frame(minHeight: 50)
            .background { LinearGradient(stops: [.init(color: .ink, location: 0), .init(color: .ink.opacity(0.98), location: 0.84), .init(color: .ink.opacity(0), location: 1)], startPoint: .top, endPoint: .bottom).padding(.bottom, -14).ignoresSafeArea() }
        }
    }
}

extension Page where End == EmptyView { init(title: String, sub: String? = nil, @ViewBuilder content: () -> Content) { self.init(title: title, sub: sub, content: content, end: { EmptyView() }) } }

struct BackButton: View {
    var body: some View {
        Button { Wisp.shared.back() } label: {
            Pic("i-chevron").frame(width: 19).rotationEffect(.degrees(180)).frame(width: 44, height: 44).background(Color.ink.opacity(0.6), in: .circle).contentShape(.circle)
        }
        .buttonStyle(IconButton(quiet: true))
        .accessibilityLabel("Back")
    }
}

/// What just happened, on a wooden sign that drops from the top. Flick it up to put it away.
struct Notice: View {
    var onlyBad = false
    @State private var wisp = Wisp.shared
    @State private var pull: CGFloat = 0
    var body: some View {
        ZStack {
            if let toast = wisp.toast, toast.bad || !onlyBad {
                HStack(spacing: 10) {
                    Lantern(lit: !toast.bad, width: 15)
                    Text(toast.text).font(.fig(15, .semibold)).foregroundStyle(toast.bad ? Color.emberSoft : .cream).lineLimit(toast.bad ? 6 : 2).fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 12)
                .background { Wood() }
                .padding(.horizontal, 24)
                .offset(y: min(0, pull))
                .onTapGesture {
                    if let route = toast.open { wisp.open(route) }
                    wisp.toast = nil
                }
                .gesture(DragGesture().onChanged { pull = $0.translation.height }.onEnded { drag in
                    if drag.translation.height < -12 { wisp.toast = nil }
                    pull = 0
                })
                .accessibilityAddTraits(.isStaticText)
                .task {
                    AccessibilityNotification.Announcement(toast.text).post()
                    try? await Task.sleep(for: .seconds(toast.bad ? 6 : 2.6))
                    if !Task.isCancelled, wisp.toast?.id == toast.id { wisp.toast = nil }
                }
                // Outermost, so a sign that takes another's place gets its own time.
                .id(toast.id)
                .transition(.move(edge: .top).combined(with: .opacity))
            }
        }
        .animation(.spring(duration: 0.45, bounce: 0.25), value: wisp.toast)
    }
}

private struct Asking: View {
    let question: Question
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        SheetTitle(title: question.title, sub: question.text)
        VStack(spacing: 10) {
            Button(question.yes) {
                dismiss()
                question.action()
            }
            .buttonStyle(.shrine(question.danger ? .danger : .paper, wide: true))
            Button(question.no) { dismiss() }.buttonStyle(.shrine(question.danger ? .paper : .wood, wide: true))
        }
    }
}
