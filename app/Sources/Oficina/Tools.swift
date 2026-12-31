import AppKit
import ApplicationServices
import Carbon.HIToolbox
import IOKit
import IOKit.ps
import IOKit.pwr_mgt
import SwiftUI
import UniformTypeIdentifiers
import Vision

// Utilitários do dia a dia. Nada aqui roda em ciclo sem pedido: cada recurso
// só existe depois de ligado, e o monitor só mede com a janela aberta.

struct ClipEntry: Codable, Identifiable, Equatable {
    var id = UUID()
    /// O texto copiado; em arquivos, um caminho por linha; em imagem, o tamanho.
    var text: String
    var pinned = false
    var date = Date()
    /// App de onde veio a cópia.
    var app: String?
    /// Vazio para texto, "files" ou "image".
    var kind: String?
}

/// Ícones de app e miniaturas do histórico, lidos uma vez só.
@MainActor private var clipImages: [String: NSImage] = [:]

@MainActor func appIcon(_ bundle: String?) -> NSImage? {
    guard let bundle else { return nil }
    if let i = clipImages[bundle] { return i }
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundle) else { return nil }
    let i = NSWorkspace.shared.icon(forFile: url.path)
    clipImages[bundle] = i
    return i
}

enum Snap: UInt32, CaseIterable {
    case left = 2, right, top, bottom, full

    var key: Int {
        switch self {
        case .left: return kVK_LeftArrow
        case .right: return kVK_RightArrow
        case .top: return kVK_UpArrow
        case .bottom: return kVK_DownArrow
        case .full: return kVK_Return
        }
    }
}

private let tracking = ["utm_source", "utm_medium", "utm_campaign", "utm_term", "utm_content", "utm_id", "fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid", "igshid", "si", "ref_src", "yclid", "_hsenc", "_hsmi"]

/// Tira do link só os parâmetros de rastreamento.
func cleanedURL(_ text: String) -> String? {
    guard var parts = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)), parts.scheme?.hasPrefix("http") == true, let items = parts.queryItems else { return nil }
    let kept = items.filter { !tracking.contains($0.name.lowercased()) }
    guard kept.count != items.count else { return nil }
    parts.queryItems = kept.isEmpty ? nil : kept
    return parts.string
}

/// Formatos que o conta-gotas sabe copiar.
enum ColorFormat: String, CaseIterable {
    case hex = "HEX", rgb = "RGB", hsl = "HSL", swiftUI = "SwiftUI", nsColor = "NSColor", css = "CSS"
}

/// A cor em sRGB (0 a 1) escrita no formato pedido.
func colorText(_ red: Double, _ green: Double, _ blue: Double, _ format: ColorFormat) -> String {
    let (r, g, b) = (min(max(red, 0), 1), min(max(green, 0), 1), min(max(blue, 0), 1))
    let (R, G, B) = (Int((r * 255).rounded()), Int((g * 255).rounded()), Int((b * 255).rounded()))
    switch format {
    case .hex: return String(format: "#%02X%02X%02X", R, G, B)
    case .rgb: return "rgb(\(R), \(G), \(B))"
    case .css: return String(format: "--cor: #%02X%02X%02X;", R, G, B)
    case .swiftUI: return String(format: "Color(red: %.3f, green: %.3f, blue: %.3f)", r, g, b)
    case .nsColor: return String(format: "NSColor(srgbRed: %.3f, green: %.3f, blue: %.3f, alpha: 1)", r, g, b)
    case .hsl:
        let hi = max(r, g, b), lo = min(r, g, b), d = hi - lo
        let l = (hi + lo) / 2
        let s = d == 0 ? 0 : d / (1 - abs(2 * l - 1))
        var h = 0.0
        if d > 0 {
            if hi == r { h = 60 * ((g - b) / d).truncatingRemainder(dividingBy: 6) } else if hi == g { h = 60 * ((b - r) / d + 2) } else { h = 60 * ((r - g) / d + 4) }
        }
        if h < 0 { h += 360 }
        return "hsl(\(Int(h.rounded()) % 360), \(Int((s * 100).rounded()))%, \(Int((l * 100).rounded()))%)"
    }
}

