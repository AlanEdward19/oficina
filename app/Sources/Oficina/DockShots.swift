import AppKit
import ImageIO
import SwiftUI

// MARK: Capturas de tela recentes

/// As últimas capturas de tela, num painel perto do mouse: clique abre,
/// arrastar leva o arquivo para outro app. Só lê a pasta das capturas.
@MainActor
final class DockShotsPanel: NSObject, NSWindowDelegate {
    static let shared = DockShotsPanel()
    private var panel: NSPanel?

    /// A pasta onde o macOS guarda as capturas (Captura de Tela › Opções), ou a Mesa.
    static var folder: URL {
        if let p = UserDefaults(suiteName: "com.apple.screencapture")?.string(forKey: "location"), !p.isEmpty {
            return URL(fileURLWithPath: (p as NSString).expandingTildeInPath, isDirectory: true)
        }
        return FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Desktop", isDirectory: true)
    }

    /// As mais novas primeiro. O macOS marca cada captura com um atributo; sem ele, vale o nome.
    static func latest(_ n: Int = 9) -> [URL] {
        let keys: [URLResourceKey] = [.creationDateKey, .isRegularFileKey]
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles])) ?? []
        let shots = files.filter { url in
            guard ["png", "jpg", "jpeg", "heic", "tiff"].contains(url.pathExtension.lowercased()) else { return false }
            let marked = getxattr(url.path, "com.apple.metadata:kMDItemIsScreenCapture", nil, 0, 0, 0) >= 0
            let name = url.lastPathComponent.lowercased()
            return marked || ["screenshot", "captura de tela", "bildschirmfoto", "capture d", "captura de pantalla", "schermata"].contains { name.hasPrefix($0) }
        }
        let date = { (u: URL) in (try? u.resourceValues(forKeys: [.creationDateKey]).creationDate) ?? .distantPast }
        return Array(shots.sorted { date($0) > date($1) }.prefix(n))
    }

    func show() {
        if let panel, panel.isVisible { panel.close(); return }
        let p = KeyPanel(contentRect: NSRect(x: 0, y: 0, width: 330, height: 300), styleMask: [.titled, .closable, .fullSizeContentView, .nonactivatingPanel], backing: .buffered, defer: false)
        p.titlebarAppearsTransparent = true
        p.titleVisibility = .hidden
        p.isMovableByWindowBackground = true
        p.level = .popUpMenu
        p.isReleasedWhenClosed = false
        p.hidesOnDeactivate = false
        p.delegate = self
        p.contentView = NSHostingView(rootView: DockShotsView(shots: Self.latest()) { [weak p] in p?.close() })
        p.setContentSize(p.contentView?.fittingSize ?? NSSize(width: 330, height: 300))
        let m = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { $0.frame.contains(m) }?.visibleFrame ?? .zero
        var origin = NSPoint(x: m.x - p.frame.width / 2, y: m.y + 24)
        origin.x = min(max(origin.x, screen.minX + 8), screen.maxX - p.frame.width - 8)
        origin.y = min(origin.y, screen.maxY - p.frame.height - 8)
        p.setFrameOrigin(origin)
        p.makeKeyAndOrderFront(nil)
        panel = p
    }

    func windowDidResignKey(_ notification: Notification) {
        // Arrastando uma captura para fora, o painel espera o arrasto acabar.
        if NSEvent.pressedMouseButtons != 0 { return }
        panel?.close()
    }

    private final class KeyPanel: NSPanel {
        override var canBecomeKey: Bool { true }
    }
}

struct DockShotsView: View {
    let shots: [URL]
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(tr("Capturas de tela")).font(.headline)
            if shots.isEmpty {
                Text(tr("Nenhuma captura ainda. ⇧⌘4 tira uma.")).foregroundStyle(.secondary).font(.callout)
            } else {
                Text(tr("Arraste para outro app; clique abre.")).foregroundStyle(.secondary).font(.caption)
                LazyVGrid(columns: Array(repeating: GridItem(.fixed(96), spacing: 8), count: 3), spacing: 8) {
                    ForEach(shots, id: \.self) { url in
                        DockShotThumb(url: url)
                            .onTapGesture { NSWorkspace.shared.open(url); close() }
                            .onDrag { NSItemProvider(contentsOf: url) ?? NSItemProvider() }
                            .help(url.lastPathComponent)
                    }
                }
            }
            HStack {
                Button(tr("Abrir a pasta")) { NSWorkspace.shared.open(DockShotsPanel.folder); close() }
                Spacer()
                Button(tr("Nova captura")) {
                    close()
                    NSWorkspace.shared.open(URL(fileURLWithPath: "/System/Applications/Utilities/Screenshot.app"))
                }
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(16)
        .padding(.top, 8)
        .frame(width: 330)
    }
}

/// Miniatura pequena, lida uma vez e reduzida (não guarda a imagem inteira).
struct DockShotThumb: View {
    let url: URL
    @State private var image: NSImage?

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 6).fill(Color.gray.opacity(0.15))
            if let image { Image(nsImage: image).resizable().scaledToFill() }
        }
        .frame(width: 96, height: 64)
        .clipShape(RoundedRectangle(cornerRadius: 6))
        .task {
            let path = url.path
            image = await Task.detached(priority: .utility) { () -> NSImage? in
                guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
                      let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 220] as CFDictionary) else { return nil }
                return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
            }.value
        }
    }
}
