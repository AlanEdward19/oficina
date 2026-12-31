import AppKit
import SwiftUI

// MARK: Uma Dock em cada monitor

/// Com "Em todos os monitores" ligado, cada monitor a mais ganha uma Dock com a
/// mesma estação e os mesmos widgets. Ela aparece e some junto com a principal;
/// com a ocultação ligada, encostar na borda de qualquer monitor revela todas.
@MainActor
final class DockMirrors {
    @MainActor
    private final class Mirror {
        let panel: NSPanel
        let host: TrackingHost<DockView>
        let pointer: DockPointer
        let edge: NSPanel
        let edgeView = TrackingHost(rootView: Color.clear)
        var screenID: CGDirectDisplayID

        init(store: DockStore, screenID: CGDirectDisplayID, askName: @escaping (String, String, @escaping (String) -> Void) -> Void, reveal: @escaping () -> Void) {
            self.screenID = screenID
            let pointer = DockPointer()
            self.pointer = pointer
            panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            panel.isOpaque = false
            panel.backgroundColor = .clear
            panel.hasShadow = false
            panel.level = .floating
            panel.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenNone]
            host = TrackingHost(rootView: DockView(store: store, prefs: store.prefs, pointer: pointer, askName: askName, framesChanged: { _ in }))
            host.onMove = { p in if pointer.location != p { pointer.location = p } }
            host.onHover = { inside in if !inside { pointer.location = nil } }
            panel.contentView = host
            edge = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            edge.isOpaque = false
            edge.backgroundColor = NSColor(white: 1, alpha: 0.004)
            edge.hasShadow = false
            edge.level = .floating
            edge.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
            edge.contentView = edgeView
            edgeView.onHover = { inside in if inside { reveal() } }
        }

        func close() {
            panel.orderOut(nil)
            edge.orderOut(nil)
        }
    }

    private var list: [Mirror] = []
    var reveal: () -> Void = {}

    static func id(_ screen: NSScreen) -> CGDirectDisplayID {
        (screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value ?? 0
    }

    /// Põe (ou tira) as cópias nos monitores a mais, na borda da Dock principal.
    func sync(store: DockStore, askName: @escaping (String, String, @escaping (String) -> Void) -> Void, on: Bool, shown: Bool) {
        let screens = on ? Array(NSScreen.screens.dropFirst()) : []
        let ids = screens.map(Self.id)
        for m in list where !ids.contains(m.screenID) { m.close() }
        list.removeAll { !ids.contains($0.screenID) }
        for (screen, id) in zip(screens, ids) {
            let m = list.first { $0.screenID == id } ?? {
                let m = Mirror(store: store, screenID: id, askName: askName) { [weak self] in self?.reveal() }
                list.append(m)
                return m
            }()
            place(m, on: screen, edge: store.look.edge, shown: shown, autohide: store.look.autohide)
        }
    }

    private func place(_ m: Mirror, on screen: NSScreen, edge: DockEdge, shown: Bool, autohide: Bool) {
        m.host.layoutSubtreeIfNeeded()
        let size = m.host.fittingSize
        let s = screen.frame, gap: CGFloat = 6
        let frame: NSRect, strip: NSRect
        switch edge {
        case .bottom:
            frame = NSRect(x: s.midX - size.width / 2, y: s.minY + gap, width: size.width, height: size.height)
            strip = NSRect(x: frame.minX, y: s.minY, width: frame.width, height: 3)
        case .left:
            frame = NSRect(x: s.minX + gap, y: s.midY - size.height / 2, width: size.width, height: size.height)
            strip = NSRect(x: s.minX, y: frame.minY, width: 3, height: frame.height)
        case .right:
            frame = NSRect(x: s.maxX - size.width - gap, y: s.midY - size.height / 2, width: size.width, height: size.height)
            strip = NSRect(x: s.maxX - 3, y: frame.minY, width: 3, height: frame.height)
        }
        m.panel.setFrame(frame, display: true)
        if shown { m.panel.orderFrontRegardless() } else { m.panel.orderOut(nil) }
        if autohide && !shown {
            m.edge.setFrame(strip, display: false)
            m.edge.orderFrontRegardless()
        } else {
            m.edge.orderOut(nil)
        }
    }

    /// O mouse está sobre alguma das cópias (para a principal não sumir).
    func contains(_ p: NSPoint) -> Bool {
        list.contains { $0.panel.isVisible && $0.panel.frame.insetBy(dx: -4, dy: -4).contains(p) }
    }

    var count: Int { list.count }
}