/// Autoteste das contas puras daqui, rodado no CI com `--testar-ferramentas`.
@MainActor
func toolsSelfTest() -> Bool {
    let cases: [(String, String)] = [
        (colorText(1, 0.5, 0, .hex), "#FF8000"),
        (colorText(1, 0.5, 0, .rgb), "rgb(255, 128, 0)"),
        (colorText(1, 0.5, 0, .css), "--cor: #FF8000;"),
        (colorText(1, 0.5, 0, .hsl), "hsl(30, 100%, 50%)"),
        (colorText(1, 0.5, 0, .swiftUI), "Color(red: 1.000, green: 0.500, blue: 0.000)"),
        (colorText(1, 0.5, 0, .nsColor), "NSColor(srgbRed: 1.000, green: 0.500, blue: 0.000, alpha: 1)"),
        (colorText(0.2, 0.6, 0.8, .hsl), "hsl(200, 60%, 50%)"),
        (colorText(0.5, 0.5, 0.5, .hsl), "hsl(0, 0%, 50%)"),
        (colorText(1.02, -0.01, 1, .hex), "#FF00FF"),
        (cleanedURL("https://exemplo.com/a?utm_source=x&id=7&fbclid=y") ?? "nil", "https://exemplo.com/a?id=7"),
        (cleanedURL("https://exemplo.com/a?id=7") ?? "nil", "nil"),
        (parseHungry(" %CPU COMM\n 87.5 Google Chrome He\n 12,0 WindowServer\n  0.4 ps\n  0.1 launchd\n").map { "\($0.name)=\($0.cpu)" }.joined(separator: ";"),
         "Google Chrome He=87.5;WindowServer=12.0;launchd=0.1"),
        (dockWatchText(754.5), "12:34,5"),
        (dockWatchText(3723), "1:02:03"),
        (DockContrib.parse(Data(#"{"data":{"viewer":{"contributionsCollection":{"contributionCalendar":{"totalContributions":7,"weeks":[{"contributionDays":[{"contributionCount":0},{"contributionCount":3}]},{"contributionDays":[{"contributionCount":4}]}]}}}}}"#.utf8)).map { "\($0.total) \($0.days) \($0.streak)" } ?? "nil", "7 [0, 3, 4] 2"),
        (dockTokens(2_340_000), "2,3 M"),
        (dockUSD(1.84), "$1,84"),
        // Ícone próprio: nome de arquivo seguro e desenho de 512 px.
        (DockCustomIcons.file("com.ex/a b").lastPathComponent, "com.ex_a_b.png"),
        ("\(DockCustomIcons.render { NSColor.red.setFill(); $0.fill() }.map { "\($0.pixelsWide)x\($0.pixelsHigh)" } ?? "nil")", "512x512"),
        // Mesa na frente: conta só as Mesas comuns do monitor dela (tela cheia não conta).
        ("\(DockSpaces.number(active: 9, displays: [["Spaces": [["ManagedSpaceID": 3, "type": 0]]], ["Spaces": [["ManagedSpaceID": 7, "type": 0], ["ManagedSpaceID": 8, "type": 4], ["ManagedSpaceID": 9, "type": 0]]]]).map(String.init) ?? "nil") \(DockSpaces.number(active: 5, displays: []).map(String.init) ?? "nil")", "2 nil"),
        // No runner há uma Mesa só, e o serviço do Mission Control responde.
        ("\(DockSpaces.current().map(String.init) ?? "nil") \(DockSpaces.count())", "1 1"),
        // "Só os apps desta Mesa": o TextEdit aberto no runner tem janela na Mesa da frente.
        ("\(DockStore.appsOnThisSpace().contains("com.apple.TextEdit"))", "true"),
        // Economia de bateria: ligada por padrão; o runner é um Mac na tomada, nada para.
        ("\(DockPower.wanted) \(DockPower.onBattery()) \(DockPower.shared.saving)", "true false false"),
        // Treze bichos, quatro pelagens cada, todos dentro do quadro e com olhos e pernas.
        ("\(dockPetTable.count) \(dockPetTable.allSatisfy { $0.coats.count == 4 && $0.coats.allSatisfy { $0.count == 3 } })", "13 true"),
        ("\(dockPetTable.allSatisfy { sp in sp.shapes.allSatisfy { $0.bounds.minX >= -2 && $0.bounds.maxX <= 32 && $0.bounds.minY >= 0 && $0.bounds.maxY <= 25 } && sp.shapes.contains { $0.tag == "eye" } && sp.shapes.contains { $0.tag == "1" } })", "true"),
    ]
    var ok = true
    for (got, want) in cases {
        print(got == want ? "ok      \(got)" : "FALHOU  \(got) (esperado \(want))")
        ok = ok && got == want
    }
    for (name, passed) in DockBackup.selfTest() + ClipVault.selfTest() {
        print(passed ? "ok      \(name)" : "FALHOU  \(name)")
        ok = ok && passed
    }
    return ok
}

private let supportDir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/Oficina")

@MainActor
final class Tools: ObservableObject {
    private let defaults = UserDefaults.standard
    @Published var tab = "sistema"
    @Published var toast: String?

    // MARK: Manter acordado

    @Published private(set) var awakeUntil: Date?
    @Published private(set) var awake = false
    @Published var awakeChoice = 0
    private var assertion: IOPMAssertionID = 0
    private var awakeTimer: Timer?

    /// Quando parar sozinho: "" (só pelo tempo), "tomada" ou "app:<identificador>".
    @Published var awakeRule = UserDefaults.standard.string(forKey: "awakeRule") ?? "" {
        didSet {
            defaults.set(awakeRule, forKey: "awakeRule")
            watchAwakeRule()
        }
    }
    private var ruleTimer: Timer?
    private var ruleObserver: NSObjectProtocol?

    static func onPower() -> Bool {
        guard let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let type = IOPSGetProvidingPowerSourceType(blob)?.takeUnretainedValue() else { return true }
        return (type as String) == kIOPMACPowerKey
    }

    /// Confere a condição só enquanto a Mac está sendo mantida acordada.
    private func watchAwakeRule() {
        ruleTimer?.invalidate()
        ruleTimer = nil
        if let o = ruleObserver { NSWorkspace.shared.notificationCenter.removeObserver(o) }
        ruleObserver = nil
        guard awake else { return }
        if awakeRule == "tomada" {
            guard Self.onPower() else { return endAwake("Saiu da tomada, deixei a Mac dormir") }
            let t = Timer(timeInterval: 30, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { if !Tools.onPower() { self?.endAwake("Saiu da tomada, deixei a Mac dormir") } }
            }
            t.tolerance = 10
            RunLoop.main.add(t, forMode: .common)
            ruleTimer = t
        } else if awakeRule.hasPrefix("app:") {
            let id = String(awakeRule.dropFirst(4))
            guard NSWorkspace.shared.runningApplications.contains(where: { $0.bundleIdentifier == id }) else { return endAwake("O app já fechou, deixei a Mac dormir") }
            ruleObserver = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didTerminateApplicationNotification, object: nil, queue: .main) { [weak self] note in
                let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
                guard app?.bundleIdentifier == id else { return }
                MainActor.assumeIsolated { self?.endAwake("O app fechou, deixei a Mac dormir") }
            }
        }
    }

    private func endAwake(_ why: String) {
        stopAwake()
        show(why)
    }

    func keepAwake(minutes: Int?) {
        stopAwake()
        guard IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleSystemSleep as CFString, IOPMAssertionLevel(kIOPMAssertionLevelOn), "Oficina: manter acordado" as CFString, &assertion) == kIOReturnSuccess else { return }
        awake = true
        if let minutes {
            awakeUntil = Date().addingTimeInterval(Double(minutes) * 60)
            awakeTimer = Timer.scheduledTimer(withTimeInterval: Double(minutes) * 60, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.stopAwake() } }
        }
        watchAwakeRule()
    }

    func stopAwake() {
        awakeTimer?.invalidate()
        awakeTimer = nil
        awakeUntil = nil
        if awake { IOPMAssertionRelease(assertion) }
        awake = false
        watchAwakeRule()
    }

    // MARK: Área de transferência

    @Published private(set) var clips: [ClipEntry] = []
    private var clipTimer: Timer?
    private var lastChange = 0
    private var clipFile: URL { supportDir.appendingPathComponent("clipboard.json") }
    private var clipImageDir: URL { supportDir.appendingPathComponent("copias") }
    private let maxImageBytes = 12_000_000

    func imageFile(_ e: ClipEntry) -> URL { clipImageDir.appendingPathComponent("\(e.id.uuidString).png") }

    func thumbnail(_ e: ClipEntry) -> NSImage? {
        let key = e.id.uuidString
        if let i = clipImages[key] { return i }
        guard let raw = try? Data(contentsOf: imageFile(e)), let png = ClipVault.open(raw, dir: supportDir), let i = NSImage(data: png) else { return nil }
        clipImages[key] = i
        return i
    }
    private let maxClips = 200
    private let maxClipChars = 16_000

    var clipboardOn: Bool {
        get { defaults.bool(forKey: "clipboardOn") }
        set {
            objectWillChange.send()
            defaults.set(newValue, forKey: "clipboardOn")
            applyClipboard()
        }
    }

    /// Tira os rastreadores de todo link copiado, sem precisar pedir.
    var cleanLinksOn: Bool {
        get { defaults.bool(forKey: "cleanLinksOn") }
        set {
            objectWillChange.send()
            defaults.set(newValue, forKey: "cleanLinksOn")
            applyClipboard()
        }
    }

    private func applyClipboard() {
        clipTimer?.invalidate()
        clipTimer = nil
        guard clipboardOn || cleanLinksOn else { return }
        if clipboardOn, clips.isEmpty, let raw = try? Data(contentsOf: clipFile), let data = ClipVault.open(raw, dir: supportDir), let saved = try? JSONDecoder().decode([ClipEntry].self, from: data) { clips = saved }
        lastChange = NSPasteboard.general.changeCount
        let t = Timer(timeInterval: 1, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.pollClipboard() } }
        t.tolerance = 0.5
        RunLoop.main.add(t, forMode: .common)
        clipTimer = t
    }

    private func pollClipboard() {
        let board = NSPasteboard.general
        guard board.changeCount != lastChange else { return }
        lastChange = board.changeCount
        let types = board.types?.map(\.rawValue) ?? []
        // Gerenciadores de senha marcam o que não deve ser guardado.
        if types.contains("org.nspasteboard.ConcealedType") || types.contains("org.nspasteboard.TransientType") { return }
        let app = NSWorkspace.shared.frontmostApplication?.bundleIdentifier
        if clipboardOn, types.contains(NSPasteboard.PasteboardType.fileURL.rawValue),
           let urls = board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL], !urls.isEmpty {
            remember(ClipEntry(text: urls.map(\.path).joined(separator: "\n"), app: app, kind: "files"))
            return
        }
        if clipboardOn, board.string(forType: .string) == nil, let png = Self.pngData(board), png.count <= maxImageBytes, let image = NSImage(data: png) {
            let e = ClipEntry(text: "\(Int(image.size.width))×\(Int(image.size.height))", app: app, kind: "image")
            try? FileManager.default.createDirectory(at: clipImageDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            guard let sealed = ClipVault.seal(png, dir: supportDir), (try? sealed.write(to: imageFile(e), options: .atomic)) != nil else { return }
            clips.insert(e, at: 0)
            trimClips()
            saveClips()
            return
        }
        guard var text = board.string(forType: .string), !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.count <= maxClipChars else { return }
        if cleanLinksOn, let clean = cleanedURL(text) {
            board.clearContents()
            board.setString(clean, forType: .string)
            lastChange = board.changeCount
            text = clean
            show("Tirei os rastreadores do link")
        }
        guard clipboardOn else { return }
        remember(ClipEntry(text: text, app: app))
    }

    /// Texto e arquivos repetidos sobem para o topo em vez de duplicar.
    private func remember(_ entry: ClipEntry) {
        if let i = clips.firstIndex(where: { $0.text == entry.text && $0.kind == entry.kind }) {
            var e = clips.remove(at: i)
            e.date = Date()
            e.app = entry.app ?? e.app
            clips.insert(e, at: 0)
        } else {
            clips.insert(entry, at: 0)
        }
        trimClips()
        saveClips()
    }

    nonisolated private static func pngData(_ board: NSPasteboard) -> Data? {
        if let d = board.data(forType: .png) { return d }
        guard let tiff = board.data(forType: .tiff), let rep = NSBitmapImageRep(data: tiff) else { return nil }
        return rep.representation(using: .png, properties: [:])
    }

    private func discard(_ e: ClipEntry) {
        guard e.kind == "image" else { return }
        try? FileManager.default.removeItem(at: imageFile(e))
        clipImages[e.id.uuidString] = nil
    }

    private func trimClips() {
        while clips.count > maxClips, let i = clips.lastIndex(where: { !$0.pinned }) { discard(clips.remove(at: i)) }
    }

    /// Devolve a cópia ao jeito em que veio: texto, arquivos ou imagem.
    func use(_ e: ClipEntry) {
        let board = NSPasteboard.general
        switch e.kind {
        case "files":
            board.clearContents()
            board.writeObjects(e.text.split(separator: "\n").map { URL(fileURLWithPath: String($0)) as NSURL })
            lastChange = board.changeCount
            show("Arquivos copiados")
        case "image":
            guard let raw = try? Data(contentsOf: imageFile(e)), let data = ClipVault.open(raw, dir: supportDir) else { return show("A imagem não está mais aqui") }
            board.clearContents()
            board.setData(data, forType: .png)
            lastChange = board.changeCount
            show("Imagem copiada")
        default:
            copy(e.text)
        }
    }

    private func saveClips() {
        // Cifrado no disco; sem a chave, nada é gravado em texto puro.
        guard let plain = try? JSONEncoder().encode(clips), let data = ClipVault.seal(plain, dir: supportDir) else { return }
        try? data.write(to: clipFile, options: .atomic)
        try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: clipFile.path)
    }

    func copy(_ text: String, say: String = "Copiado") {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        lastChange = NSPasteboard.general.changeCount
        show(say)
    }

    func togglePin(_ e: ClipEntry) {
        guard let i = clips.firstIndex(of: e) else { return }
        clips[i].pinned.toggle()
        saveClips()
    }

    func removeClip(_ e: ClipEntry) {
        discard(e)
        clips.removeAll { $0.id == e.id }
        saveClips()
    }

    func clearClips() {
        for e in clips where !e.pinned { discard(e) }
        clips.removeAll { !$0.pinned }
        saveClips()
    }

    /// Avisos também saem pela Faísca: o painel pode já ter fechado.
    var onToast: (String) -> Void = { _ in }

    func show(_ text: String) {
        onToast(text)
        toast = text
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.2) { [weak self] in
            if self?.toast == text { self?.toast = nil }
        }
    }

    // MARK: Janelas

    private var snapKeys: [EventHotKeyRef] = []

    var snapOn: Bool {
        get { defaults.bool(forKey: "snapOn") }
        set {
            objectWillChange.send()
            defaults.set(newValue, forKey: "snapOn")
            applySnap()
        }
    }

    private func applySnap() {
        snapKeys.forEach { UnregisterEventHotKey($0) }
        snapKeys = []
        guard snapOn else { return }
        let options = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(options)
        for s in Snap.allCases {
            var ref: EventHotKeyRef?
            RegisterEventHotKey(UInt32(s.key), UInt32(controlKey | optionKey), EventHotKeyID(signature: OSType(0x4F46_4943), id: s.rawValue), GetApplicationEventTarget(), 0, &ref)
            if let ref { snapKeys.append(ref) }
        }
    }

    /// Encaixa a janela da frente usando a área útil da tela em que ela está.
    func snap(_ s: Snap) {
        guard AXIsProcessTrusted(), let app = NSWorkspace.shared.frontmostApplication else {
            show("Permita a Acessibilidade em Ajustes do Sistema")
            return
        }
        let element = AXUIElementCreateApplication(app.processIdentifier)
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXFocusedWindowAttribute as CFString, &value) == .success, let window = value, CFGetTypeID(window) == AXUIElementGetTypeID() else { return }
        let w = window as! AXUIElement
        var posValue: CFTypeRef?
        var origin = CGPoint.zero
        if AXUIElementCopyAttributeValue(w, kAXPositionAttribute as CFString, &posValue) == .success, let posValue { AXValueGetValue(posValue as! AXValue, .cgPoint, &origin) }
        let primary = NSScreen.screens.first?.frame.height ?? 0
        let point = NSPoint(x: origin.x + 1, y: primary - origin.y - 1)
        let screen = NSScreen.screens.first { $0.frame.contains(point) } ?? NSScreen.main
        guard let area = screen?.visibleFrame else { return }
        var r = area
        switch s {
        case .left: r.size.width /= 2
        case .right: r.size.width /= 2; r.origin.x += r.width
        case .top: r.size.height /= 2; r.origin.y += r.height
        case .bottom: r.size.height /= 2
        case .full: break
        }
        var pos = CGPoint(x: r.minX, y: primary - r.maxY)
        var size = r.size
        if let p = AXValueCreate(.cgPoint, &pos), let z = AXValueCreate(.cgSize, &size) {
            AXUIElementSetAttributeValue(w, kAXPositionAttribute as CFString, p)
            AXUIElementSetAttributeValue(w, kAXSizeAttribute as CFString, z)
            // Algumas janelas só aceitam o tamanho final depois de mover.
            AXUIElementSetAttributeValue(w, kAXPositionAttribute as CFString, p)
        }
    }

    // MARK: Ações rápidas

    /// Atividade que o Finder registra com "ocultar ícones da mesa".
    var desktopHidden: Bool { UserDefaults(suiteName: "com.apple.finder")?.object(forKey: "CreateDesktop") as? Bool == false }

    func toggleDesktopIcons() {
        let hide = !desktopHidden
        run("/usr/bin/defaults", ["write", "com.apple.finder", "CreateDesktop", "-bool", hide ? "false" : "true"])
        run("/usr/bin/killall", ["Finder"])
        objectWillChange.send()
    }

    func toggleDarkMode() {
        var error: NSDictionary?
        NSAppleScript(source: "tell application \"System Events\" to tell appearance preferences to set dark mode to not dark mode")?.executeAndReturnError(&error)
        if error != nil { show("Permita a automação em Ajustes do Sistema") }
    }

    func screenOff() { run("/usr/bin/pmset", ["displaysleepnow"]) }

    func ejectDisks() {
        let keys: [URLResourceKey] = [.volumeIsRemovableKey, .volumeIsEjectableKey]
        let volumes = FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: keys, options: [.skipHiddenVolumes]) ?? []
        var count = 0
        for v in volumes where (try? v.resourceValues(forKeys: Set(keys)))?.volumeIsEjectable == true {
            if (try? NSWorkspace.shared.unmountAndEjectDevice(at: v)) != nil { count += 1 }
        }
        show(count == 0 ? "Nenhum disco para ejetar" : "\(count) disco(s) ejetado(s)")
    }

    private func run(_ path: String, _ args: [String]) {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = args
        try? p.run()
    }

    var colorFormat: ColorFormat {
        get { ColorFormat(rawValue: defaults.string(forKey: "colorFormat") ?? "") ?? .hex }
        set {
            objectWillChange.send()
            defaults.set(newValue.rawValue, forKey: "colorFormat")
        }
    }

    func pickColor() {
        let format = colorFormat
        NSColorSampler().show { [weak self] color in
            guard let c = color?.usingColorSpace(.sRGB) else { return }
            let text = colorText(Double(c.redComponent), Double(c.greenComponent), Double(c.blueComponent), format)
            MainActor.assumeIsolated { self?.copy(text, say: "\(text) copiado") }
        }
    }

    func screenshotToClipboard() { run("/usr/sbin/screencapture", ["-i", "-c"]) }
    func windowToClipboard() { run("/usr/sbin/screencapture", ["-i", "-W", "-c"]) }

    /// Abre a captura no Pré-Visualização, que já tem setas, texto e destaque.
    func captureAndMark() {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("Captura \(Self.stamp()).png")
        run("/usr/sbin/screencapture", ["-i", "-P", file.path])
    }

    private var pins: [NSPanel] = []

    /// Captura uma área e deixa por cima de tudo, para consultar enquanto trabalha.
    func captureAndPin() {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("oficina-fixa-\(UUID().uuidString).png")
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        p.arguments = ["-i", "-x", file.path]
        p.terminationHandler = { [weak self] _ in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    defer { try? FileManager.default.removeItem(at: file) }
                    guard let image = NSImage(contentsOf: file) else { return }
                    self?.pin(image)
                }
            }
        }
        try? p.run()
    }

    func pin(_ image: NSImage) {
        let screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1200, height: 800)
        var size = image.size
        let scale = min(1, screen.width * 0.5 / max(size.width, 1), screen.height * 0.6 / max(size.height, 1))
        size = NSSize(width: size.width * scale, height: size.height * scale)
        let panel = NSPanel(contentRect: NSRect(x: screen.midX - size.width / 2, y: screen.midY - size.height / 2, width: size.width, height: size.height),
                            styleMask: [.borderless, .nonactivatingPanel, .resizable], backing: .buffered, defer: false)
        panel.level = .floating
        panel.isMovableByWindowBackground = true
        panel.hasShadow = true
        panel.backgroundColor = .clear
        panel.isReleasedWhenClosed = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.contentAspectRatio = size
        let view = PinnedShotView(image: image) { [weak self, weak panel] in
            guard let panel else { return }
            panel.close()
            self?.pins.removeAll { $0 === panel }
        } copy: { [weak self] in
            NSPasteboard.general.clearContents()
            NSPasteboard.general.writeObjects([image])
            self?.lastChange = NSPasteboard.general.changeCount
            self?.show("Captura copiada")
        }
        panel.contentView = view
        panel.orderFrontRegardless()
        pins.append(panel)
    }

    private static func stamp() -> String {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd HH.mm.ss"
        return f.string(from: Date())
    }

    /// Seleciona uma área da tela e lê o texto ou QR code, sem sair do Mac.
    func recognizeScreen() {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("oficina-ocr-\(UUID().uuidString).png")
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        p.arguments = ["-i", "-x", file.path]
        p.terminationHandler = { [weak self] _ in
            let found = Tools.readImage(file)
            try? FileManager.default.removeItem(at: file)
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    if let found { self?.copy(found, say: "Texto copiado") } else { self?.show("Não encontrei texto") }
                }
            }
        }
        try? p.run()
    }

    nonisolated private static func readImage(_ file: URL) -> String? {
        guard FileManager.default.fileExists(atPath: file.path) else { return nil }
        let codes = VNDetectBarcodesRequest()
        let text = VNRecognizeTextRequest()
        text.recognitionLanguages = ["pt-BR", "en-US"]
        text.usesLanguageCorrection = true
        try? VNImageRequestHandler(url: file).perform([codes, text])
        if let payload = codes.results?.compactMap(\.payloadStringValue).first { return payload }
        let lines = text.results?.compactMap { $0.topCandidates(1).first?.string } ?? []
        return lines.isEmpty ? nil : lines.joined(separator: "\n")
    }

    func cleanClipboardURL() {
        guard let text = NSPasteboard.general.string(forType: .string), let clean = cleanedURL(text) else {
            show("Nenhum rastreador no link copiado")
            return
        }
        copy(clean, say: "Link limpo copiado")
    }

    func plainClipboard() {
        guard let text = NSPasteboard.general.string(forType: .string) else { return }
        copy(text, say: "Agora é só colar sem formatação")
    }

    /// ⌃⌥⇧V: cola só o texto no app da frente e devolve a cópia original logo depois.
    func pastePlain() {
        let board = NSPasteboard.general
        guard let text = board.string(forType: .string) else { return show("Não há texto copiado") }
        let options = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        guard AXIsProcessTrustedWithOptions(options) else { return show("Permita a Acessibilidade em Ajustes do Sistema") }
        let saved: [NSPasteboardItem] = (board.pasteboardItems ?? []).map { item in
            let c = NSPasteboardItem()
            for t in item.types { if let d = item.data(forType: t) { c.setData(d, forType: t) } }
            return c
        }
        board.clearContents()
        board.setString(text, forType: .string)
        let changed = board.changeCount
        lastChange = changed
        let source = CGEventSource(stateID: .combinedSessionState)
        for down in [true, false] {
            let e = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(kVK_ANSI_V), keyDown: down)
            e?.flags = .maskCommand
            e?.post(tap: .cghidEventTap)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
            guard board.changeCount == changed, !saved.isEmpty else { return }
            board.clearContents()
            board.writeObjects(saved)
            self?.lastChange = board.changeCount
        }
    }

    func restoreOnLaunch() {
        applyClipboard()
        applySnap()
    }
}

