import AppKit

// MARK: Estação ligada a uma Mesa

/// Cada estação pode ficar ligada a uma Mesa do macOS (Mission Control): ao ir para
/// aquela Mesa, a Dock troca para a estação dela. O macOS não diz em público qual
/// Mesa está na frente; a lista vem do mesmo serviço que o Mission Control usa
/// (CoreGraphics), procurado na hora e sem travar nada se um dia sumir. Só ouve o
/// aviso de troca de Mesa, e só com alguma estação ligada.
@MainActor
final class DockSpaces {
    private unowned let store: DockStore
    private var observer: NSObjectProtocol?

    init(store: DockStore) { self.store = store }

    func update() {
        let on = store.envs.contains { $0.space != nil } && store.envs.count > 1
        if on, observer == nil {
            observer = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.activeSpaceDidChangeNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.follow() }
            }
        } else if !on, let o = observer {
            NSWorkspace.shared.notificationCenter.removeObserver(o)
            observer = nil
        }
    }

    private func follow() {
        guard let n = Self.current(), let i = store.envs.firstIndex(where: { $0.space == n }), i != store.active else { return }
        NSLog("Oficina: Mesa %d, estação %@", n, store.envs[i].title)
        store.switchTo(i)
    }

    // O serviço do Mission Control, achado pelo nome (sem ligar o app a ele).
    private typealias ConnFn = @convention(c) () -> Int32
    private typealias ActiveFn = @convention(c) (Int32) -> UInt64
    private typealias SpacesFn = @convention(c) (Int32) -> Unmanaged<CFArray>?

    private static let lib = dlopen("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics", RTLD_LAZY)
    private static func fn<T>(_ name: String, _ type: T.Type) -> T? {
        guard let lib, let p = dlsym(lib, name) else { return nil }
        return unsafeBitCast(p, to: type)
    }

    /// O número da Mesa na frente (1, 2, 3… no monitor dela), ou nil se não der para saber.
    static func current() -> Int? {
        guard let conn = fn("CGSMainConnectionID", ConnFn.self), let active = fn("CGSGetActiveSpace", ActiveFn.self),
              let spaces = fn("CGSCopyManagedDisplaySpaces", SpacesFn.self) else { return nil }
        let c = conn()
        guard let list = spaces(c)?.takeRetainedValue() as? [[String: Any]] else { return nil }
        return number(active: active(c), displays: list)
    }

    /// Quantas Mesas há no monitor da Mesa na frente (para o menu).
    static func count() -> Int {
        guard let conn = fn("CGSMainConnectionID", ConnFn.self), let active = fn("CGSGetActiveSpace", ActiveFn.self),
              let spaces = fn("CGSCopyManagedDisplaySpaces", SpacesFn.self) else { return 0 }
        let c = conn()
        guard let list = spaces(c)?.takeRetainedValue() as? [[String: Any]] else { return 0 }
        return desktops(active: active(c), displays: list).count
    }

    /// As Mesas comuns (sem os apps em tela cheia) do monitor que tem a Mesa `active`.
    static func desktops(active: UInt64, displays: [[String: Any]]) -> [UInt64] {
        func id(_ s: [String: Any]) -> UInt64? { (s["ManagedSpaceID"] as? NSNumber)?.uint64Value ?? (s["id64"] as? NSNumber)?.uint64Value }
        for d in displays {
            let all = d["Spaces"] as? [[String: Any]] ?? []
            guard all.contains(where: { id($0) == active }) else { continue }
            return all.filter { ($0["type"] as? NSNumber)?.intValue ?? 0 == 0 }.compactMap(id)
        }
        return []
    }

    static func number(active: UInt64, displays: [[String: Any]]) -> Int? {
        desktops(active: active, displays: displays).firstIndex(of: active).map { $0 + 1 }
    }
}
