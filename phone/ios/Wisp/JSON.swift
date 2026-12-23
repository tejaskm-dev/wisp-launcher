import Foundation

/// What the engine speaks. Fields are read by name (`server.name.text`), and a missing one is just
/// empty: a computer on another version of Wisp shouldn't stop a screen from showing.
@dynamicMemberLookup
enum JSON: Hashable, Sendable {
    case null
    case flag(Bool)
    case number(Double)
    case string(String)
    case array([JSON])
    case object([String: JSON])

    subscript(dynamicMember key: String) -> JSON { self[key] }
    subscript(key: String) -> JSON {
        get { if case .object(let fields) = self { fields[key] ?? .null } else { .null } }
        set {
            var fields: [String: JSON] = if case .object(let known) = self { known } else { [:] }
            fields[key] = newValue
            self = .object(fields)
        }
    }

    var text: String { if case .string(let value) = self { value } else { "" } }
    /// The text, unless there's none.
    var some: String? { text.isEmpty ? nil : text }
    var int: Int { if case .number(let value) = self { Int(value) } else { 0 } }
    var double: Double { if case .number(let value) = self { value } else { 0 } }
    var on: Bool { if case .flag(let value) = self { value } else { false } }
    var all: [JSON] { if case .array(let values) = self { values } else { [] } }
    var texts: [String] { all.map(\.text) }
    var exists: Bool { self != .null }
    /// A time in milliseconds.
    var date: Date? { if case .number(let value) = self { Date(timeIntervalSince1970: value / 1000) } else { nil } }

    init(parsing data: Data) {
        self = (try? JSONSerialization.jsonObject(with: data, options: .fragmentsAllowed)).map(JSON.init(any:)) ?? .null
    }

    private init(any value: Any) {
        switch value {
        case let number as NSNumber: self = CFGetTypeID(number) == CFBooleanGetTypeID() ? .flag(number.boolValue) : .number(number.doubleValue)
        case let string as String: self = .string(string)
        case let array as [Any]: self = .array(array.map(JSON.init(any:)))
        case let object as [String: Any]: self = .object(object.mapValues(JSON.init(any:)))
        default: self = .null
        }
    }

    private var any: Any {
        switch self {
        case .null: NSNull()
        case .flag(let value): value
        case .number(let value): value == value.rounded() && abs(value) < 1e15 ? Int64(value) as Any : value as Any
        case .string(let value): value
        case .array(let values): values.map(\.any)
        case .object(let fields): fields.mapValues(\.any)
        }
    }

    var data: Data { (try? JSONSerialization.data(withJSONObject: any, options: .fragmentsAllowed)) ?? Data("null".utf8) }
}

extension JSON: ExpressibleByStringLiteral, ExpressibleByBooleanLiteral, ExpressibleByIntegerLiteral, ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral, ExpressibleByNilLiteral, ExpressibleByStringInterpolation {
    init(stringLiteral value: String) { self = .string(value) }
    init(booleanLiteral value: Bool) { self = .flag(value) }
    init(integerLiteral value: Int) { self = .number(Double(value)) }
    init(arrayLiteral elements: JSON...) { self = .array(elements) }
    init(dictionaryLiteral elements: (String, JSON)...) { self = .object(Dictionary(elements, uniquingKeysWith: { $1 })) }
    init(nilLiteral: ()) { self = .null }
    init(_ value: String?) { self = value.map(JSON.string) ?? .null }
    init(_ values: [String]) { self = .array(values.map(JSON.string)) }
}
