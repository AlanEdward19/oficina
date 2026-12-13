import AppKit
import Combine
import SwiftUI

/// Bandeja que aparece no canto de baixo à esquerda quando você arrasta
/// arquivos (de qualquer app). Soltou ali, eles vão para a Prateleira.
/// Só escuta o arrastar do mouse; parado, nada roda.
@MainActor
final class DockDropZone {
    private let prefs: DockPrefs
    private let active: () -> Bool
    private var monitors: [Any] = []
    private var panel: NSPanel?
    private let model = DropModel()
    private var dragCount = NSPasteboard(name: .drag).changeCount
    private var hideTimer: Timer?
    private var bag = Set<AnyCancellable>()

    init(prefs: DockPrefs, active: @escaping () -> Bool) {
        self.prefs = prefs
        self.active = active
        prefs.$dropZone.sink { [weak self] on in
            MainActor.assumeIsolated { self?.listen(on) }
        }.store(in: &bag)
    }

    private func listen(_ on: Bool) {
        if on, monitors.isEmpty {
            if let m = NSEvent.addGlobalMonitorForEvents(matching: .leftMouseDragged, handler: { [weak self] _ in
                MainActor.assumeIsolated { self?.dragged() }
            }) { monitors.append(m) }
            if let m = NSEvent.addGlobalMonitorForEvents(matching: .leftMouseUp, handler: { [weak self] _ in
                MainActor.assumeIsolated { self?.released() }
            }) { monitors.append(m) }
        } else if !on {
            for m in monitors { NSEvent.removeMonitor(m) }
            monitors = []
            panel?.orderOut(nil)
        }
    }

    /// Um arrastar novo com arquivos abre a bandeja (uma vez por arrastar).
    private func dragged() {
        let pb = NSPasteboard(name: .drag)
        guard pb.changeCount != dragCount else { return }
        dragCount = pb.changeCount
        guard active(), pb.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) else { return }
        show()
    }

    private func released() {
        guard panel?.isVisible == true else { return }
        // Dá tempo de a soltura chegar e mostrar "Guardado".
        hideTimer?.invalidate()
        let t = Timer(timeInterval: model.saved > 0 ? 1.2 : 0.3, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.panel?.orderOut(nil) }
        }
        RunLoop.main.add(t, forMode: .common)
        hideTimer = t
    }

    private func show() {
        hideTimer?.invalidate()
        model.saved = 0
        model.targeted = false
        let p = panel ?? makePanel()
        panel = p
        let screen = NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? NSScreen.main ?? NSScreen.screens[0]
        let v = screen.visibleFrame
        p.setFrame(NSRect(x: v.minX + 20, y: v.minY + 20, width: 230, height: 150), display: true)
        p.orderFrontRegardless()
    }

    private func makePanel() -> NSPanel {
        let p = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = true
        p.level = .floating
        p.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenAuxiliary]
        let prefs = self.prefs
        let model = self.model
        p.contentView = NSHostingView(rootView: DropTray(model: model) { urls in
            let paths = urls.map(\.path).filter { !prefs.shelf.contains($0) }
            prefs.shelf = Array((prefs.shelf + paths).suffix(30))
            if !prefs.widgets.contains(.prateleira), !prefs.stacks.joined().contains(.prateleira) {
                prefs.widgets.insert(.prateleira, at: max(0, prefs.widgets.count - 1))
            }
            model.saved = urls.count
        })
        return p
    }
}

@MainActor
final class DropModel: ObservableObject {
    @Published var targeted = false
    @Published var saved = 0
}

private struct DropTray: View {
    @ObservedObject var model: DropModel
    let drop: @MainActor ([URL]) -> Void

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 22, style: .continuous)
        VStack(spacing: 8) {
            Image(systemName: model.saved > 0 ? "checkmark.circle.fill" : "tray.and.arrow.down.fill")
                .font(.system(size: 34, weight: .medium))
                .foregroundStyle(model.saved > 0 ? Color.green : model.targeted ? Color.accentColor : Color.primary.opacity(0.75))
            Text(model.saved > 0 ? tr("Guardado na Prateleira") : tr("Solte para guardar"))
                .font(.system(size: 13, weight: .semibold))
            if model.saved == 0 {
                Text(tr("Vai para a Prateleira da Dock")).font(.system(size: 11)).foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.ultraThinMaterial, in: shape)
        .overlay(shape.strokeBorder(model.targeted ? Color.accentColor : Color.primary.opacity(0.15), style: StrokeStyle(lineWidth: model.targeted ? 2 : 1, dash: model.targeted ? [] : [6, 4])))
        .scaleEffect(model.targeted ? 1.04 : 1)
        .animation(.spring(response: 0.25, dampingFraction: 0.75), value: model.targeted)
        .padding(6)
        .onDrop(of: [.fileURL], isTargeted: $model.targeted) { providers in
            let group = DispatchGroup()
            let box = DropURLs()
            for p in providers {
                group.enter()
                _ = p.loadObject(ofClass: URL.self) { url, _ in
                    if let url, url.isFileURL { box.add(url) }
                    group.leave()
                }
            }
            group.notify(queue: .main) { MainActor.assumeIsolated { drop(box.urls) } }
            return true
        }
    }
}

private final class DropURLs: @unchecked Sendable {
    private let lock = NSLock()
    private var list: [URL] = []
    var urls: [URL] { lock.lock(); defer { lock.unlock() }; return list }
    func add(_ u: URL) { lock.lock(); list.append(u); lock.unlock() }
}
