import SwiftUI

/// A widget row's title and urgency cue, styled as the app's `TaskRow`: the title stays in
/// `text`, and the cue carries the urgency colour. `compact` (the small widget) swaps the label
/// for a dot, so the title keeps the room.
struct DueRowContent: View {
    var title: String
    var label: DueLabel
    var compact: Bool

    var body: some View {
        HStack(spacing: 6) {
            Text(title)
                .font(.subheadline)
                .lineLimit(1)
                .foregroundStyle(Theme.text)
            Spacer(minLength: 0)
            if compact {
                Circle()
                    .fill(Theme.due(label.urgency))
                    .frame(width: 7, height: 7)
                    .accessibilityLabel(label.text)
            } else {
                Text(label.text)
                    .font(.caption)
                    .lineLimit(1)
                    .fixedSize()
                    .foregroundStyle(Theme.due(label.urgency))
            }
        }
    }
}
