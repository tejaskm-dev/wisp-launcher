import AVFoundation
import CoreHaptics
import SwiftUI

/// How the app should look, sound and feel, set behind the gear. Kept on this phone only.
@MainActor @Observable
final class Taste {
    static let shared = Taste()

    var sounds: Bool { didSet { store.set(sounds, forKey: "sounds") } }
    /// soft, normal or loud
    var loud: String { didSet { store.set(loud, forKey: "loud") } }
    var haptics: Bool { didSet { store.set(haptics, forKey: "haptics") } }
    var calm: Bool { didSet { store.set(calm, forKey: "calm") } }
    var petals: Bool { didSet { store.set(petals, forKey: "petals") } }
    var signs: Bool { didSet { store.set(signs, forKey: "signs") } }
    /// The tab the app opens on, or "last".
    var start: String { didSet { store.set(start, forKey: "start") } }

    /// The computer whose servers are shown, or empty for all.
    var place: String { didSet { store.set(place, forKey: "place") } }

    @ObservationIgnored private let store = UserDefaults.standard

    private init() {
        store.register(defaults: ["sounds": true, "loud": "normal", "haptics": true, "petals": true, "signs": true, "start": "home"])
        sounds = store.bool(forKey: "sounds")
        loud = store.string(forKey: "loud") ?? "normal"
        haptics = store.bool(forKey: "haptics")
        calm = store.bool(forKey: "calm")
        petals = store.bool(forKey: "petals")
        signs = store.bool(forKey: "signs")
        start = store.string(forKey: "start") ?? "home"
        place = store.string(forKey: "place") ?? ""
    }

    static let tabs: [(id: String, tab: Tab)] = [("home", .home), ("servers", .servers), ("friends", .friends), ("you", .you)]
    var firstTab: Tab {
        let id = start == "last" ? store.string(forKey: "tab") : start
        return Self.tabs.first { $0.id == id }?.tab ?? .home
    }
    func was(on tab: Tab) { store.set(Self.tabs.first { $0.tab == tab }?.id, forKey: "tab") }
}

extension EnvironmentValues {
    /// Less movement: the phone's own setting, or the one behind the gear.
    @Entry var calm = false
}

/// Everything that makes a sound, with the knock that goes with it.
enum Cue: String, CaseIterable {
    case tap, press, tick, hop, land, open, close, sheet, on, off, send, chime, bell, drum, done, wrong

    fileprivate var takes: [String] { self == .tap ? ["tap1", "tap2", "tap3"] : [rawValue] }

    /// Shaped like the sound: where it knocks, it knocks.
    fileprivate var knocks: [CHHapticEvent] {
        switch self {
        case .tap: [knock(0.45, 0.6)]
        case .press: [knock(0.75, 0.35, at: 0.02)]
        case .tick: [knock(0.35, 0.85)]
        case .hop: [knock(0.35, 0.5)]
        case .land: [knock(0.8, 0.3), knock(0.25, 0.2, at: 0.07)]
        case .open: [hum(0.22, 0.25, for: 0.17), knock(0.38, 0.4, at: 0.18)]
        case .close: [hum(0.16, 0.2, for: 0.09), knock(0.5, 0.3, at: 0.1)]
        case .sheet: [hum(0.2, 0.15, for: 0.2)]
        case .on: [knock(0.55, 0.8), hum(0.24, 0.35, for: 0.22, at: 0.02)]
        case .off: [knock(0.42, 0.3)]
        case .send: [hum(0.2, 0.5, for: 0.09), knock(0.42, 0.7, at: 0.1)]
        case .chime: [knock(0.5, 0.75), knock(0.3, 0.9, at: 0.1)]
        case .bell: [knock(0.95, 0.3), hum(0.42, 0.2, for: 0.55, at: 0.03)]
        case .drum: [knock(1, 0.1), hum(0.35, 0.05, for: 0.14, at: 0.02)]
        case .done: [knock(0.45, 0.5), knock(0.7, 0.7, at: 0.11)]
        case .wrong: [knock(0.85, 0.25), knock(0.7, 0.2, at: 0.115)]
        }
    }

    private func knock(_ strength: Float, _ sharp: Float, at time: TimeInterval = 0) -> CHHapticEvent {
        CHHapticEvent(eventType: .hapticTransient, parameters: [.init(parameterID: .hapticIntensity, value: strength), .init(parameterID: .hapticSharpness, value: sharp)], relativeTime: time)
    }
    private func hum(_ strength: Float, _ sharp: Float, for length: TimeInterval, at time: TimeInterval = 0) -> CHHapticEvent {
        CHHapticEvent(eventType: .hapticContinuous, parameters: [.init(parameterID: .hapticIntensity, value: strength), .init(parameterID: .hapticSharpness, value: sharp), .init(parameterID: .decayTime, value: Float(length)), .init(parameterID: .sustained, value: 0)], relativeTime: time, duration: length)
    }
}

