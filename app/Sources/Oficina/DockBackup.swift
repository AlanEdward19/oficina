import AppKit
import UniformTypeIdentifiers

/// Cópias dos ambientes e dos widgets da Dock: uma ao abrir e outra ao sair
/// (só quando algo mudou), as 20 mais novas. Também exporta e importa para
/// levar tudo a outro Mac. Nada sai do computador sem você escolher.
@MainActor
enum DockBackup {
    static var home: URL { FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/Oficina") }
    static var folder: URL { home.appendingPathComponent("copias-dock") }
    private static let keep = 20

    /// Ambientes (dock.json) e os ajustes da Dock (chaves que começam com "dock").
    static func snapshot() -> Data? {
        let d = UserDefaults.standard
        let prefs = d.dictionaryRepresentation().filter { $0.key.hasPrefix("dock") && PropertyListSerialization.propertyList($0.value, isValidFor: .binary) }
        var bundle: [String: Any] = ["formato": 1, "prefs": prefs]
        if let dock = try? Data(contentsOf: home.appendingPathComponent("dock.json")) { bundle["dock"] = dock }
        return try? PropertyListSerialization.data(fromPropertyList: bundle, format: .xml, options: 0)
    }

    /// Guarda uma cópia se for diferente da última.
    static func save() {
        guard let data = snapshot() else { return }
        let fm = FileManager.default
        try? fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let list = all()
        if let last = list.first, (try? Data(contentsOf: last)) == data { return }
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd'_'HH-mm-ss"
        try? data.write(to: folder.appendingPathComponent("dock-\(f.string(from: Date())).plist"), options: .atomic)
        cached = nil
        for old in all().dropFirst(keep) { try? fm.removeItem(at: old) }
        cached = nil
    }

    /// A lista fica guardada: o menu da Dock pede a cada desenho.
    private static var cached: [URL]?

    /// As cópias, da mais nova para a mais velha.
    static func all() -> [URL] {
        if let cached { return cached }
        let items = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        let list = items.filter { $0.lastPathComponent.hasPrefix("dock-") && $0.pathExtension == "plist" }.sorted { $0.lastPathComponent > $1.lastPathComponent }
        cached = list
        return list
    }

    static func title(_ url: URL) -> String {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd'_'HH-mm-ss"
        let name = url.deletingPathExtension().lastPathComponent.replacingOccurrences(of: "dock-", with: "")
        guard let date = f.date(from: name) else { return name }
        let out = DateFormatter()
        out.dateStyle = .medium
        out.timeStyle = .short
        return out.string(from: date)
    }

    /// Lê uma cópia ou um arquivo exportado e confere o formato.
    static func read(_ data: Data) -> (dock: Data?, prefs: [String: Any])? {
        guard let p = try? PropertyListSerialization.propertyList(from: data, options: [], format: nil) as? [String: Any],
              p["formato"] as? Int == 1, let prefs = p["prefs"] as? [String: Any] else { return nil }
        let dock = p["dock"] as? Data
        // O dock.json precisa ser um JSON com ambientes.
        if let dock, (try? JSONSerialization.jsonObject(with: dock) as? [String: Any])?["environments"] == nil { return nil }
        return (dock, prefs.filter { $0.key.hasPrefix("dock") })
    }

    /// Aplica e reabre a Oficina (os ajustes são lidos ao abrir). Antes guarda
    /// o estado atual, para poder voltar.
    static func apply(_ data: Data) -> Bool {
        guard let b = read(data) else { return false }
        save()
        if let dock = b.dock { try? dock.write(to: home.appendingPathComponent("dock.json"), options: .atomic) }
        let d = UserDefaults.standard
        for key in d.dictionaryRepresentation().keys where key.hasPrefix("dock") && b.prefs[key] == nil { d.removeObject(forKey: key) }
        for (k, v) in b.prefs { d.set(v, forKey: k) }
        d.synchronize()
        relaunch()
        return true
    }

    static func relaunch() {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/sh")
        p.arguments = ["-c", "sleep 1; /usr/bin/open -n \"$0\"", Bundle.main.bundlePath]
        try? p.run()
        NSApp.terminate(nil)
    }

    static func restore(_ url: URL) {
        guard confirm(tr("Voltar a Dock para a cópia de %@?", title(url))), let data = try? Data(contentsOf: url) else { return }
        if !apply(data) { alert(tr("Esta cópia não pôde ser lida.")) }
    }

    static func export() {
        guard let data = snapshot() else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "Oficina-Dock.plist"
        panel.allowedContentTypes = [.propertyList]
        NSApp.activate(ignoringOtherApps: true)
        guard panel.runModal() == .OK, let url = panel.url else { return }
        try? data.write(to: url, options: .atomic)
    }

    static func importFile() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.propertyList]
        panel.allowsMultipleSelection = false
        NSApp.activate(ignoringOtherApps: true)
        guard panel.runModal() == .OK, let url = panel.url, let data = try? Data(contentsOf: url, options: .mappedIfSafe), data.count < 20_000_000 else { return }
        guard read(data) != nil else { alert(tr("Este arquivo não é uma Dock exportada pela Oficina.")); return }
        guard confirm(tr("Trocar os ambientes e widgets desta Dock pelos do arquivo? A atual fica guardada nas cópias.")) else { return }
        _ = apply(data)
    }

    private static func confirm(_ text: String) -> Bool {
        let a = NSAlert()
        a.messageText = text
        a.addButton(withTitle: tr("Trocar"))
        a.addButton(withTitle: tr("Cancelar"))
        NSApp.activate(ignoringOtherApps: true)
        return a.runModal() == .alertFirstButtonReturn
    }

    private static func alert(_ text: String) {
        let a = NSAlert()
        a.messageText = text
        NSApp.activate(ignoringOtherApps: true)
        a.runModal()
    }

    /// Teste sem tocar nos ajustes de verdade: o formato vai e volta.
    static func selfTest() -> [(String, Bool)] {
        let dock = Data(#"{"environments":[{"id":"a","name":"Teste","symbol":"star","apps":[]}],"active":0}"#.utf8)
        let prefs: [String: Any] = ["dockTheme": "neon", "outra": 1]
        let bundle: [String: Any] = ["formato": 1, "prefs": prefs, "dock": dock]
        let data = try! PropertyListSerialization.data(fromPropertyList: bundle, format: .xml, options: 0)
        let back = read(data)
        let empty: [String: Any] = [:]
        let strange: [String: Any] = ["formato": 1, "prefs": empty, "dock": Data("{}".utf8)]
        let bad = try! PropertyListSerialization.data(fromPropertyList: strange, format: .xml, options: 0)
        return [
            ("cópia lida", back?.dock == dock),
            ("só chaves da Dock", back?.prefs.keys.sorted() == ["dockTheme"]),
            ("arquivo estranho recusado", read(bad) == nil && read(Data("x".utf8)) == nil),
        ]
    }
}
