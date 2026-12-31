import AppKit
import UniformTypeIdentifiers

// MARK: Ícone próprio por app

/// Ícone próprio de um app, como no Windows: letras numa cor ou uma imagem sua.
/// Fica em Application Support/Oficina/icones-proprios/<id>.png e vale em todas as estações.
@MainActor
enum DockCustomIcons {
    static let palette: [(String, String)] = [
        ("#0a84ff", "#0050c8"), ("#30d158", "#1b8a39"), ("#ff9f0a", "#c76a00"), ("#ff375f", "#b8173c"),
        ("#bf5af2", "#7a2db8"), ("#64d2ff", "#1d8fc7"), ("#ffd60a", "#c7a100"), ("#3a3a3c", "#1c1c1e"),
    ]

    static var dir: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Oficina/icones-proprios", isDirectory: true)
    }

    static func file(_ id: String) -> URL {
        dir.appendingPathComponent(String(id.map { $0.isLetter || $0.isNumber || $0 == "." || $0 == "-" ? $0 : "_" }) + ".png")
    }

    static func has(_ id: String) -> Bool { FileManager.default.fileExists(atPath: file(id).path) }

    static func icon(_ id: String) -> NSImage? { has(id) ? NSImage(contentsOf: file(id)) : nil }

    /// Uma imagem do disco, recortada no formato dos ícones do macOS.
    static func chooseImage(for id: String) -> Bool {
        NSApp.activate(ignoringOtherApps: true)
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.message = tr("Escolha uma imagem para o ícone")
        guard panel.runModal() == .OK, let url = panel.url, let image = NSImage(contentsOf: url) else { return false }
        return save(render { rect in
            NSBezierPath(roundedRect: rect, xRadius: rect.width * 0.225, yRadius: rect.width * 0.225).addClip()
            // Preenche o quadrado sem distorcer (corta as sobras, como "preencher").
            let s = image.size, k = max(rect.width / max(s.width, 1), rect.height / max(s.height, 1))
            let draw = NSRect(x: rect.midX - s.width * k / 2, y: rect.midY - s.height * k / 2, width: s.width * k, height: s.height * k)
            image.draw(in: draw, from: .zero, operation: .sourceOver, fraction: 1)
        }, id)
    }

    /// Uma ou duas letras numa cor da paleta, em degradê.
    static func letters(for id: String, name: String) -> Bool {
        NSApp.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.messageText = tr("Ícone com letras")
        alert.addButton(withTitle: tr("Salvar"))
        alert.addButton(withTitle: tr("Cancelar"))
        let box = NSView(frame: NSRect(x: 0, y: 0, width: 240, height: 58))
        let field = NSTextField(frame: NSRect(x: 0, y: 32, width: 240, height: 24))
        field.stringValue = String(name.filter { $0.isLetter || $0.isNumber }.prefix(2))
        field.placeholderString = tr("Até 2 letras")
        let colors = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 240, height: 26))
        for (i, c) in palette.enumerated() {
            colors.addItem(withTitle: tr("Cor %@", "\(i + 1)"))
            colors.lastItem?.image = swatch(c.0)
        }
        box.addSubview(field)
        box.addSubview(colors)
        alert.accessoryView = box
        alert.window.initialFirstResponder = field
        guard alert.runModal() == .alertFirstButtonReturn else { return false }
        let text = String(field.stringValue.trimmingCharacters(in: .whitespaces).prefix(2)).uppercased()
        guard !text.isEmpty else { return false }
        let (top, bottom) = palette[max(0, colors.indexOfSelectedItem)]
        return save(render { rect in
            let path = NSBezierPath(roundedRect: rect, xRadius: rect.width * 0.225, yRadius: rect.width * 0.225)
            NSGradient(starting: NSColor(dockHex: top), ending: NSColor(dockHex: bottom))?.draw(in: path, angle: -90)
            let font = NSFont.systemFont(ofSize: rect.height * (text.count > 1 ? 0.42 : 0.55), weight: .bold)
            let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor.white]
            let size = (text as NSString).size(withAttributes: attrs)
            (text as NSString).draw(at: NSPoint(x: rect.midX - size.width / 2, y: rect.midY - size.height / 2), withAttributes: attrs)
        }, id)
    }

    static func reset(_ id: String) { try? FileManager.default.removeItem(at: file(id)) }

    /// Desenha num quadrado de 512 px, com a margem dos ícones do macOS.
    static func render(_ draw: (NSRect) -> Void) -> NSBitmapImageRep? {
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 512, pixelsHigh: 512, bitsPerSample: 8, samplesPerPixel: 4,
                                         hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let ctx = NSGraphicsContext(bitmapImageRep: rep) else { return nil }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = ctx
        draw(NSRect(x: 50, y: 50, width: 412, height: 412))
        NSGraphicsContext.restoreGraphicsState()
        return rep
    }

    private static func save(_ rep: NSBitmapImageRep?, _ id: String) -> Bool {
        guard let data = rep?.representation(using: .png, properties: [:]) else { return false }
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return (try? data.write(to: file(id), options: .atomic)) != nil
    }

    private static func swatch(_ hex: String) -> NSImage {
        NSImage(size: NSSize(width: 14, height: 14), flipped: false) { r in
            NSColor(dockHex: hex).setFill()
            NSBezierPath(ovalIn: r.insetBy(dx: 1, dy: 1)).fill()
            return true
        }
    }
}

extension NSColor {
    /// "#rrggbb" (sem validar além do tamanho; cor errada vira cinza).
    convenience init(dockHex hex: String) {
        let v = UInt32(hex.dropFirst(), radix: 16) ?? 0x808080
        self.init(srgbRed: CGFloat(v >> 16 & 0xff) / 255, green: CGFloat(v >> 8 & 0xff) / 255, blue: CGFloat(v & 0xff) / 255, alpha: 1)
    }
}