/// Plays them. Off the main thread, so nothing on screen waits for a sound.
@MainActor
enum Feel {
    private static let speaker = Speaker()
    private static let motor = Motor()
    private static var played: [Cue: Date] = [:]

    static func warm() {
        speaker.load()
        motor.warm()
    }

    static func play(_ cue: Cue, volume: Float = 1, after delay: TimeInterval = 0) {
        let now = Date.now
        // A server coming up is told by its bell; the sign that says the same stays quiet.
        if cue == .done || cue == .chime, [Cue.bell, .drum, .wrong].contains(where: { now.timeIntervalSince(played[$0] ?? .distantPast) < 1.2 }) { return }
        if now.timeIntervalSince(played[cue] ?? .distantPast) < 0.045 { return }
        played[cue] = now
        let taste = Taste.shared
        if taste.sounds { speaker.play(cue.takes.randomElement()!, volume: volume * (["soft": 0.45, "loud": 1.9][taste.loud] ?? 1), after: delay) }
        if taste.haptics { motor.play(cue, after: delay) }
    }
}

private final class Speaker: @unchecked Sendable {
    private let queue = DispatchQueue(label: "app.wisp.sounds", qos: .userInteractive)
    private let engine = AVAudioEngine()
    private var voices: [AVAudioPlayerNode] = []
    private var sounds: [String: AVAudioPCMBuffer] = [:]
    private var next = 0
    private var rest: DispatchWorkItem?

    func load() {
        queue.async { [self] in
            guard sounds.isEmpty else { return }
            // Quiet when the phone is on silent, and music keeps playing.
            try? AVAudioSession.sharedInstance().setCategory(.ambient)
            for name in Cue.allCases.flatMap(\.takes) {
                guard let url = Bundle.main.url(forResource: name, withExtension: "caf", subdirectory: "Sounds"), let file = try? AVAudioFile(forReading: url),
                      let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(file.length)), (try? file.read(into: buffer)) != nil else { continue }
                sounds[name] = buffer
            }
            guard let format = sounds.values.first?.format else { return }
            voices = (0..<6).map { _ in
                let voice = AVAudioPlayerNode()
                engine.attach(voice)
                engine.connect(voice, to: engine.mainMixerNode, format: format)
                return voice
            }
        }
    }

    func play(_ name: String, volume: Float, after delay: TimeInterval) {
        queue.asyncAfter(deadline: .now() + delay) { [self] in
            guard let sound = sounds[name], !voices.isEmpty else { return }
            if !engine.isRunning {
                do { try engine.start() } catch { return }
            }
            let voice = voices[next]
            next = (next + 1) % voices.count
            voice.stop()
            voice.volume = volume
            voice.scheduleBuffer(sound)
            voice.play()
            // The speaker is let go when nothing's been pressed for a while.
            rest?.cancel()
            let work = DispatchWorkItem { [self] in engine.pause() }
            rest = work
            queue.asyncAfter(deadline: .now() + 6, execute: work)
        }
    }
}

private final class Motor: @unchecked Sendable {
    private let queue = DispatchQueue(label: "app.wisp.haptics", qos: .userInteractive)
    private var engine: CHHapticEngine?

    func warm() {
        queue.async { [self] in
            guard engine == nil, CHHapticEngine.capabilitiesForHardware().supportsHaptics, let made = try? CHHapticEngine() else { return }
            made.playsHapticsOnly = true
            made.isAutoShutdownEnabled = true
            made.resetHandler = { [weak self] in self?.queue.async { try? self?.engine?.start() } }
            try? made.start()
            engine = made
        }
    }

    func play(_ cue: Cue, after delay: TimeInterval) {
        queue.asyncAfter(deadline: .now() + delay) { [self] in
            guard let engine, let pattern = try? CHHapticPattern(events: cue.knocks, parameters: []) else { return }
            try? engine.start()
            try? engine.makePlayer(with: pattern).start(atTime: CHHapticTimeImmediate)
        }
    }
}

/// A button that's only a picture: it gives a little and clicks.
struct IconButton: ButtonStyle {
    var quiet = false
    @Environment(\.calm) private var calm
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed && !calm ? 0.88 : 1)
            .animation(.spring(duration: configuration.isPressed ? 0.08 : 0.32, bounce: 0.45), value: configuration.isPressed)
            .onChange(of: configuration.isPressed) { if configuration.isPressed, !quiet { Feel.play(.tap) } }
    }
}