// MARK: Medições

struct SystemSnapshot: Equatable {
    var cpu = 0.0
    var memoryUsed: UInt64 = 0
    var memoryTotal: UInt64 = ProcessInfo.processInfo.physicalMemory
    var diskFree: Int64 = 0
    var diskTotal: Int64 = 0
    var battery: Int?
    var charging = false
    var down: UInt64 = 0
    var up: UInt64 = 0
    var sessionDown: UInt64 = 0
    var sessionUp: UInt64 = 0
    var localIP: String?
    var gpu: Double?
    var batteryHealth: Int?
    var batteryCycles: Int?
    var hungry: [HungryApp] = []
}

/// Processo que mais gasta CPU agora.
struct HungryApp: Equatable {
    let name: String
    let cpu: Double
}

/// Lê a saída de `ps -Aceo pcpu,comm -r`: os que mais gastam, sem o próprio ps.
func parseHungry(_ output: String, limit: Int = 3) -> [HungryApp] {
    output.split(separator: "\n").dropFirst().compactMap { line -> HungryApp? in
        let parts = line.trimmingCharacters(in: .whitespaces).split(separator: " ", maxSplits: 1, omittingEmptySubsequences: true)
        guard parts.count == 2, let cpu = Double(parts[0].replacingOccurrences(of: ",", with: ".")) else { return nil }
        let name = parts[1].trimmingCharacters(in: .whitespaces)
        return name == "ps" ? nil : HungryApp(name: name, cpu: cpu)
    }
    .prefix(limit).map { $0 }
}

