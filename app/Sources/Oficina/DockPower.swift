import AppKit
import IOKit.ps

// MARK: Economia de bateria

/// Fora da tomada (ou com o Modo de Pouca Energia), os enfeites da Dock param:
/// neve, faíscas dos temas, mascote passeando e limpa-neve. Vale junto com
/// "Reduzir movimento". Ligada por padrão; desliga no botão direito da Dock.
@MainActor
final class DockPower: ObservableObject {
    static let shared = DockPower()
    static let key = "dockBatterySaver"

    /// Os enfeites estão parados agora (economia ligada e fora da tomada).
    @Published private(set) var saving = false
    private var source: CFRunLoopSource?

    /// Parar os enfeites: "Reduzir movimento" ou a economia de bateria.
    static var calm: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion || shared.saving }

    static var wanted: Bool { UserDefaults.standard.object(forKey: key) as? Bool ?? true }

    private init() {
        // O sistema avisa quando troca de fonte de energia: nada fica perguntando.
        if let s = IOPSNotificationCreateRunLoopSource({ _ in
            Task { @MainActor in DockPower.shared.refresh() }
        }, nil)?.takeRetainedValue() {
            CFRunLoopAddSource(CFRunLoopGetMain(), s, .defaultMode)
            source = s
        }
        NotificationCenter.default.addObserver(forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main) { _ in
            Task { @MainActor in DockPower.shared.refresh() }
        }
        refresh()
    }

    static func onBattery() -> Bool {
        guard let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let type = IOPSGetProvidingPowerSourceType(blob)?.takeUnretainedValue() else { return false }
        return (type as String) == "Battery Power"
    }

    func refresh() {
        let now = Self.wanted && (Self.onBattery() || ProcessInfo.processInfo.isLowPowerModeEnabled)
        if now != saving {
            saving = now
            NSLog("Oficina: economia de bateria %@", now ? "ligada (enfeites parados)" : "desligada")
        }
    }
}
