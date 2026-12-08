import SwiftUI

/// The desktop's semantic tokens (`crates/desktop/src/theme.rs`), same names and values. Views
/// ask for a role, never a hex, so a palette change happens here only.
enum Theme {
    static let background = Color(hex: 0x161616)
    static let surface = Color(hex: 0x1F1F1F)
    static let surfaceHover = Color(hex: 0x292929)
    static let border = Color(hex: 0x333333)
    static let text = Color(hex: 0xE6E6E6)
    static let textMuted = Color(hex: 0x939393)
    static let accent = Color(hex: 0x0A84FF)
    static let danger = Color(hex: 0xFF453A)
    static let success = Color(hex: 0x30D158)
    static let warning = Color(hex: 0xFF9F0A)

    /// A priority flag's colour. Low stays neutral: the accent already means "due today" and
    /// "done", so a blue flag would read as a date or state signal.
    static func flag(_ priority: Priority) -> Color {
        switch priority {
        case .high: danger
        case .medium: warning
        case .low, .none: textMuted
        }
    }

    /// A due label's colour, in the app and the widget alike.
    static func due(_ urgency: Urgency) -> Color {
        switch urgency {
        case .overdue: danger
        case .today: accent
        case .later: textMuted
        }
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255)
    }
}

extension View {
    /// The neutral dark surfaces behind a system `List` or `Form`.
    func themedList() -> some View {
        scrollContentBackground(.hidden).background(Theme.background)
    }
}