@MainActor
final class SystemProbe: ObservableObject {
    @Published var now = SystemSnapshot()
    private var timer: Timer?
    private var lastTicks: (busy: UInt64, total: UInt64)?
    private var lastNet: (down: UInt64, up: UInt64)?
    /// O total da sessão conta desde a primeira medida, mesmo com o painel fechado entre uma e outra.
    private static var firstNet: (down: UInt64, up: UInt64)?

    private var ticks = 0

    func start() {
        guard timer == nil else { return }
        let battery = Self.batteryInfo()
        now.batteryHealth = battery.health
        now.batteryCycles = battery.cycles
        sample()
        let t = Timer(timeInterval: 2, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.sample() } }
        t.tolerance = 0.5
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    func stop() {
        timer?.invalidate()
        timer = nil
    }

    private func sample() {
        var s = now
        var info = host_cpu_load_info()
        var count = mach_msg_type_number_t(MemoryLayout<host_cpu_load_info>.size / MemoryLayout<integer_t>.size)
        let ok = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO, $0, &count) } }
        if ok == KERN_SUCCESS {
            let (user, sys, nice, idle) = (UInt64(info.cpu_ticks.0), UInt64(info.cpu_ticks.1), UInt64(info.cpu_ticks.3), UInt64(info.cpu_ticks.2))
            let busy = user + sys + nice
            let total = busy + idle
            if let l = lastTicks, total > l.total { s.cpu = Double(busy - l.busy) / Double(total - l.total) }
            lastTicks = (busy, total)
        }
        var vm = vm_statistics64()
        var vmCount = mach_msg_type_number_t(MemoryLayout<vm_statistics64>.size / MemoryLayout<integer_t>.size)
        let vmOk = withUnsafeMutablePointer(to: &vm) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(vmCount)) { host_statistics64(mach_host_self(), HOST_VM_INFO64, $0, &vmCount) } }
        if vmOk == KERN_SUCCESS {
            let page = UInt64(vm_kernel_page_size)
            s.memoryUsed = (UInt64(vm.active_count) + UInt64(vm.wire_count) + UInt64(vm.compressor_page_count)) * page
        }
        if let a = try? FileManager.default.attributesOfFileSystem(forPath: "/") {
            s.diskFree = (a[.systemFreeSize] as? Int64) ?? 0
            s.diskTotal = (a[.systemSize] as? Int64) ?? 0
        }
        if let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let list = IOPSCopyPowerSourcesList(blob)?.takeRetainedValue() as? [CFTypeRef], let first = list.first,
           let d = IOPSGetPowerSourceDescription(blob, first)?.takeUnretainedValue() as? [String: Any] {
            s.battery = d[kIOPSCurrentCapacityKey] as? Int
            s.charging = d[kIOPSIsChargingKey] as? Bool ?? false
        }
        let (net, ip) = Self.netBytes()
        s.localIP = ip
        if let f = Self.firstNet, net.down >= f.down, net.up >= f.up {
            s.sessionDown = net.down - f.down
            s.sessionUp = net.up - f.up
        } else {
            Self.firstNet = net
        }
        if let l = lastNet {
            s.down = (net.down &- l.down) / 2
            s.up = (net.up &- l.up) / 2
        }
        lastNet = net
        s.gpu = Self.gpuUsage()
        now = s
        // O ps é um processo à parte: roda a cada 4 s, fora da fila principal.
        ticks += 1
        if ticks % 2 == 1 {
            Task.detached { [weak self] in
                let list = parseHungry(SystemProbe.runPS())
                await MainActor.run { self?.now.hungry = list }
            }
        }
    }

    nonisolated static func runPS() -> String {
        let p = Process()
        let pipe = Pipe()
        p.executableURL = URL(fileURLWithPath: "/bin/ps")
        p.arguments = ["-Aceo", "pcpu,comm", "-r"]
        p.standardOutput = pipe
        p.standardError = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return "" }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return String(decoding: data, as: UTF8.self)
    }

    /// Uso da GPU que o próprio driver publica, sem pedir permissão.
    private static func gpuUsage() -> Double? {
        var it: io_iterator_t = 0
        guard IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOAccelerator"), &it) == KERN_SUCCESS else { return nil }
        defer { IOObjectRelease(it) }
        var best: Double?
        var service = IOIteratorNext(it)
        while service != 0 {
            if let stats = IORegistryEntryCreateCFProperty(service, "PerformanceStatistics" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? [String: Any],
               let used = (stats["Device Utilization %"] ?? stats["GPU Activity(%)"]) as? Int {
                best = max(best ?? 0, Double(used) / 100)
            }
            IOObjectRelease(service)
            service = IOIteratorNext(it)
        }
        return best
    }

    /// Saúde da bateria: capacidade de hoje sobre a de fábrica, e os ciclos.
    private static func batteryInfo() -> (health: Int?, cycles: Int?) {
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSmartBattery"))
        guard service != 0 else { return (nil, nil) }
        defer { IOObjectRelease(service) }
        func number(_ key: String) -> Int? {
            IORegistryEntryCreateCFProperty(service, key as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? Int
        }
        let design = number("DesignCapacity")
        let full = number("AppleRawMaxCapacity") ?? number("NominalChargeCapacity")
        var health: Int?
        if let design, let full, design > 0 { health = min(100, Int((Double(full) / Double(design) * 100).rounded())) }
        return (health, number("CycleCount"))
    }

    private static func netBytes() -> ((down: UInt64, up: UInt64), String?) {
        var head: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&head) == 0 else { return ((0, 0), nil) }
        defer { freeifaddrs(head) }
        var out: (down: UInt64, up: UInt64) = (0, 0)
        var ips: [(name: String, ip: String)] = []
        var p = head
        while let a = p {
            let name = String(cString: a.pointee.ifa_name)
            let family = a.pointee.ifa_addr?.pointee.sa_family
            if family == UInt8(AF_LINK), name.hasPrefix("en"), let d = a.pointee.ifa_data?.assumingMemoryBound(to: if_data.self) {
                out.down += UInt64(d.pointee.ifi_ibytes)
                out.up += UInt64(d.pointee.ifi_obytes)
            } else if family == UInt8(AF_INET), name.hasPrefix("en"), (a.pointee.ifa_flags & UInt32(IFF_UP)) != 0, let addr = a.pointee.ifa_addr {
                var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
                if getnameinfo(addr, socklen_t(addr.pointee.sa_len), &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 {
                    ips.append((name, String(cString: host)))
                }
            }
            p = a.pointee.ifa_next
        }
        let ip = ips.min { $0.name.count != $1.name.count ? $0.name.count < $1.name.count : $0.name < $1.name }?.ip
        return (out, ip)
    }
}

struct PortEntry: Identifiable, Equatable {
    var id: String { "\(pid)-\(port)" }
    let command: String
    let pid: Int32
    let port: String
}

/// Saída do `lsof -nP -iTCP -sTCP:LISTEN`, uma linha por porta.
func parsePorts(_ output: String) -> [PortEntry] {
    var seen = Set<String>()
    return output.split(separator: "\n").dropFirst().compactMap { line -> PortEntry? in
        let f = line.split(whereSeparator: \.isWhitespace)
        guard f.count >= 9, let pid = Int32(f[1]), let port = f[8].split(separator: ":").last else { return nil }
        let e = PortEntry(command: String(f[0]), pid: pid, port: String(port))
        return seen.insert(e.id).inserted ? e : nil
    }
}

// MARK: Painel da barra de menus

/// Velocidade curta: a coluna da rede não comporta "bytes/s".
private func rateText(_ n: UInt64) -> String {
    let f = ByteCountFormatter()
    f.allowedUnits = [.useKB, .useMB, .useGB]
    f.countStyle = .file
    f.allowsNonnumericFormatting = false
    return f.string(fromByteCount: Int64(min(n, UInt64(Int64.max)))) + "/s"
}

private func memoryText(_ n: UInt64) -> String {
    ByteCountFormatter.string(fromByteCount: Int64(min(n, UInt64(Int64.max))), countStyle: .memory)
}

/// Ícone da navegação do painel.
private struct TabIcon: View {
    let title: String
    let icon: String
    let on: Bool
    var tint: Color
    let action: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Image(systemName: icon)
                    .font(.system(size: 13))
                    .foregroundStyle(on ? Color.primary : hover ? Color.primary : Bench.faint)
                    .frame(width: 26, height: 18)
                Rectangle().fill(on ? tint : .clear).frame(width: 16, height: 2)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .help(loc(title))
        .accessibilityLabel(loc(title))
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Atalho em grade: o símbolo e o nome, sem caixa.
private struct ActionTile: View {
    let title: String
    let icon: String
    var tint: Color
    var hint: String?
    let action: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            VStack(spacing: 7) {
                Image(systemName: icon).font(.system(size: 19, weight: .light)).frame(height: 24).accessibilityHidden(true)
                Text(loc(title)).font(.system(size: 11)).lineLimit(1).minimumScaleFactor(0.85)
            }
            .foregroundStyle(hover ? tint : Color.primary)
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .help(hint ?? loc(title))
    }
}

struct MenuBarPanel: View {
    @ObservedObject var tools: Tools
    var tint: Color
    let openCleaner: () -> Void
    let close: () -> Void
    @StateObject private var probe = SystemProbe()
    @State private var search = ""
    @State private var running: [NSRunningApplication] = []
    @State private var ports: [PortEntry] = []
    @State private var confirming: String?
    @AppStorage("dockClickHide") private var dockClickHide = true
    /// Apps que o "Encerrar Vários" deixa abertos, um identificador por linha.
    @AppStorage("quitKeep") private var quitKeep = ""

    private let tabs: [(id: String, title: String, icon: String)] = [
        ("sistema", "Sistema", "gauge.with.dots.needle.33percent"),
        ("acoes", "Controles", "switch.2"),
        ("clipboard", "Cópias", "doc.on.clipboard"),
        ("apps", "Apps Abertos", "macwindow"),
        ("portas", "Portas", "cable.connector"),
        ("notas", "Rascunho", "note.text"),
    ]

    var body: some View {
        VStack(spacing: 0) {
            header
            page.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            Rectangle().fill(Bench.line).frame(height: 1).padding(.horizontal, 18)
            footer
        }
        .padding(.top, 13)
        .frame(width: 340, height: 482)
        .background(Bench.canvas.padding(-40))
        .onChange(of: tools.tab) { enter() }
        .onAppear(perform: enter)
        .onDisappear { probe.stop() }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(loc(tabs.first { $0.id == tools.tab }?.title ?? "")).font(Bench.display(26)).tracking(-0.6).lineLimit(1)
            HStack(spacing: 18) {
                ForEach(tabs, id: \.id) { t in
                    TabIcon(title: t.title, icon: t.icon, on: tools.tab == t.id, tint: tint) { tools.tab = t.id }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 18)
        .padding(.top, 12)
        .padding(.bottom, 12)
    }

    private var footer: some View {
        HStack(spacing: 8) {
            Button(loc("Limpeza do Disco…")) {
                close()
                openCleaner()
            }
            Spacer(minLength: 4)
            if let t = tools.toast {
                Text(t).font(.system(size: 12)).foregroundStyle(.secondary).lineLimit(1)
            } else if tools.tab == "apps" {
                Menu {
                    Button(loc("Todos Menos o da Frente")) {
                        let front = NSWorkspace.shared.frontmostApplication
                        running.filter { $0 != front && !kept($0) }.forEach { $0.terminate() }
                        refreshAppsSoon()
                    }
                    Button(loc("Todos")) { running.filter { !kept($0) }.forEach { $0.terminate() }; refreshAppsSoon() }
                    if running.contains(where: kept) {
                        Divider()
                        Text(loc("Os protegidos ficam abertos"))
                    }
                } label: {
                    Text(loc("Encerrar Vários")).font(.system(size: 13, weight: .medium)).foregroundStyle(.secondary)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
            }
        }
        .buttonStyle(QuietStyle(tint: tint))
        .padding(.horizontal, 18)
        .frame(height: 38)
    }

    private func enter() {
        if tools.tab == "sistema" { probe.start() } else { probe.stop() }
        if tools.tab == "apps" { loadApps() }
        if tools.tab == "portas" { loadPorts() }
        confirming = nil
    }

    @ViewBuilder private var page: some View {
        switch tools.tab {
        case "acoes": controls
        case "clipboard": clipboard
        case "apps": apps
        case "portas": portList
        case "notas": scratch
        default: system
        }
    }

    private func emptyNote(_ t: String) -> some View {
        Text(loc(t)).font(.system(size: 13)).foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    // MARK: Sistema

    private var system: some View {
        let n = probe.now
        return ScrollView(showsIndicators: false) { systemRows(n) }
    }

    private func systemRows(_ n: SystemSnapshot) -> some View {
        VStack(spacing: 16) {
            meter("CPU", "\(Int(n.cpu * 100))%", n.cpu)
            meter("Memória", "\(memoryText(n.memoryUsed)) / \(memoryText(n.memoryTotal))", Double(n.memoryUsed) / Double(max(n.memoryTotal, 1)))
            meter("Disco", loc("%@ livres", bytesText(UInt64(max(n.diskFree, 0)))), 1 - Double(n.diskFree) / Double(max(n.diskTotal, 1)))
            if let g = n.gpu {
                meter("GPU", "\(Int(g * 100))%", g)
            }
            if let b = n.battery {
                VStack(spacing: 4) {
                    meter(n.charging ? "Bateria, Carregando" : "Bateria", "\(b)%", Double(b) / 100, warnHigh: false)
                    if let h = n.batteryHealth {
                        HStack {
                            Text(loc("Saúde %@%%", "\(h)")).foregroundStyle(h < 80 ? Color.orange : Bench.faint)
                            Spacer()
                            if let c = n.batteryCycles { Text(loc("%@ ciclos", "\(c)")).foregroundStyle(Bench.faint) }
                        }
                        .font(.system(size: 12)).monospacedDigit()
                    }
                }
            }
            VStack(spacing: 5) {
                HStack(alignment: .firstTextBaseline) {
                    Text(loc("Rede")).font(.system(size: 13)).foregroundStyle(.secondary)
                    Spacer()
                    Text("↓ \(rateText(n.down))  ↑ \(rateText(n.up))").font(.system(size: 15, weight: .semibold)).monospacedDigit()
                }
                HStack(spacing: 6) {
                    if let ip = n.localIP {
                        Button(ip) { tools.copy(ip, say: loc("IP copiado")) }
                            .buttonStyle(QuietStyle(tint: tint))
                            .help(loc("Copiar o IP local"))
                    }
                    Spacer()
                    Text(loc("Nesta sessão: ↓ %@ ↑ %@", bytesText(n.sessionDown), bytesText(n.sessionUp)))
                        .foregroundStyle(Bench.faint).monospacedDigit().lineLimit(1)
                }
                .font(.system(size: 12))
            }
            .accessibilityElement(children: .contain)
            if !n.hungry.isEmpty {
                VStack(alignment: .leading, spacing: 5) {
                    Text(loc("Gastando Mais CPU")).font(.system(size: 13)).foregroundStyle(.secondary)
                    ForEach(Array(n.hungry.enumerated()), id: \.offset) { _, h in
                        HStack {
                            Text(h.name).font(.system(size: 13)).lineLimit(1)
                            Spacer()
                            Text(String(format: "%.0f%%", h.cpu)).font(.system(size: 13, weight: .semibold)).monospacedDigit()
                                .foregroundStyle(h.cpu >= 80 ? Color.red : Color.primary)
                        }
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
        .padding(.horizontal, 18)
        .padding(.top, 6)
        .padding(.bottom, 10)
    }

    private func meter(_ title: String, _ value: String, _ part: Double, warnHigh: Bool = true) -> some View {
        VStack(spacing: 7) {
            HStack(alignment: .firstTextBaseline) {
                Text(loc(title)).font(.system(size: 13)).foregroundStyle(.secondary)
                Spacer()
                Text(value).font(.system(size: 15, weight: .semibold)).monospacedDigit()
            }
            LevelLine(part: part, tint: warnHigh && part >= 0.9 ? .red : tint)
        }
        .accessibilityElement(children: .combine)
    }

    // MARK: Controles

    private var awakeChoice: Binding<String> {
        Binding(
            get: { String(tools.awake ? (tools.awakeUntil == nil ? -1 : tools.awakeChoice) : 0) },
            set: { raw in
                let v = Int(raw) ?? 0
                tools.awakeChoice = v
                if v == 0 { tools.stopAwake() } else { tools.keepAwake(minutes: v < 0 ? nil : v) }
            }
        )
    }

    private var awakeRuleTitle: String {
        if tools.awakeRule == "tomada" { return loc("Só na Tomada") }
        if tools.awakeRule.hasPrefix("app:") {
            let id = String(tools.awakeRule.dropFirst(4))
            let name = NSWorkspace.shared.runningApplications.first { $0.bundleIdentifier == id }?.localizedName
                ?? NSWorkspace.shared.urlForApplication(withBundleIdentifier: id)?.deletingPathExtension().lastPathComponent ?? id
            return loc("Enquanto %@ Abrir", name)
        }
        return loc("Sem Condição")
    }

    /// Condição extra para parar sozinho, além do tempo.
    private var awakeRuleMenu: some View {
        Menu {
            Button(loc("Sem Condição")) { tools.awakeRule = "" }
            Button(loc("Só na Tomada")) { tools.awakeRule = "tomada" }
            Menu(loc("Enquanto um App Estiver Aberto")) {
                ForEach(NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular && $0.bundleIdentifier != nil && $0.bundleIdentifier != Bundle.main.bundleIdentifier }, id: \.processIdentifier) { a in
                    Button(a.localizedName ?? "App") { tools.awakeRule = "app:" + (a.bundleIdentifier ?? "") }
                }
            }
        } label: {
            Text(awakeRuleTitle).font(.system(size: 12)).foregroundStyle(tools.awakeRule.isEmpty ? Bench.faint : tint).lineLimit(1)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .help(loc("Para de manter acordado quando a condição deixar de valer"))
    }

    private func switchRow(_ title: String, note: String? = nil, _ on: Binding<Bool>) -> some View {
        Toggle(isOn: on) {
            HStack(spacing: 6) {
                Text(loc(title)).font(.system(size: 13)).lineLimit(1)
                if let note { Text(note).font(.system(size: 12)).foregroundStyle(Bench.faint) }
            }
        }
        .toggleStyle(RowSwitch(tint: tint))
        .frame(height: 28)
    }

    private var controls: some View {
        VStack(alignment: .leading, spacing: 11) {
            VStack(spacing: 0) {
                switchRow("Histórico de Cópias", Binding(get: { tools.clipboardOn }, set: { tools.clipboardOn = $0 }))
                switchRow("Limpar Links ao Copiar", Binding(get: { tools.cleanLinksOn }, set: { tools.cleanLinksOn = $0 }))
                switchRow("Encaixar Janelas", note: "⌃⌥ e Setas", Binding(get: { tools.snapOn }, set: { tools.snapOn = $0 }))
                switchRow("Clique na Dock Oculta o App", $dockClickHide)
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(loc("Manter Acordado")).font(.system(size: 13))
                    Spacer()
                    awakeRuleMenu
                }
                WordPicker(options: [("0", "Desligado"), ("30", "30 min"), ("60", "1 h"), ("180", "3 h"), ("-1", "Sempre")], selection: awakeChoice, tint: tint)
            }
            Rectangle().fill(Bench.line).frame(height: 1)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 4), count: 3), spacing: 9) {
                ActionTile(title: "Ler Texto", icon: "text.viewfinder", tint: tint) { act(tools.recognizeScreen) }
                ActionTile(title: "Capturar", icon: "camera.viewfinder", tint: tint, hint: loc("Área para a cópia. Botão direito: janela, anotar ou fixar na tela.")) { act(tools.screenshotToClipboard) }
                    .contextMenu {
                        Button(loc("Área para a Cópia")) { act(tools.screenshotToClipboard) }
                        Button(loc("Janela para a Cópia")) { act(tools.windowToClipboard) }
                        Button(loc("Área e Anotar")) { act(tools.captureAndMark) }
                        Button(loc("Área e Fixar na Tela")) { act(tools.captureAndPin) }
                    }
                ActionTile(title: "Conta-gotas", icon: "eyedropper", tint: tint, hint: loc("Copia em %@. Botão direito troca o formato.", tools.colorFormat.rawValue)) { act(tools.pickColor) }
                    .contextMenu {
                        ForEach(ColorFormat.allCases, id: \.self) { f in
                            Button { tools.colorFormat = f } label: {
                                if tools.colorFormat == f { Label(f.rawValue, systemImage: "checkmark") } else { Text(f.rawValue) }
                            }
                        }
                    }
                ActionTile(title: "Limpar Link", icon: "link", tint: tint) { tools.cleanClipboardURL() }
                ActionTile(title: "Sem Formatação", icon: "textformat", tint: tint, hint: loc("Tira a formatação do que está copiado. Em qualquer app, ⌃⌥⇧V já cola sem formatação.")) { tools.plainClipboard() }
                ActionTile(title: "Modo Escuro", icon: "circle.lefthalf.filled", tint: tint) { tools.toggleDarkMode() }
                ActionTile(title: tools.desktopHidden ? "Mostrar Mesa" : "Ocultar Mesa", icon: "menubar.dock.rectangle", tint: tint) { tools.toggleDesktopIcons() }
                ActionTile(title: "Apagar Tela", icon: "moon", tint: tint) { act(tools.screenOff) }
                ActionTile(title: "Ejetar Discos", icon: "eject", tint: tint) { tools.ejectDisks() }
            }
        }
        .padding(.horizontal, 18)
    }

    /// O que usa a tela inteira precisa do painel fora do caminho.
    private func act(_ run: @escaping () -> Void) {
        close()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2, execute: run)
    }

    // MARK: Rascunho

    private var scratch: some View { ScratchView(tint: tint) }

    // MARK: Área de transferência

    @ViewBuilder private var clipboard: some View {
        if !tools.clipboardOn {
            VStack(alignment: .leading, spacing: 14) {
                Text(loc("Guarda textos, imagens e arquivos copiados só neste Mac e ignora o que gerenciadores de senha marcam."))
                    .font(.system(size: 14)).foregroundStyle(.secondary)
                Button(loc("Ligar histórico")) { tools.clipboardOn = true }.buttonStyle(SolidStyle())
            }
            .padding(.horizontal, 18)
            .padding(.top, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            let shown = tools.clips.filter { search.isEmpty || $0.text.localizedCaseInsensitiveContains(search) }.sorted { $0.pinned && !$1.pinned }
            VStack(spacing: 8) {
                HairField(prompt: "Buscar", text: $search).padding(.horizontal, 18)
                if shown.isEmpty {
                    emptyNote(search.isEmpty ? "Nada copiado ainda" : "Nada encontrado")
                } else {
                    ScrollView {
                        LazyVStack(spacing: 0) { ForEach(shown) { clipRow($0) } }
                            .padding(.horizontal, 10)
                    }
                }
            }
        }
    }

    private func fileNames(_ e: ClipEntry) -> String {
        e.text.split(separator: "\n").map { (String($0) as NSString).lastPathComponent }.joined(separator: ", ")
    }

    private func clipRow(_ e: ClipEntry) -> some View {
        HoverRow(keepTrailing: e.pinned) {
            if let icon = appIcon(e.app) {
                Image(nsImage: icon).resizable().frame(width: 16, height: 16).accessibilityHidden(true)
            }
            switch e.kind {
            case "image":
                HStack(spacing: 8) {
                    if let t = tools.thumbnail(e) {
                        Image(nsImage: t).resizable().aspectRatio(contentMode: .fit).frame(maxWidth: 120, maxHeight: 48, alignment: .leading)
                            .clipShape(RoundedRectangle(cornerRadius: 4))
                    }
                    Text(loc("Imagem %@", e.text)).font(.system(size: 12)).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 5)
            case "files":
                HStack(spacing: 6) {
                    Image(systemName: e.text.contains("\n") ? "doc.on.doc" : "doc").foregroundStyle(.secondary).accessibilityHidden(true)
                    Text(fileNames(e)).lineLimit(2).font(.system(size: 13))
                }
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 5)
            default:
                Text(e.text).lineLimit(2).font(.system(size: 13)).frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 5)
            }
        } trailing: {
            Button {
                tools.togglePin(e)
            } label: {
                Image(systemName: e.pinned ? "pin.fill" : "pin")
            }
            .buttonStyle(QuietStyle(tint: tint))
            .help(loc(e.pinned ? "Desafixar" : "Fixar"))
            .accessibilityLabel(loc(e.pinned ? "Desafixar" : "Fixar"))
        }
        .onTapGesture { tools.use(e) }
        .contextMenu {
            Button(loc(e.pinned ? "Desafixar" : "Fixar")) { tools.togglePin(e) }
            Button(loc("Apagar"), role: .destructive) { tools.removeClip(e) }
        }
    }

    // MARK: Apps e portas

    private func loadApps() {
        running = NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular && $0.bundleIdentifier != Bundle.main.bundleIdentifier }.sorted { ($0.localizedName ?? "") < ($1.localizedName ?? "") }
    }

    private func kept(_ a: NSRunningApplication) -> Bool {
        guard let id = a.bundleIdentifier else { return false }
        return quitKeep.split(separator: "\n").contains { $0 == id }
    }

    private func toggleKept(_ a: NSRunningApplication) {
        guard let id = a.bundleIdentifier else { return }
        var list = quitKeep.split(separator: "\n").map(String.init)
        if let i = list.firstIndex(of: id) { list.remove(at: i) } else { list.append(id) }
        quitKeep = list.joined(separator: "\n")
    }

    private func refreshAppsSoon() { DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { loadApps() } }

    private var apps: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(running, id: \.processIdentifier) { a in
                    HoverRow {
                        if let i = a.icon { Image(nsImage: i).resizable().frame(width: 22, height: 22).accessibilityHidden(true) }
                        Text(a.localizedName ?? "App").font(.system(size: 13)).lineLimit(1)
                        if kept(a) {
                            Image(systemName: "lock.fill").font(.system(size: 10)).foregroundStyle(Bench.faint)
                                .help(loc("Protegido do Encerrar Vários"))
                                .accessibilityLabel(loc("Protegido do Encerrar Vários"))
                        }
                    } trailing: {
                        HStack(spacing: 12) {
                            if a.bundleIdentifier != nil {
                                Button {
                                    toggleKept(a)
                                } label: {
                                    Image(systemName: kept(a) ? "lock.open" : "lock")
                                }
                                .buttonStyle(QuietStyle(tint: tint))
                                .help(loc(kept(a) ? "Tirar a Proteção" : "Proteger do Encerrar Vários"))
                                .accessibilityLabel(loc(kept(a) ? "Tirar a Proteção" : "Proteger do Encerrar Vários"))
                            }
                            Button(loc("Encerrar")) { a.terminate(); refreshAppsSoon() }.buttonStyle(QuietStyle(tint: .red))
                        }
                    }
                }
            }
            .padding(.horizontal, 10)
        }
    }

    private func loadPorts() {
        Task.detached {
            let p = Process()
            let pipe = Pipe()
            p.executableURL = URL(fileURLWithPath: "/usr/sbin/lsof")
            p.arguments = ["-nP", "-iTCP", "-sTCP:LISTEN"]
            p.standardOutput = pipe
            p.standardError = FileHandle.nullDevice
            guard (try? p.run()) != nil else { return }
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            p.waitUntilExit()
            let list = parsePorts(String(decoding: data, as: UTF8.self))
            await MainActor.run { ports = list }
        }
    }

    @ViewBuilder private var portList: some View {
        if ports.isEmpty {
            emptyNote("Nenhuma porta em uso")
        } else {
            ScrollView {
                LazyVStack(spacing: 0) { ForEach(ports) { portRow($0) } }
                    .padding(.horizontal, 10)
            }
        }
    }

    private func portRow(_ p: PortEntry) -> some View {
        HoverRow(keepTrailing: confirming == p.id) {
            Text(p.port).font(.system(size: 14, weight: .semibold)).monospacedDigit().frame(width: 56, alignment: .leading)
            Text(p.command).font(.system(size: 13)).foregroundStyle(.secondary).lineLimit(1)
        } trailing: {
            HStack(spacing: 12) {
                if confirming == p.id {
                    Button(loc("Cancelar")) { confirming = nil }.buttonStyle(QuietStyle(tint: tint))
                    Button(loc("Encerrar")) {
                        kill(p.pid, SIGTERM)
                        confirming = nil
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { loadPorts() }
                    }
                    .buttonStyle(QuietStyle(tint: .red))
                } else {
                    Button(loc("Encerrar…")) { confirming = p.id }.buttonStyle(QuietStyle(tint: .red))
                }
            }
        }
    }
}

