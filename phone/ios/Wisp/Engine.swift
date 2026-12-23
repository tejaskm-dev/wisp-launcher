import Foundation
import WispPhone

/// Why something didn't work, in words made to be shown.
struct Said: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

/// The Rust engine: asked by name, answers later, and tells what happens.
enum Engine {
    private static let lock = NSLock()
    nonisolated(unsafe) private static var waiting: [UInt64: CheckedContinuation<JSON, Error>] = [:]
    nonisolated(unsafe) private static var last: UInt64 = 0
    nonisolated(unsafe) fileprivate static var told: @Sendable (JSON) -> Void = { _ in }

    static func start(dir: URL, name: String, model: String, told: @escaping @Sendable (JSON) -> Void) -> Bool {
        self.told = told
        let config: JSON = ["dir": .string(dir.path), "name": .string(name), "model": .string(model)]
        return wisp_start(String(decoding: config.data, as: UTF8.self)) { text in
            guard let text else { return }
            Engine.told(JSON(parsing: Data(bytes: text, count: strlen(text))))
        }
    }

    @discardableResult
    static func call(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        try await withCheckedThrowingContinuation { continuation in
            let id = lock.withLock {
                last += 1
                waiting[last] = continuation
                return last
            }
            wisp_call(id, method, String(decoding: params.data, as: UTF8.self)) { id, ok, text in
                let answer = text.map { JSON(parsing: Data(bytes: $0, count: strlen($0))) } ?? .null
                let waiting = Engine.lock.withLock { Engine.waiting.removeValue(forKey: id) }
                if ok { waiting?.resume(returning: answer) } else { waiting?.resume(throwing: Said(message: answer.text)) }
            }
        }
    }
}
