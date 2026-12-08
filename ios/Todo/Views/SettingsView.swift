import SwiftUI

struct SettingsView: View {
    @Environment(SyncService.self) private var sync
    @Environment(\.dismiss) private var dismiss
    @State private var url = UserDefaults.standard.string(forKey: ServerConfig.defaultsKey) ?? ""

    private let overridden = ServerConfig.isOverridden()

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("http://host:8787", text: $url)
                        .keyboardType(.URL)
                        .textContentType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .accessibilityIdentifier("serverURL")
                        .onSubmit(save)
                } header: {
                    Text("Server")
                } footer: {
                    Text("Your sync server's address on the tailnet. Leave empty to keep tasks on this device only.")
                }
                .listRowBackground(Theme.surface)

                Section {
                    LabeledContent("Status") { SyncStatusLabel() }
                    if overridden {
                        Text("TODO_SERVER_URL is set and overrides the address above.")
                            .font(.footnote).foregroundStyle(Theme.textMuted)
                    }
                }
                .listRowBackground(Theme.surface)
            }
            .themedList()
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            // Like iOS Settings, there is nothing to cancel: closing the sheet any way saves.
            .onDisappear(perform: save)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }

    private func save() {
        guard ServerConfig.save(url) else { return }
        Task { await sync.sync() }
    }
}