/// Linha inteira: o rótulo à esquerda e a chave à direita.
private struct RowSwitch: ToggleStyle {
    var tint: Color

    func makeBody(configuration: Configuration) -> some View {
        HStack {
            configuration.label
            Spacer(minLength: 4)
            Toggle("", isOn: configuration.$isOn).labelsHidden().toggleStyle(BenchSwitch(tint: tint))
        }
    }
}

/// Captura fixada por cima das janelas: arrasta para mover, duplo clique fecha.
final class PinnedShotView: NSImageView {
    private let onClose: () -> Void
    private let onCopy: () -> Void

    init(image: NSImage, close: @escaping () -> Void, copy: @escaping () -> Void) {
        onClose = close
        onCopy = copy
        super.init(frame: .zero)
        self.image = image
        imageScaling = .scaleProportionallyUpOrDown
        wantsLayer = true
        layer?.cornerRadius = 6
        layer?.masksToBounds = true
        layer?.borderWidth = 1
        layer?.borderColor = NSColor.white.withAlphaComponent(0.25).cgColor
        toolTip = loc("Arraste para mover. Duplo clique fecha.")
        let m = NSMenu()
        m.addItem(withTitle: loc("Copiar"), action: #selector(copyShot), keyEquivalent: "").target = self
        m.addItem(withTitle: loc("Fechar"), action: #selector(closeShot), keyEquivalent: "").target = self
        menu = m
    }

    required init?(coder: NSCoder) { nil }

    override var mouseDownCanMoveWindow: Bool { true }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount >= 2 { onClose() } else { window?.performDrag(with: event) }
    }

    @objc private func copyShot() { onCopy() }
    @objc private func closeShot() { onClose() }
}

struct ScratchPage: Codable, Identifiable, Equatable {
    var id = UUID()
    var text = ""
}

/// Título da nota: a primeira linha com texto, sem a marca de título do Markdown.
func scratchTitle(_ text: String) -> String? {
    guard let line = text.split(separator: "\n").map({ $0.trimmingCharacters(in: CharacterSet(charactersIn: "# \t")) }).first(where: { !$0.isEmpty }) else { return nil }
    return line.count > 16 ? String(line.prefix(15)) + "…" : line
}

/// Rascunho com abas, prévia de Markdown e exportação em .md.
private struct ScratchView: View {
    var tint: Color
    @AppStorage("rascunho") private var legacy = ""
    @AppStorage("rascunhos") private var stored = ""
    @AppStorage("rascunhoAtual") private var current = 0
    @State private var pages: [ScratchPage] = []
    @AppStorage("rascunhoPrevia") private var preview = false

