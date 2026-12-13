import AppKit
import ScreenCaptureKit
import SwiftUI

// Prévia das janelas na Dock do Mac: o mouse para em cima de um app aberto e
// aparecem miniaturas das janelas dele. Precisa da permissão de Gravação de
// Tela; as imagens são tiradas na hora, ficam só na memória e somem quando a
// prévia fecha. Nada é guardado nem enviado.

struct DockPeekWindow: Identifiable {
    let id: CGWindowID
    let title: String
    let image: CGImage
    let pid: pid_t
}

@MainActor
final class DockPeek {
    var allowed: () -> Bool = { false }
    private var panel: NSPanel?
    private var current: String?
    private var pending: Timer?
    private var hideTimer: Timer?
    private var task: Task<Void, Never>?
    private var overPanel = false

    /// Pede a permissão de Gravação de Tela (o macOS mostra o aviso uma vez).
    static func ask() {
        if !CGPreflightScreenCaptureAccess() { CGRequestScreenCaptureAccess() }
    }

    /// O mouse está sobre `id` (nil: sobre nenhum app). `anchor` é o ícone na tela.
    func hover(_ id: String?, running: Bool, anchor: NSRect, edge: DockEdge) {
        guard id != current else { return }
        current = id
        pending?.invalidate()
        guard let id, running, allowed(), CGPreflightScreenCaptureAccess() else {
            hideSoon()
            return
        }
        hideTimer?.invalidate()
        // Mostra logo se já há uma prévia aberta (passando de um app ao outro).
        let delay = panel?.isVisible == true ? 0.05 : 0.5
        let t = Timer(timeInterval: delay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.load(id, anchor: anchor, edge: edge) }
        }
        RunLoop.main.add(t, forMode: .common)
        pending = t
    }

    func hide() {
        pending?.invalidate()
        hideTimer?.invalidate()
        task?.cancel()
        current = nil
        panel?.orderOut(nil)
        panel?.contentView = nil
    }

    private func hideSoon() {
        hideTimer?.invalidate()
        let t = Timer(timeInterval: 0.35, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, !self.overPanel else { return }
                self.hide()
            }
        }
        RunLoop.main.add(t, forMode: .common)
        hideTimer = t
    }

    private func load(_ id: String, anchor: NSRect, edge: DockEdge) {
        task?.cancel()
        task = Task { [weak self] in
            let shots = await Self.capture(id)
            guard let self, !Task.isCancelled, self.current == id else { return }
            if shots.isEmpty { self.hide(); return }
            self.show(shots, anchor: anchor, edge: edge)
        }
    }

    /// Miniaturas das janelas comuns do app que estão na tela (até 4).
    nonisolated private static func capture(_ id: String) async -> [DockPeekWindow] {
        guard let content = try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true) else { return [] }
        let windows = content.windows
            .filter { $0.owningApplication?.bundleIdentifier == id && $0.windowLayer == 0 && $0.frame.width > 80 && $0.frame.height > 60 }
            .prefix(4)
        var out: [DockPeekWindow] = []
        for w in windows {
            let config = SCStreamConfiguration()
            let scale = min(1, 440 / max(w.frame.width, w.frame.height))
            config.width = max(1, Int(w.frame.width * scale))
            config.height = max(1, Int(w.frame.height * scale))
            config.showsCursor = false
            guard let image = try? await SCScreenshotManager.captureImage(contentFilter: SCContentFilter(desktopIndependentWindow: w), configuration: config) else { continue }
            out.append(DockPeekWindow(id: w.windowID, title: w.title ?? "", image: image, pid: w.owningApplication?.processID ?? 0))
        }
        return out
    }

    private func show(_ shots: [DockPeekWindow], anchor: NSRect, edge: DockEdge) {
        let p = panel ?? makePanel()
        let view = DockPeekView(windows: shots, pick: { [weak self] w in
            self?.hide()
            Self.raise(w)
        }, hovering: { [weak self] inside in
            self?.overPanel = inside
            if !inside, self?.current == nil { self?.hideSoon() }
        })
        let host = NSHostingView(rootView: view)
        p.contentView = host
        let size = host.fittingSize
        let screen = NSScreen.screens.first { $0.frame.intersects(anchor) }?.visibleFrame ?? NSScreen.main?.frame ?? .zero
        var origin: NSPoint
        switch edge {
        // Acima do nome do app, que a Dock mostra logo em cima do ícone.
        case .bottom: origin = NSPoint(x: anchor.midX - size.width / 2, y: anchor.maxY + 40)
        case .left: origin = NSPoint(x: anchor.maxX + 14, y: anchor.midY - size.height / 2)
        case .right: origin = NSPoint(x: anchor.minX - 14 - size.width, y: anchor.midY - size.height / 2)
        }
        origin.x = min(max(origin.x, screen.minX + 6), screen.maxX - size.width - 6)
        origin.y = min(max(origin.y, screen.minY + 6), screen.maxY - size.height - 6)
        p.setFrame(NSRect(origin: origin, size: size), display: true)
        p.orderFrontRegardless()
    }

    private func makePanel() -> NSPanel {
        let p = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = true
        p.level = .popUpMenu
        p.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenAuxiliary]
        panel = p
        return p
    }

    /// Traz a janela escolhida para a frente: pela Acessibilidade, se a
    /// Oficina tiver a permissão; senão, só o app.
    private static func raise(_ w: DockPeekWindow) {
        let app = NSRunningApplication(processIdentifier: w.pid)
        if AXIsProcessTrusted() {
            let element = AXUIElementCreateApplication(w.pid)
            var value: CFTypeRef?
            if AXUIElementCopyAttributeValue(element, kAXWindowsAttribute as CFString, &value) == .success, let list = value as? [AXUIElement] {
                let match = list.first { win in
                    var t: CFTypeRef?
                    return AXUIElementCopyAttributeValue(win, kAXTitleAttribute as CFString, &t) == .success && (t as? String) == w.title
                }
                if let match { AXUIElementPerformAction(match, kAXRaiseAction as CFString) }
            }
        }
        app?.unhide()
        app?.activate()
    }
}

struct DockPeekView: View {
    let windows: [DockPeekWindow]
    let pick: (DockPeekWindow) -> Void
    let hovering: (Bool) -> Void
    @State private var over: CGWindowID?

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            ForEach(windows) { w in
                Button { pick(w) } label: {
                    VStack(spacing: 6) {
                        Image(decorative: w.image, scale: 2)
                            .resizable()
                            .aspectRatio(contentMode: .fit)
                            .frame(maxWidth: 200, maxHeight: 130)
                            .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                            .shadow(color: .black.opacity(0.3), radius: 3, y: 1)
                        Text(w.title.isEmpty ? tr("Janela") : w.title)
                            .font(.system(size: 11, weight: .medium))
                            .lineLimit(1)
                            .frame(maxWidth: 200)
                    }
                    .padding(8)
                    .background(over == w.id ? Color.white.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
                .buttonStyle(.plain)
                .onHover { over = $0 ? w.id : (over == w.id ? nil : over) }
            }
        }
        .padding(10)
        .background(Color(red: 0.13, green: 0.13, blue: 0.15).opacity(0.96), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(.white.opacity(0.12)))
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .onHover(perform: hovering)
    }
}