    var body: some View {
        VStack(spacing: 6) {
            HStack(spacing: 10) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) {
                        ForEach(Array(pages.enumerated()), id: \.element.id) { i, _ in tab(i) }
                    }
                }
                Button { add() } label: { Image(systemName: "plus") }
                    .buttonStyle(QuietStyle(tint: tint)).help(loc("Nova Nota")).accessibilityLabel(loc("Nova Nota"))
                Button { preview.toggle() } label: { Image(systemName: preview ? "pencil" : "eye") }
                    .buttonStyle(QuietStyle(tint: tint)).help(loc(preview ? "Editar" : "Ver o Markdown")).accessibilityLabel(loc(preview ? "Editar" : "Ver o Markdown"))
                Button { export() } label: { Image(systemName: "square.and.arrow.up") }
                    .buttonStyle(QuietStyle(tint: tint)).help(loc("Exportar em Markdown")).accessibilityLabel(loc("Exportar em Markdown"))
            }
            .padding(.horizontal, 18)
            if preview { rendered } else { editor }
        }
        .onAppear(perform: load)
    }

    private func tab(_ i: Int) -> some View {
        let on = i == current
        return Button(scratchTitle(pages[i].text) ?? loc("Nota %@", "\(i + 1)")) { current = i }
            .buttonStyle(.plain)
            .font(.system(size: 12, weight: on ? .semibold : .regular))
            .foregroundStyle(on ? tint : .secondary)
            .padding(.horizontal, 9)
            .padding(.vertical, 3)
            .background(on ? tint.opacity(0.14) : .clear, in: Capsule())
            .contextMenu {
                if pages.count > 1 { Button(loc("Apagar Nota"), role: .destructive) { remove(i) } }
            }
    }

    private var text: Binding<String> {
        Binding(
            get: { pages.indices.contains(current) ? pages[current].text : "" },
            set: { v in
                guard pages.indices.contains(current) else { return }
                pages[current].text = v
                save()
            }
        )
    }

    private var editor: some View {
        ZStack(alignment: .topLeading) {
            TextEditor(text: text).font(.system(size: 14)).scrollContentBackground(.hidden)
            if text.wrappedValue.isEmpty {
                Text(loc("Escreva o que quiser guardar aqui. Aceita Markdown."))
                    .font(.system(size: 14))
                    .foregroundStyle(Bench.faint)
                    .padding(.leading, 5)
                    .allowsHitTesting(false)
            }
        }
        .padding(.horizontal, 14)
        .padding(.bottom, 8)
    }

    private var rendered: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Array(text.wrappedValue.components(separatedBy: "\n").enumerated()), id: \.offset) { _, l in line(l) }
            }
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 5)
        }
        .padding(.horizontal, 14)
        .padding(.bottom, 8)
    }

    private func line(_ l: String) -> Text {
        var size = 14.0
        var weight = Font.Weight.regular
        var body = l
        let marks: [(String, Double, Font.Weight)] = [("### ", 15, .semibold), ("## ", 17, .semibold), ("# ", 20, .bold)]
        for (mark, s, w) in marks where l.hasPrefix(mark) {
            size = s
            weight = w
            body = String(l.dropFirst(mark.count))
            break
        }
        if l.hasPrefix("- [ ] ") { body = "☐  " + l.dropFirst(6) } else if l.lowercased().hasPrefix("- [x] ") { body = "☑  " + l.dropFirst(6) } else if l.hasPrefix("- ") || l.hasPrefix("* ") { body = "•  " + l.dropFirst(2) }
        if body.isEmpty { return Text(" ").font(.system(size: 8)) }
        let a = (try? AttributedString(markdown: body, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(body)
        return Text(a).font(.system(size: size, weight: weight))
    }

    private func load() {
        if let data = stored.data(using: .utf8), let saved = try? JSONDecoder().decode([ScratchPage].self, from: data), !saved.isEmpty {
            pages = saved
        } else {
            pages = [ScratchPage(text: legacy)]
        }
        current = min(max(current, 0), pages.count - 1)
    }

    private func save() {
        guard let data = try? JSONEncoder().encode(pages) else { return }
        stored = String(decoding: data, as: UTF8.self)
    }

    private func add() {
        pages.append(ScratchPage())
        current = pages.count - 1
        preview = false
        save()
    }

    private func remove(_ i: Int) {
        guard pages.count > 1, pages.indices.contains(i) else { return }
        pages.remove(at: i)
        current = min(current, pages.count - 1)
        save()
    }

    private func export() {
        guard pages.indices.contains(current) else { return }
        let content = pages[current].text
        let panel = NSSavePanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "md") ?? .plainText]
        panel.nameFieldStringValue = (scratchTitle(content) ?? loc("Rascunho")).replacingOccurrences(of: "/", with: "-") + ".md"
        NSApp.activate(ignoringOtherApps: true)
        panel.begin { answer in
            guard answer == .OK, let url = panel.url else { return }
            try? content.write(to: url, atomically: true, encoding: .utf8)
        }
    }
}
