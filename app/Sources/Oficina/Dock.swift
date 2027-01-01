import AppKit
import Carbon.HIToolbox
import Combine
import UniformTypeIdentifiers
import SwiftUI

// MARK: Modelo

struct DockEnv: Codable, Identifiable, Equatable {
    var id: String
    var name: String
    var symbol: String
    var apps: [String]
    /// Nome padrão, que acompanha o idioma do Mac. Some quando a pessoa dá um nome.
    var preset: String?
    /// Tema próprio da estação; sem ele, vale o tema da Dock.
    var theme: String?
    /// Widgets próprios da estação; sem eles, valem os da Dock.
    var widgets: [String]?
    /// Mesa do macOS (1, 2, 3…) ligada à estação: ir para ela troca a Dock (DockSpaces).
    var space: Int?

    var title: String { preset.map(tr) ?? name }
}

private struct DockFile: Codable {
    var environments: [DockEnv]
    var active: Int
}

struct DockApp: Identifiable {
    let id: String
    let name: String
    let icon: NSImage
    let running: Bool
    let pinned: Bool
}

enum DockEdge: String {
    case bottom, left, right
}

/// Aparência que vem dos ajustes de Mesa e Dock do macOS.
struct DockLook: Equatable {
    var autohide = true
    /// Atraso para aparecer (autohide-delay do macOS, se definido; senão 0,1 s).
    var revealDelay: Double = 0.1
    /// Multiplicador da velocidade da animação (autohide-time-modifier).
    var speed: Double = 1
    var tile: CGFloat = 48
    var magnify: CGFloat = 1
    var edge: DockEdge = .bottom
}

/// Ambientes, apps fixados e apps abertos. Tudo muda por eventos do sistema:
/// nada fica verificando em ciclo.
@MainActor
final class DockStore: ObservableObject {
    @Published private(set) var envs: [DockEnv]
    @Published private(set) var active: Int
    @Published private(set) var runningIDs: [String] = []
    /// Com "Só os apps desta Mesa": os apps com janela na Mesa da frente (nil mostra todos).
    @Published private(set) var spaceIDs: Set<String>?
    @Published var usage: UsageData?
    /// Uso do Codex e do OpenCode, lido pelo core.
    @Published var agents: AgentsData?
    var loadAgents: (() -> Void)?
    /// App com o foco do teclado (⌃⌥D); nil fora desse modo.
    @Published var keyFocus: String?
    @Published var look = DockLook() {
        didSet { if look.tile != oldValue.tile || look.magnify != oldValue.magnify { icons.removeAll() } }
    }
    @Published var nudged: String?
    /// Quantas vezes cada app foi aberto pela Dock: muda e o ícone pula (ou pulsa, ou treme).
    @Published var launches: [String: Int] = [:]
    /// A casa da Faísca abre só quando ela está (ou está chegando) em casa.
    @Published var homeOpen = true
    var openChat: () -> Void = {}
    /// A Faísca fala (avisos dos widgets, como o fim do foco).
    var say: (String) -> Void = { _ in }
    var openClipboard: () -> Void = {}
    /// Ícone do pacote escolhido para um app (pelo nome), se houver.
    var packIcon: (_ id: String, _ name: String) -> NSImage? = { _, _ in nil }
    let prefs = DockPrefs()
    let feeds = DockFeeds()
    var onOpen: (String) -> Void = { _ in }
    var onSwitch: (DockEnv) -> Void = { _ in }

    private let file: URL
    private var icons: [String: NSImage] = [:]
    private var names: [String: String] = [:]
    private let finder = "com.apple.finder"
    /// Instalação nova: a Dock acabou de ser montada (mostra o tour).
    private(set) var fresh = false

    init(home: URL) {
        file = home.appendingPathComponent("dock.json")
        if let data = try? Data(contentsOf: file),
           let saved = try? JSONDecoder().decode(DockFile.self, from: data),
           !saved.environments.isEmpty {
            // Dock salva antes dos nomes traduzidos: os padrões passam a acompanhar o idioma.
            envs = saved.environments.map { env in
                var e = env
                if e.preset == nil && ["Trabalho", "Pessoal"].contains(e.name) { e.preset = e.name }
                return e
            }
            active = min(max(saved.active, 0), saved.environments.count - 1)
        } else {
            envs = DockStore.seed()
            active = 0
            save()
            fresh = true
        }
        refreshRunning()
        prefs.stationWidgets = envs[active].widgets.map { $0.compactMap(DockWidget.init(rawValue:)) }
        prefs.onStation = { [weak self] list in
            guard let self else { return }
            self.envs[self.active].widgets = list?.map(\.rawValue)
            self.save()
        }
        let ws = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.didLaunchApplicationNotification, NSWorkspace.didTerminateApplicationNotification,
                     NSWorkspace.activeSpaceDidChangeNotification, NSWorkspace.didActivateApplicationNotification] {
            ws.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshRunning() }
            }
        }
    }

    /// O primeiro ambiente começa com os apps fixados na Dock do macOS.
    private static func seed() -> [DockEnv] {
        var work = ["com.apple.finder"]
        let tiles = UserDefaults(suiteName: "com.apple.dock")?.array(forKey: "persistent-apps") as? [[String: Any]] ?? []
        for tile in tiles {
            if let data = tile["tile-data"] as? [String: Any], let id = data["bundle-identifier"] as? String, !work.contains(id) {
                work.append(id)
            }
        }
        let personal = ["com.apple.finder", "com.apple.Safari", "com.apple.Music", "com.apple.Photos", "com.apple.MobileSMS"]
            .filter { NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0) != nil }
        return [
            DockEnv(id: UUID().uuidString, name: "Trabalho", symbol: "briefcase.fill", apps: work, preset: "Trabalho"),
            DockEnv(id: UUID().uuidString, name: "Pessoal", symbol: "house.fill", apps: personal, preset: "Pessoal"),
        ]
    }

    var current: DockEnv { envs[active] }
    var pinned: [DockApp] { current.apps.map(item) }
    var others: [DockApp] { openHere.map(item) }
    var allIDs: [String] { current.apps + openHere }
    private var openHere: [String] { runningIDs.filter { !current.apps.contains($0) && spaceIDs?.contains($0) ?? true } }

    private func refreshRunning() {
        let mine = Bundle.main.bundleIdentifier
        let ids = NSWorkspace.shared.runningApplications
            .filter { $0.activationPolicy == .regular }
            .compactMap(\.bundleIdentifier)
            .filter { $0 != mine }
        if ids != runningIDs { runningIDs = ids }
        let here = prefs.spaceApps ? Self.appsOnThisSpace() : nil
        if here != spaceIDs { spaceIDs = here }
    }

    /// Apps com janela comum na Mesa da frente (o dono da janela não pede permissão).
    static func appsOnThisSpace() -> Set<String> {
        let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        let pids = Set(list.filter { ($0[kCGWindowLayer as String] as? Int) == 0 }.compactMap { $0[kCGWindowOwnerPID as String] as? pid_t })
        return Set(pids.compactMap { NSRunningApplication(processIdentifier: $0)?.bundleIdentifier })
    }

    /// Liga ou desliga "Só os apps desta Mesa".
    func setSpaceApps(_ on: Bool) {
        prefs.spaceApps = on
        refreshRunning()
    }

    private func item(_ id: String) -> DockApp {
        DockApp(id: id, name: name(id), icon: icon(id), running: runningIDs.contains(id), pinned: current.apps.contains(id))
    }

    private func icon(_ id: String) -> NSImage {
        if let cached = icons[id] { return cached }
        let image: NSImage
        if let own = DockCustomIcons.icon(id) {
            image = own
        } else if let packed = packIcon(id, name(id)) {
            image = packed
        } else if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) {
            image = NSWorkspace.shared.icon(forFile: url.path)
        } else if let app = NSRunningApplication.runningApplications(withBundleIdentifier: id).first, let i = app.icon {
            image = i
        } else {
            image = NSImage(systemSymbolName: "app.dashed", accessibilityDescription: nil) ?? NSImage()
        }
        let small = rasterize(image, points: look.tile * look.magnify)
        icons[id] = small
        return small
    }

    /// Os ícones do sistema trazem versões de até 1024 px. Guarda só um
    /// bitmap do tamanho em que o ícone aparece (ampliado, se houver ampliação).
    private func rasterize(_ image: NSImage, points: CGFloat) -> NSImage {
        let scale = NSScreen.main?.backingScaleFactor ?? 2
        let px = Int((points * scale).rounded())
        guard px > 0, let rep = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
        ) else { return image }
        rep.size = NSSize(width: points, height: points)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        NSGraphicsContext.current?.imageInterpolation = .high
        image.draw(in: NSRect(x: 0, y: 0, width: points, height: points), from: .zero, operation: .copy, fraction: 1)
        NSGraphicsContext.restoreGraphicsState()
        let out = NSImage(size: rep.size)
        out.addRepresentation(rep)
        return out
    }

    func name(_ id: String) -> String {
        if let cached = names[id] { return cached }
        let n = NSRunningApplication.runningApplications(withBundleIdentifier: id).first?.localizedName
            ?? NSWorkspace.shared.urlForApplication(withBundleIdentifier: id).map {
                FileManager.default.displayName(atPath: $0.path).replacingOccurrences(of: ".app", with: "")
            }
            ?? id
        names[id] = n
        return n
    }

    // MARK: Ações

    /// Igual à Dock do macOS: abre, ou traz para frente e reabre a janela.
    func open(_ id: String) {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) else { return }
        // Clicar no app que já está na frente esconde ele.
        if let front = NSWorkspace.shared.frontmostApplication, front.bundleIdentifier == id, UserDefaults.standard.object(forKey: "dockClickHide") as? Bool ?? true {
            front.hide()
            return
        }
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: id)
        running.first?.unhide()
        if running.isEmpty { launches[id, default: 0] += 1 }
        let config = NSWorkspace.OpenConfiguration()
        config.activates = true
        NSWorkspace.shared.openApplication(at: url, configuration: config)
        onOpen(id)
    }

    /// Faz o ícone balançar, como se alguém tivesse cutucado.
    func nudge(_ id: String) {
        nudged = id
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
            if self?.nudged == id { self?.nudged = nil }
        }
    }

    /// Troca de ambiente: esconde o que é só do anterior e mostra o do novo.
    func switchTo(_ index: Int) {
        guard index != active, envs.indices.contains(index) else { return }
        let target = Set(envs[index].apps)
        let leaving = Set(envs[active].apps)
        for app in NSWorkspace.shared.runningApplications where app.activationPolicy == .regular {
            guard let id = app.bundleIdentifier, id != finder, id != Bundle.main.bundleIdentifier else { continue }
            if leaving.contains(id) && !target.contains(id) {
                app.hide()
            } else if target.contains(id) && app.isHidden {
                app.unhide()
            }
        }
        active = index
        save()
        prefs.stationWidgets = envs[index].widgets.map { $0.compactMap(DockWidget.init(rawValue:)) }
        onSwitch(envs[index])
    }

    func pin(_ id: String) {
        guard !envs[active].apps.contains(id) else { return }
        envs[active].apps.append(id)
        save()
    }

    /// Arrastar na Dock: põe o app (fixado ou não) antes de `before`, ou no fim.
    func place(_ id: String, before: String?) {
        guard id != before else { return }
        var apps = envs[active].apps
        apps.removeAll { $0 == id }
        let at = before.flatMap { apps.firstIndex(of: $0) } ?? apps.count
        apps.insert(id, at: at)
        envs[active].apps = apps
        save()
    }

    /// Um app solto na Dock vindo do Finder: o identificador dele, se for um app.
    static func bundleID(_ url: URL) -> String? {
        guard url.pathExtension == "app" else { return nil }
        return Bundle(url: url)?.bundleIdentifier
    }

    func unpin(_ id: String) {
        envs[active].apps.removeAll { $0 == id }
        save()
    }

    func move(_ id: String, to index: Int) {
        guard envs.indices.contains(index), index != active else { return }
        envs[active].apps.removeAll { $0 == id }
        if !envs[index].apps.contains(id) { envs[index].apps.append(id) }
        save()
    }

    func quit(_ id: String) {
        NSRunningApplication.runningApplications(withBundleIdentifier: id).forEach { $0.terminate() }
    }

    func forceQuit(_ id: String) {
        NSRunningApplication.runningApplications(withBundleIdentifier: id).forEach { $0.forceTerminate() }
    }

    func hide(_ id: String) {
        NSRunningApplication.runningApplications(withBundleIdentifier: id).forEach { $0.hide() }
    }

    /// Clique com modificador, como na Dock do macOS: ⌘ mostra no Finder,
    /// ⌥ abre e esconde os outros apps, ⌥⌘ esconde todos os outros.
    func click(_ id: String) {
        let flags = NSEvent.modifierFlags.intersection([.command, .option])
        if flags == .command { reveal(id); return }
        if flags.contains(.option) {
            open(id)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                NSWorkspace.shared.runningApplications.filter { $0.bundleIdentifier != id && $0.activationPolicy == .regular && $0.bundleIdentifier != "com.apple.finder" }.forEach { $0.hide() }
            }
            return
        }
        open(id)
    }

    /// Estação seguinte ou anterior, dando a volta (⌃⌥PageDown e PageUp, roda do mouse na Dock).
    func switchBy(_ step: Int) {
        guard envs.count > 1 else { return }
        switchTo((active + step + envs.count) % envs.count)
    }

    /// Ícone próprio trocado: desenha de novo.
    func refreshIcon(_ id: String) {
        icons[id] = nil
        objectWillChange.send()
    }

    func reveal(_ id: String) {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) else { return }
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    func addEnvironment(_ name: String) {
        let symbols = ["book.fill", "gamecontroller.fill", "paintbrush.fill", "hammer.fill", "music.note", "leaf.fill", "star.fill"]
        envs.append(DockEnv(id: UUID().uuidString, name: name, symbol: symbols[envs.count % symbols.count], apps: [finder]))
        switchTo(envs.count - 1)
        save()
    }

    func renameCurrent(_ name: String) {
        envs[active].name = name
        envs[active].preset = nil
        save()
    }

    func deleteCurrent() {
        guard envs.count > 1 else { return }
        let removed = active
        switchTo(removed == 0 ? 1 : removed - 1)
        envs.remove(at: removed)
        if active > removed { active -= 1 }
        save()
    }

    /// Tema da estação atual (o dela, ou o da Dock).
    func theme(_ prefs: DockPrefs) -> DockTheme {
        current.theme.flatMap(DockTheme.init(rawValue:)) ?? (prefs.seasonal && prefs.theme.family == nil ? DockTheme.season() : nil) ?? prefs.theme
    }

    func setStationTheme(_ theme: DockTheme?) {
        envs[active].theme = theme?.rawValue
        save()
    }

    /// Liga a estação em uso a uma Mesa do macOS (nil desliga). Uma Mesa, uma estação.
    func setStationSpace(_ n: Int?) {
        if let n { for i in envs.indices where envs[i].space == n { envs[i].space = nil } }
        envs[active].space = n
        save()
        spaces.update()
    }

    lazy var spaces = DockSpaces(store: self)

    /// Ícones refeitos (outro pacote de ícones).
    func reloadIcons() {
        icons.removeAll()
        objectWillChange.send()
    }

    private func save() {
        guard let data = try? JSONEncoder().encode(DockFile(environments: envs, active: active)) else { return }
        try? data.write(to: file, options: .atomic)
    }
}

// MARK: Dock do macOS

/// Tira a Dock do macOS do caminho e lê os ajustes de Mesa e Dock.
/// Guarda os valores originais e devolve tudo ao sair.
@MainActor
enum SystemDock {
    /// Domínio de preferências da Dock. Os testes usam outro, e aí a Dock
    /// real não é tocada nem reiniciada.
    private static let testing = ProcessInfo.processInfo.environment["OFICINA_DOCK_DOMAIN"]
    private static let domain = (testing ?? "com.apple.dock") as CFString
    private static let savedKey = testing == nil ? "systemDockOriginal" : "systemDockOriginalTest"

    private static func value(_ key: String) -> Any? {
        CFPreferencesCopyAppValue(key as CFString, domain)
    }

    private static func set(_ key: String, _ v: Any?) {
        CFPreferencesSetAppValue(key as CFString, v as CFPropertyList?, domain)
    }

    private static var replaceKey: String { testing == nil ? "dockReplace" : "dockReplaceTest" }
    /// Ligada por padrão: a Dock da Oficina substitui a do macOS.
    static var replacing: Bool { UserDefaults.standard.object(forKey: replaceKey) as? Bool ?? true }

    /// Ajustes atuais. Enquanto a Oficina substitui a Dock, o "ocultar" que
    /// vale é o que o usuário tinha antes (ou mudou depois).
    static func look() -> DockLook {
        CFPreferencesAppSynchronize(domain)
        var look = DockLook()
        let saved = UserDefaults.standard.dictionary(forKey: savedKey)
        look.autohide = replacing ? (saved?["intent"] as? Bool ?? true) : (value("autohide") as? Bool ?? false)
        let tile = (value("tilesize") as? NSNumber)?.doubleValue ?? 48
        look.tile = CGFloat(min(max(tile, 24), 96))
        // Tamanho próprio da nossa Dock (Ajustes › Tamanho dos ícones); 0 segue o do macOS.
        if let own = UserDefaults.standard.object(forKey: "dockSize") as? Double, own >= 32 { look.tile = CGFloat(min(own, 96)) }
        if value("magnification") as? Bool == true {
            let large = (value("largesize") as? NSNumber)?.doubleValue ?? 128
            look.magnify = max(1, min(CGFloat(large) / look.tile, 2.2))
        }
        look.edge = DockEdge(rawValue: value("orientation") as? String ?? "bottom") ?? .bottom
        // Enquanto a Oficina substitui a Dock, o atraso de verdade fica guardado.
        let delay = replacing ? saved?["delay"] as? Double : (value("autohide-delay") as? NSNumber)?.doubleValue
        look.revealDelay = min(max(delay ?? 0.1, 0), 5)
        let modifier = (value("autohide-time-modifier") as? NSNumber)?.doubleValue ?? 1
        look.speed = min(max(modifier, 0), 5)
        // Só para testes: mantém a Dock à vista.
        if ProcessInfo.processInfo.environment["OFICINA_DOCK_FIXA"] != nil { look.autohide = false }
        if ProcessInfo.processInfo.environment["OFICINA_DOCK_OCULTA"] != nil { look.autohide = true }
        return look
    }

    /// Se alguém desligou o "ocultar" lá nos Ajustes, isso vira a intenção
    /// do usuário para a nossa Dock e a do macOS volta a ficar escondida.
    static func enforce() {
        guard replacing else { return }
        CFPreferencesAppSynchronize(domain)
        let delay = (value("autohide-delay") as? NSNumber)?.doubleValue
        let hidden = value("autohide") as? Bool == true && (delay ?? 0) >= 100
        guard !hidden else { return }
        var saved = UserDefaults.standard.dictionary(forKey: savedKey) ?? [:]
        if saved["autohide"] == nil {
            saved["autohide"] = value("autohide") as? Bool ?? false
        }
        // Atraso mudado (ex.: pelo Terminal) vira o atraso da nossa Dock.
        if let delay, delay < 100 { saved["delay"] = delay }
        if let a = value("autohide") as? Bool { saved["intent"] = a }
        UserDefaults.standard.set(saved, forKey: savedKey)
        hideSystemDock()
    }

    static func enable() {
        CFPreferencesAppSynchronize(domain)
        if UserDefaults.standard.dictionary(forKey: savedKey) == nil {
            var saved: [String: Any] = ["autohide": value("autohide") as? Bool ?? false]
            saved["intent"] = saved["autohide"]
            if let d = value("autohide-delay") as? NSNumber { saved["delay"] = d.doubleValue }
            UserDefaults.standard.set(saved, forKey: savedKey)
        }
        UserDefaults.standard.set(true, forKey: replaceKey)
        hideSystemDock()
    }

    /// Devolve a Dock do macOS como estava. `keepChoice` mantém a preferência
    /// de substituir para a próxima abertura (usado ao sair).
    static func restore(keepChoice: Bool) {
        if !keepChoice { UserDefaults.standard.set(false, forKey: replaceKey) }
        guard let saved = UserDefaults.standard.dictionary(forKey: savedKey) else { return }
        // Volta com a escolha mais recente do usuário, inclusive a feita nos
        // Ajustes enquanto a Oficina estava aberta.
        set("autohide", saved["intent"] as? Bool ?? saved["autohide"] as? Bool ?? false)
        set("autohide-delay", (saved["delay"] as? Double).map { NSNumber(value: $0) })
        CFPreferencesAppSynchronize(domain)
        if keepChoice {
            // A intenção do usuário sobrevive para a próxima abertura.
            UserDefaults.standard.set(["intent": saved["intent"] ?? saved["autohide"] ?? false], forKey: savedKey)
        } else {
            UserDefaults.standard.removeObject(forKey: savedKey)
        }
        restartDock()
    }

    /// Roteiro de verificação: liga, simula uma mudança feita nos Ajustes,
    /// sai e desliga, imprimindo o estado a cada passo.
    static func selfTest() {
        guard testing != nil else { return }
        func state(_ step: String) {
            CFPreferencesAppSynchronize(domain)
            let a = value("autohide").map { "\($0)" } ?? "-"
            let d = value("autohide-delay").map { "\($0)" } ?? "-"
            print("\(step): autohide=\(a) delay=\(d) replacing=\(replacing) intent=\(look().autohide)")
        }
        set("autohide", false); set("autohide-delay", nil); CFPreferencesAppSynchronize(domain)
        UserDefaults.standard.removeObject(forKey: savedKey); UserDefaults.standard.set(false, forKey: replaceKey)
        state("inicio")
        enable(); state("substituindo")
        enforce(); state("enforce sem mudança")
        set("autohide", true); set("autohide-delay", nil); CFPreferencesAppSynchronize(domain)
        enforce(); state("usuario ligou ocultar nos Ajustes")
        restore(keepChoice: true); state("saiu da Oficina")
        enforce(); state("abriu de novo")
        restore(keepChoice: false); state("desligou a substituicao")
        CFPreferencesSetAppValue("autohide" as CFString, nil, domain); CFPreferencesAppSynchronize(domain)
    }

    private static func hideSystemDock() {
        set("autohide", true)
        set("autohide-delay", NSNumber(value: 1000.0))
        CFPreferencesAppSynchronize(domain)
        restartDock()
    }

    private static func restartDock() {
        guard testing == nil else { return }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/killall")
        p.arguments = ["Dock"]
        try? p.run()
    }
}

// MARK: Interface

/// Posição do mouse sobre a Dock. Vem da própria janela: o hover do SwiftUI
/// não funciona em janelas que não estão em foco.
@MainActor
final class DockPointer: ObservableObject {
    @Published var location: CGPoint?
}

private struct IconFrames: PreferenceKey {
    static var defaultValue: [String: CGRect] = [:]
    static func reduce(value: inout [String: CGRect], nextValue: () -> [String: CGRect]) {
        value.merge(nextValue()) { $1 }
    }
}

private struct Glass: NSViewRepresentable {
    var dark = true

    func makeNSView(context: Context) -> NSVisualEffectView {
        let v = NSVisualEffectView()
        v.material = dark ? .hudWindow : .popover
        v.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        v.blendingMode = .behindWindow
        v.state = .active
        return v
    }

    func updateNSView(_ v: NSVisualEffectView, context: Context) {
        v.material = dark ? .hudWindow : .popover
        v.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    }
}

/// Espaço entre os itens: acompanha o tamanho dos ícones.
func dockGap(_ tile: CGFloat) -> CGFloat { max(3, min(8, tile * 0.17)) }

/// Largura da casa: cabe o corpo dela inteiro.
let dockHomeWidth: CGFloat = 60

/// Espaço livre além da barra para o ícone ampliado e o nome do app.
func dockHeadroom(_ look: DockLook) -> CGFloat {
    var base = max(34, look.tile * (look.magnify - 1) + 30)
    // Velas e faíscas sobem acima da barra: a folga cresce para caberem.
    if look.edge == .bottom, let t = UserDefaults.standard.string(forKey: "dockTheme"), t.hasPrefix("magia") || t == "juizo-final" { base = max(base, 52) }
    // O mascote mora na folga de cima: grande, ela cresce para ele caber.
    guard look.edge == .bottom, UserDefaults.standard.string(forKey: "dockPet") != nil else { return base }
    let size = UserDefaults.standard.object(forKey: "dockPetSize") as? Double ?? 1
    return max(base, CGFloat(42 * size * 25 / 34 + 24))
}

struct DockView: View {
    @ObservedObject var store: DockStore
    @ObservedObject var prefs: DockPrefs
    @ObservedObject var pointer: DockPointer
    let askName: (_ title: String, _ initial: String, _ done: @escaping (String) -> Void) -> Void
    let framesChanged: ([String: CGRect]) -> Void
    @State private var frames: [String: CGRect] = [:]
    @State private var wheel = DockSwitchWheel()

    private var look: DockLook { store.look }
    private var theme: DockTheme { store.theme(prefs) }
    private var vertical: Bool { look.edge != .bottom }
    private var headroom: CGFloat { dockHeadroom(look) }
    /// Reflexo dos ícones embaixo deles: nos temas que têm, ou pedido em Ajustar o tema.
    private var reflects: Bool { prefs.reflect == "sim" || (prefs.reflect != "nao" && [.flutuante, .prateleira, .cristal].contains(theme)) }

    /// Ao passar o mouse (Ajustes da Dock): como a Dock do macOS, ampliar
    /// (os vizinhos crescem um pouco), só crescer o ícone, ou nada.
    private func hoverScale(_ id: String) -> CGFloat {
        guard let on = hovered ?? store.keyFocus else { return 1 }
        switch prefs.hover {
        case "nada": return 1
        case "crescer": return on == id ? max(look.magnify, 1.25) : 1
        case "ampliar":
            let order = store.pinned.map(\.id) + store.others.map(\.id)
            guard let a = order.firstIndex(of: on), let b = order.firstIndex(of: id) else { return on == id ? max(look.magnify, 1.6) : 1 }
            let m = max(look.magnify, 1.6) - 1
            return 1 + m * [1, 0.5, 0.18][min(abs(a - b), 2)] * (abs(a - b) > 2 ? 0 : 1)
        default: return on == id ? look.magnify : 1
        }
    }

    /// Recebe o que foi solto na Dock: um ícone da própria Dock (reordena) ou apps do Finder (fixa).
    private func dropApps(_ items: [NSItemProvider], before: String?) -> Bool {
        var took = false
        for item in items {
            if item.canLoadObject(ofClass: NSString.self), !item.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
                took = true
                _ = item.loadObject(ofClass: NSString.self) { text, _ in
                    guard let s = text as? String, s.hasPrefix("oficina-app:") else { return }
                    let id = String(s.dropFirst("oficina-app:".count))
                    DispatchQueue.main.async { store.place(id, before: before) }
                }
            } else if item.canLoadObject(ofClass: URL.self) {
                took = true
                _ = item.loadObject(ofClass: URL.self) { url, _ in
                    guard let url, let id = DockStore.bundleID(url) else { return }
                    DispatchQueue.main.async { store.place(id, before: before) }
                }
            }
        }
        return took
    }

    private var hovered: String? {
        guard let p = pointer.location else { return nil }
        switch look.edge {
        case .bottom:
            guard p.y >= headroom else { return nil }
            return frames.first { $0.value.minX - 4 <= p.x && p.x <= $0.value.maxX + 4 }?.key
        case .left, .right:
            return frames.first { $0.value.minY - 4 <= p.y && p.y <= $0.value.maxY + 4 }?.key
        }
    }

    var body: some View {
        dockContent.environment(\.dockIconStyle, prefs.iconStyle)
    }

    @ViewBuilder private var dockContent: some View {
        let gap = dockGap(look.tile)
        let layout = vertical ? AnyLayout(VStackLayout(spacing: gap)) : AnyLayout(HStackLayout(alignment: .bottom, spacing: gap))
        layout {
            environments.onHover { wheel.overStations = $0 }
            separator
            ForEach(store.pinned) { icon($0) }
            if !store.others.isEmpty {
                separator
                ForEach(store.others) { icon($0) }
            }
            separator
            widgets
        }
        .padding(vertical ? .vertical : .horizontal, 12)
        .padding(vertical ? .horizontal : .vertical, 8)
        // Flutuante: uma folga embaixo para o reflexo dos ícones aparecer.
        .padding(.bottom, reflects && !vertical ? 8 : 0)
        .background(bar)
        // Solto na barra, fora de um ícone: o app vai para o fim da estação.
        .onDrop(of: [.plainText, .fileURL], isTargeted: nil) { dropApps($0, before: nil) }
        .padding(headroomEdge, headroom)
        .overlay { if theme.family == .natal { DockSnow().onAppear { ScreenSnow.shared.update(on: ScreenSnow.wanted) }.onDisappear { ScreenSnow.shared.update(on: false) }.onReceive(DockPower.shared.$saving.dropFirst()) { _ in ScreenSnow.shared.update(on: ScreenSnow.wanted) } } }
        .fixedSize()
        .onHover { wheel.overBar = $0 }
        .onAppear { wheel.start { store.switchBy($0) } }
        .onDisappear { wheel.stop() }
        .coordinateSpace(name: "dock")
        .onPreferenceChange(IconFrames.self) { f in
            frames = f
            framesChanged(f)
        }
        .environment(\.colorScheme, theme.dark ? .dark : .light)
    }

    /// A barra no tema escolhido: vidro do sistema ou cor sólida, contorno e brilho.
    private var bar: some View {
        // Ajustes por cima do tema: cantos, cor da barra e contorno.
        let radius = ["retos": 0.12, "suaves": 0.3, "redondos": 0.62][prefs.corners].map { look.tile * $0 } ?? (theme == .vidroLiquido ? look.tile * 0.62 : 20)
        let glow: Color? = prefs.glow == "sem" ? nil : prefs.glow == "forte" ? theme.accent.opacity(0.6) : theme.glow
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        let garland: Alignment = !vertical ? .top : look.edge == .left ? .trailing : .leading
        let edge: Color = prefs.outline == "fino" ? .gray.opacity(0.45) : prefs.outline == "cor" ? theme.accent : theme.stroke
        return ZStack {
            if theme.glass { Glass(dark: theme.dark) }
            Rectangle().fill(theme.fill)
            if !prefs.barTint.isEmpty && theme != .flutuante && theme != .prateleira {
                Rectangle().fill(petColor(prefs.barTint, coat: []).opacity(theme.glass || theme == .vidroLiquido ? 0.42 : 0.85))
            }
            DockThemeArt(theme: theme, vertical: vertical)
        }
        .clipShape(shape)
        .opacity(prefs.barOpacity)
        .overlay(shape.strokeBorder(edge, lineWidth: [.neon, .canarinho, .foguete, .bengala, .noiteAssombrada, .noiteDeNeve, .juizoFinal, .armadura, .mutante, .galaxia, .ladoSombrio].contains(theme) || theme.magic || prefs.outline == "cor" ? 1.5 : 1))
        .overlay {
            // Magia e Mutante: um segundo contorno, mais escuro, por dentro.
            if theme.magic || theme == .mutante {
                shape.inset(by: 1.5).strokeBorder(theme == .mutante ? Color(red: 0.04, green: 0.1, blue: 0.25) : theme.stroke.opacity(0.45), lineWidth: 1.5)
            }
        }
        .overlay(alignment: .top) { if !vertical { DockThemeFx(theme: theme) } }
        .overlay(alignment: garland) { DockGarland(theme: theme, vertical: vertical) }
        .overlay(alignment: .topLeading) {
            if look.edge == .bottom, let id = prefs.pet, let sp = dockPetTable.first(where: { $0.id == id }) {
                DockPetView(species: sp, coat: prefs.petCoat, size: prefs.petSize, memory: prefs.petMemory, near: prefs.petNear, reading: prefs.petReading, feeds: store.feeds) { prefs.pet = nil }
            }
        }
        .overlay(alignment: .top) {
            // A neve acumula em cima da barra, só com a Dock embaixo.
            if theme.family == .natal && look.edge == .bottom {
                DockSnowCap().frame(height: 52).offset(y: -50)
            }
        }
        .shadow(color: glow ?? .clear, radius: glow == nil ? 0 : prefs.glow == "forte" ? 12 : 8)
    }

    private var headroomEdge: Edge.Set {
        switch look.edge {
        case .bottom: return .top
        case .left: return .trailing
        case .right: return .leading
        }
    }

    private var separator: some View {
        Rectangle()
            .fill(theme.ink.opacity(theme == .flutuante ? 0 : 0.18))
            .frame(width: vertical ? look.tile - 8 : 1, height: vertical ? 1 : look.tile - 8)
            .padding(vertical ? .horizontal : .bottom, 4)
    }

    private var anchor: UnitPoint {
        switch look.edge {
        case .bottom: return .bottom
        case .left: return .leading
        case .right: return .trailing
        }
    }

    private func icon(_ app: DockApp) -> some View {
        let isHovered = hovered == app.id || store.keyFocus == app.id
        let wobble = store.nudged == app.id
        return Button { store.click(app.id) } label: {
            DockStyledIcon(image: app.icon, size: look.tile, style: prefs.iconStyle)
                .background(GeometryReader { g in
                    Color.clear.preference(key: IconFrames.self, value: [app.id: g.frame(in: .named("dock"))])
                })
                .background(alignment: .top) {
                    // Flutuante: sem barra, cada ícone com o reflexo embaixo.
                    if reflects && look.edge == .bottom {
                        Image(nsImage: app.icon).resizable().interpolation(.high)
                            .frame(width: look.tile, height: look.tile)
                            .scaleEffect(x: 1, y: -1)
                            .mask(LinearGradient(colors: [.white.opacity(0.3), .clear], startPoint: .top, endPoint: UnitPoint(x: 0.5, y: 0.35)))
                            .offset(y: look.tile + 1)
                            .allowsHitTesting(false)
                    }
                }
                .scaleEffect(hoverScale(app.id), anchor: anchor)
                .rotationEffect(.degrees(wobble ? 8 : 0), anchor: .bottom)
                .animation(.spring(response: 0.22, dampingFraction: 0.7), value: isHovered)
                .animation(wobble ? .easeInOut(duration: 0.09).repeatCount(5, autoreverses: true) : .default, value: wobble)
                .phaseAnimator([0, 1, 2, 3, 4], trigger: store.launches[app.id] ?? 0) { v, phase in
                    v.offset(launchOffset(phase)).scaleEffect(launchScale(phase)).rotationEffect(.degrees(launchTurn(phase)), anchor: .bottom)
                } animation: { _ in .easeInOut(duration: 0.13) }
        }
        .buttonStyle(.plain)
        // Arrastar para reordenar; soltar um app do Finder em cima fixa ele ali.
        .onDrag {
            DockDragOut.watch(app.id, store: store)
            return NSItemProvider(object: ("oficina-app:" + app.id) as NSString)
        }
        .onDrop(of: [.plainText, .fileURL], isTargeted: nil) { items in dropApps(items, before: app.id) }
        .overlay(alignment: runningDotAlignment) {
            let line = prefs.indicator == "linha"
            Capsule()
                .fill(prefs.indColor == "estacao" ? dockEnvColors[store.active % dockEnvColors.count] : theme.ink.opacity(0.85))
                .frame(width: line && !vertical ? 14 : 4, height: line && vertical ? 14 : line ? 3 : 4)
                .offset(runningDotOffset)
                .opacity(app.running ? 1 : 0)
        }
        .overlay(alignment: labelAlignment) {
            if isHovered {
                Text(app.name)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(.white)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(Color.black.opacity(0.75), in: Capsule())
                    .fixedSize()
                    .offset(labelOffset)
                    .allowsHitTesting(false)
            }
        }
        .accessibilityLabel(app.running ? "\(app.name), aberto" : app.name)
        .contextMenu { menu(for: app) }
    }

    /// Os quadros da animação ao abrir (o "pular" sobe para longe da borda).
    private func launchOffset(_ phase: Int) -> CGSize {
        guard prefs.launch == "pular" else { return .zero }
        let h = [0, 0.5, 0, 0.12, 0][phase] * look.tile
        switch look.edge {
        case .bottom: return CGSize(width: 0, height: -h)
        case .left: return CGSize(width: h, height: 0)
        case .right: return CGSize(width: -h, height: 0)
        }
    }

    private func launchScale(_ phase: Int) -> CGFloat {
        prefs.launch == "pulsar" ? [1, 1.14, 1, 1.14, 1][phase] : 1
    }

    private func launchTurn(_ phase: Int) -> Double {
        prefs.launch == "tremer" ? [0, -10, 9, -6, 0][phase] : 0
    }

    private var runningDotAlignment: Alignment {
        look.edge == .bottom ? .bottom : look.edge == .left ? .leading : .trailing
    }

    private var runningDotOffset: CGSize {
        switch look.edge {
        case .bottom: return CGSize(width: 0, height: 6)
        case .left: return CGSize(width: -6, height: 0)
        case .right: return CGSize(width: 6, height: 0)
        }
    }

    private var labelAlignment: Alignment {
        look.edge == .bottom ? .top : look.edge == .left ? .trailing : .leading
    }

    private var labelOffset: CGSize {
        let lift = look.tile * look.magnify - look.tile + 26
        switch look.edge {
        case .bottom: return CGSize(width: 0, height: -lift)
        case .left: return CGSize(width: lift + 20, height: 0)
        case .right: return CGSize(width: -lift - 20, height: 0)
        }
    }

    @ViewBuilder private func menu(for app: DockApp) -> some View {
        if app.pinned {
            Button(tr("Remover de %@", store.current.title)) { store.unpin(app.id) }
            if store.envs.count > 1 {
                Menu(tr("Mover para")) {
                    ForEach(Array(store.envs.enumerated()), id: \.element.id) { i, env in
                        if i != store.active { Button(env.title) { store.move(app.id, to: i) } }
                    }
                }
            }
        } else {
            Button(tr("Fixar em %@", store.current.title)) { store.pin(app.id) }
        }
        Menu(tr("Ícone próprio")) {
            Button(tr("Letras e cor…")) { if DockCustomIcons.letters(for: app.id, name: app.name) { store.refreshIcon(app.id) } }
            Button(tr("Escolher imagem…")) { if DockCustomIcons.chooseImage(for: app.id) { store.refreshIcon(app.id) } }
            if DockCustomIcons.has(app.id) {
                Button(tr("Voltar ao original")) { DockCustomIcons.reset(app.id); store.refreshIcon(app.id) }
            }
        }
        Divider()
        Button(tr("Mostrar no Finder")) { store.reveal(app.id) }
        if app.running {
            Button(tr("Ocultar")) { store.hide(app.id) }
            Button(tr("Sair")) { store.quit(app.id) }
            Button(tr("Forçar encerramento")) { store.forceQuit(app.id) }
        }
    }

    private func renameStation() {
        askName(tr("Renomear estação"), store.current.title) { store.renameCurrent($0) }
    }

    private var environments: some View {
        VStack(spacing: 3) {
            let stack = vertical ? AnyLayout(VStackLayout(spacing: 2)) : AnyLayout(HStackLayout(spacing: 2))
            stack {
                ForEach(Array(store.envs.enumerated()), id: \.element.id) { i, env in
                    Button { store.switchTo(i) } label: {
                        Image(systemName: env.symbol)
                            .font(.system(size: 13, weight: .semibold))
                            .frame(width: 26, height: 26)
                            .background(i == store.active ? theme.ink.opacity(0.18) : Color.clear, in: Circle())
                            .foregroundStyle(i == store.active ? theme.ink : theme.ink.opacity(0.55))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(tr("Estação %@", env.title))
                    .accessibilityAddTraits(i == store.active ? .isSelected : [])
                    .help(env.title)
                }
            }
            if !vertical {
                Button(store.current.title, action: renameStation)
                    .buttonStyle(.plain)
                    .font(.system(size: 10, weight: .medium))
                    .foregroundStyle(theme.ink.opacity(0.7))
                    .help(tr("Renomear %@…", store.current.title))
            }
        }
        .padding(.bottom, 2)
        .contextMenu {
            Button(tr("Nova estação…")) {
                askName(tr("Nova estação"), "") { store.addEnvironment($0) }
            }
            Button(tr("Renomear %@…", store.current.title), action: renameStation)
            if store.envs.count > 1 {
                Divider()
                Button(tr("Apagar %@", store.current.title)) { store.deleteCurrent() }
            }
        }
    }

    private var widgets: some View {
        let gap = dockGap(look.tile)
        let stack = vertical ? AnyLayout(VStackLayout(spacing: gap)) : AnyLayout(HStackLayout(alignment: .bottom, spacing: gap))
        return stack {
            DockWidgetsRow(store: store, prefs: prefs, feeds: store.feeds, vertical: vertical, askName: askName)
            // A casa da Faísca: ela mesma senta aqui quando está na Dock.
            if !vertical {
                Color.clear
                    .frame(width: store.homeOpen ? dockHomeWidth : 0, height: look.tile)
                    .animation(.easeInOut(duration: 0.25), value: store.homeOpen)
                    .accessibilityLabel(tr("Casa da Faísca"))
            }
        }
        .frame(minHeight: vertical ? nil : look.tile)
        .contextMenu { DockWidgetsRow(store: store, prefs: prefs, feeds: store.feeds, vertical: vertical, askName: askName).settingsMenu }
    }
}

// MARK: Janela

final class TrackingHost<Content: View>: NSHostingView<Content> {
    var onHover: ((Bool) -> Void)?
    var onMove: ((CGPoint?) -> Void)?
    var onDown: (() -> Void)?
    private var area: NSTrackingArea?

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let area { removeTrackingArea(area) }
        let a = NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self)
        addTrackingArea(a)
        area = a
    }

    private func point(_ event: NSEvent) -> CGPoint {
        let p = convert(event.locationInWindow, from: nil)
        return isFlipped ? p : CGPoint(x: p.x, y: bounds.height - p.y)
    }

    override func mouseEntered(with event: NSEvent) {
        onHover?(true)
        onMove?(point(event))
    }

    override func mouseMoved(with event: NSEvent) { onMove?(point(event)) }

    override func mouseExited(with event: NSEvent) {
        onHover?(false)
        onMove?(nil)
    }

    override func mouseDown(with event: NSEvent) {
        onDown?()
        super.mouseDown(with: event)
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

@MainActor
final class DockController {
    let store: DockStore
    private let pointer = DockPointer()
    private let panel: DockKeyPanel
    private let host: TrackingHost<DockView>
    private let container = NSView()
    private let edge: NSPanel
    private var shown = true {
        didSet {
            if shown != oldValue { syncWidgets() }
            if !shown { peek.hide() }
        }
    }
    private let peek = DockPeek()
    private var dropZone: DockDropZone?
    private var focusTimer: Timer?
    private lazy var focusFollow = DockFocusFollow(store: store)
    private var focusAt: Date?
    private var timerTimer: Timer?
    private var timerAt: Date?
    private var reminderTimer: Timer?
    /// Para onde a Dock vai. Tudo que a Faísca consulta usa o destino, não o
    /// quadro no meio de uma animação.
    private var target = NSRect.zero
    private var watch: Timer?
    private var frames: [String: CGRect] = [:]
    private var bag = Set<AnyCancellable>()
    /// Algo que segura a Dock aberta (ex.: a Faísca sendo arrastada ou em cima dela).
    var keepOpen: () -> Bool = { false }

    /// Avisa para onde a Dock vai (quadro final), em quanto tempo e com que curva.
    var onLayout: (NSRect, Double, CAMediaTimingFunction?) -> Void = { _, _, _ in }

    var enabled: Bool {
        get { UserDefaults.standard.object(forKey: "dockEnabled") as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: "dockEnabled"); apply() }
    }

    private let mirrors = DockMirrors()
    private let askName: (String, String, @escaping (String) -> Void) -> Void

    init(store: DockStore, askName: @escaping (String, String, @escaping (String) -> Void) -> Void) {
        self.store = store
        self.askName = askName
        panel = DockKeyPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenNone]
        let relay = FrameRelay()
        host = TrackingHost(rootView: DockView(store: store, prefs: store.prefs, pointer: pointer, askName: askName, framesChanged: { relay.send($0) }))
        // O conteúdo fica dentro de um contêiner: quem desliza é o contêiner
        // (sublayerTransform), que o AppKit não mexe.
        container.wantsLayer = true
        host.autoresizingMask = [.width, .height]
        container.addSubview(host)
        panel.contentView = container

        // Faixa quase invisível na borda que revela a Dock oculta.
        edge = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        edge.isOpaque = false
        edge.backgroundColor = NSColor(white: 1, alpha: 0.004)
        edge.hasShadow = false
        edge.level = .floating
        edge.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
        let edgeView = TrackingHost(rootView: Color.clear)
        edge.contentView = edgeView

        relay.receive = { [weak self] f in self?.frames = f }
        dropZone = DockDropZone(prefs: store.prefs) { [weak self] in self?.enabled ?? false }
        DockIconPacks.shared.select(store.prefs.iconPack)
        store.packIcon = { id, name in DockIconPacks.shared.icon(id: id, name: name) }
        store.look = SystemDock.look()
        systemTile = store.look.tile
        shown = !store.look.autohide
        host.onMove = { [weak self] p in
            if self?.pointer.location != p { self?.pointer.location = p }
            self?.updatePeek(p)
        }
        host.onDown = { [weak self] in self?.peek.hide() }
        peek.allowed = { [weak store] in store?.prefs.previews ?? false }
        edgeView.onHover = { [weak self] inside in
            if inside { self?.scheduleReveal() } else { self?.pendingReveal?.invalidate() }
        }
        NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.layout(animated: false) }
        }
        store.objectWillChange.sink { [weak self] _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.layout(animated: false) } }
        }.store(in: &bag)
        // Tema, widgets e o que eles mostram mudam o tamanho da barra.
        store.prefs.objectWillChange.merge(with: store.feeds.objectWillChange).sink { [weak self] _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.layout(animated: false) } }
        }.store(in: &bag)
        store.prefs.objectWillChange.sink { [weak self] _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.syncWidgets() } }
        }.store(in: &bag)
        store.prefs.$size.dropFirst().removeDuplicates().sink { [weak self] _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.syncSystemSettings() } }
        }.store(in: &bag)
        // Ao sair dos Ajustes do sistema, relê Mesa e Dock.
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didDeactivateApplicationNotification, object: nil, queue: .main) { [weak self] note in
            let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
            guard let id = app?.bundleIdentifier, id == "com.apple.systempreferences" || id == "com.apple.Settings" else { return }
            MainActor.assumeIsolated { self?.syncSystemSettings() }
        }
        if SystemDock.replacing { SystemDock.enforce() }
        apply()
        syncWidgets()
        galleryFromEnv()
        // Instalação nova: o tour, uma vez (OFICINA_TOUR força, para os prints do CI).
        if store.fresh || ProcessInfo.processInfo.environment["OFICINA_TOUR"] != nil {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    self.tour.start(above: self.panel.frame)
                }
            }
        }
    }

    private let tour = DockTour()

    /// Para os prints do CI: instala e liga um pacote da galeria ao abrir.
    private func galleryFromEnv() {
        guard let name = ProcessInfo.processInfo.environment["OFICINA_GALERIA"] else { return }
        Task { [weak self] in
            // O núcleo pode ainda estar subindo: tenta por até 15 s.
            var n = 0
            for _ in 0..<15 {
                n = await DockIconPacks.install(name)
                if n > 0 { break }
                try? await Task.sleep(nanoseconds: 1_000_000_000)
            }
            print("galeria \(name): \(n) ícones")
            guard let self, n > 0 else { return }
            self.store.prefs.iconPack = name
            DockIconPacks.shared.select(name)
            self.store.reloadIcons()
        }
    }

    /// O próximo lembrete: na hora, a Faísca fala e ele sai da lista.
    private func scheduleReminder() {
        reminderTimer?.invalidate()
        reminderTimer = nil
        guard let next = store.prefs.reminders.min(by: { $0.at < $1.at }) else { return }
        let t = Timer(fire: max(next.at, Date().addingTimeInterval(1)), interval: 0, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.store.prefs.reminders.removeAll { $0.id == next.id }
                self.store.say(tr("Lembrete: %@", next.text))
            }
        }
        t.tolerance = 2
        RunLoop.main.add(t, forMode: .common)
        reminderTimer = t
    }

    /// Liga as medidas dos widgets que estão na Dock (só com ela à vista) e o
    /// aviso do fim do foco.
    private func syncWidgets() {
        let prefs = store.prefs
        // O mascote anda conforme o processador: mede mesmo sem o widget Sistema.
        store.feeds.sync(widgets: prefs.shownWidgets + (prefs.pet != nil && !prefs.shownWidgets.contains(.sistema) ? [.sistema] : []), city: prefs.city, visible: enabled && shown)
        scheduleReminder()
        scheduleTimer()
        focusFollow.update(on: prefs.followFocus && enabled)
        store.spaces.update()
        guard prefs.focusEnd != focusAt else { return }
        focusAt = prefs.focusEnd
        focusTimer?.invalidate()
        focusTimer = nil
        guard let end = prefs.focusEnd, end > Date() else { return }
        let t = Timer(fire: end, interval: 0, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                let prefs = self.store.prefs
                prefs.focusEnd = nil
                guard let done = prefs.pomodoro else {
                    self.store.say(tr("Fim do foco! Que tal uma pausa de 5 minutos?"))
                    return
                }
                // Pomodoro: foco → pausa (longa a cada 4) → foco…
                if prefs.focusPause {
                    prefs.focusPause = false
                    prefs.focusMinutes = 25
                    self.store.say(tr("A pausa acabou. Mais 25 minutos de foco!"))
                } else {
                    prefs.pomodoro = done + 1
                    prefs.focusPause = true
                    prefs.focusMinutes = (done + 1) % 4 == 0 ? 15 : 5
                    self.store.say((done + 1) % 4 == 0 ? tr("Quatro focos! Pausa longa de 15 minutos.") : tr("Fim do foco! Pausa de 5 minutos."))
                }
                prefs.focusEnd = Date().addingTimeInterval(TimeInterval(prefs.focusMinutes * 60))
            }
        }
        t.tolerance = 2
        RunLoop.main.add(t, forMode: .common)
        focusTimer = t
    }

    /// O fim do temporizador: a Faísca avisa.
    private func scheduleTimer() {
        let prefs = store.prefs
        guard prefs.timerEnd != timerAt else { return }
        timerAt = prefs.timerEnd
        timerTimer?.invalidate()
        timerTimer = nil
        guard let end = prefs.timerEnd, end > Date() else { return }
        let t = Timer(fire: end, interval: 0, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                let m = self.store.prefs.timerMinutes
                self.store.prefs.timerEnd = nil
                self.store.say(tr("Deu o tempo! O temporizador de %@ min acabou.", "\(m)"))
            }
        }
        t.tolerance = 1
        RunLoop.main.add(t, forMode: .common)
        timerTimer = t
    }

    /// Relê os ajustes de Mesa e Dock e aplica na nossa Dock.
    func syncSystemSettings() {
        SystemDock.enforce()
        let look = SystemDock.look()
        let tileChanged = look.tile != systemTile
        systemTile = look.tile
        // O tamanho encolhido para caber não conta como mudança dos Ajustes.
        var fitted = look
        fitted.tile = store.look.tile
        guard tileChanged || fitted != store.look else { return }
        store.look = look
        shown = !look.autohide
        layout(animated: false)
    }

    var replacingSystemDock: Bool {
        get { SystemDock.replacing }
        set {
            if newValue { SystemDock.enable() } else { SystemDock.restore(keepChoice: false) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in self?.syncSystemSettings() }
        }
    }

    /// Topo da barra (embaixo) e sua faixa horizontal, em coordenadas da tela.
    var shelf: (y: CGFloat, x: ClosedRange<CGFloat>)? {
        guard enabled, shown, store.look.edge == .bottom else { return nil }
        let f = target
        let barHeight = f.height - dockHeadroom(store.look)
        return (f.minY + barHeight, (f.minX + 6)...(f.maxX - 6))
    }

    /// A Dock está à vista agora?
    var visible: Bool { enabled && shown }

    /// Quadro da Faísca sentada na casa, para um quadro da Dock. A casa é o
    /// último item, antes da margem. Com a Dock recolhida, fica fora da tela.
    func petHome(for dock: NSRect) -> NSRect? {
        guard enabled, store.look.edge == .bottom else { return nil }
        let midX = dock.maxX - 12 - dockHomeWidth / 2
        return NSRect(x: midX - 42, y: dock.minY + 4, width: 84, height: 88)
    }

    var petHome: NSRect? { petHome(for: target) }

    var frame: NSRect { target }

    /// O app sob o mouse ganha a prévia das janelas (se ligada e permitida).
    private func updatePeek(_ p: CGPoint?) {
        let edge = store.look.edge
        let id: String? = p.flatMap { p in
            guard shown else { return nil }
            switch edge {
            case .bottom:
                guard p.y >= dockHeadroom(store.look) else { return nil }
                return frames.first { $0.value.minX - 4 <= p.x && p.x <= $0.value.maxX + 4 }?.key
            case .left, .right:
                return frames.first { $0.value.minY - 4 <= p.y && p.y <= $0.value.maxY + 4 }?.key
            }
        }
        let r = id.flatMap { frames[$0] } ?? .zero
        let anchor = NSRect(x: target.minX + r.minX, y: target.maxY - r.maxY, width: r.width, height: r.height)
        peek.hover(id, running: id.map { store.runningIDs.contains($0) } ?? false, anchor: anchor, edge: edge)
    }

    /// Centro do ícone em coordenadas da tela.
    func iconX(_ id: String) -> CGFloat? {
        guard enabled, shown, store.look.edge == .bottom, let r = frames[id] else { return nil }
        return target.minX + r.midX
    }

    private func apply() {
        if enabled {
            panel.orderFrontRegardless()
            layout(animated: false)
        } else {
            panel.orderOut(nil)
            edge.orderOut(nil)
            onLayout(panel.frame, 0, nil)
        }
    }

    private var screen: NSScreen { NSScreen.screens.first ?? NSScreen.main! }

    private var slideToken = 0
    /// Subida suave, quase sem freio no fim; descida que acelera.
    private let showCurve = CAMediaTimingFunction(controlPoints: 0.16, 0.9, 0.3, 1)
    private let hideCurve = CAMediaTimingFunction(controlPoints: 0.5, 0, 0.8, 0.4)

    /// Tamanho dos ícones nos Ajustes do macOS; a barra pode usar menos para caber.
    private var systemTile: CGFloat = 48

    /// A barra cabe na tela: os ícones encolhem (até 16 pt, como na Dock do macOS) e voltam ao
    /// tamanho dos Ajustes quando sobra espaço. Muda o tamanho e devolve true;
    /// a mudança pede outro layout.
    private func fit(_ size: NSSize) -> Bool {
        let s = screen.visibleFrame
        let vertical = store.look.edge != .bottom
        let avail = (vertical ? s.height : s.width) - 16
        let length = vertical ? size.height : size.width
        let tile = store.look.tile
        guard length > 0 else { return false }
        var next = tile
        if length > avail {
            next = max(16, floor(tile * avail / length))
        } else if tile < systemTile {
            // Folga de 5% para não ficar indo e voltando.
            let room = floor(tile * avail * 0.95 / length)
            if room >= tile + 2 { next = min(systemTile, room) }
        }
        guard next != tile else { return false }
        store.look.tile = next
        return true
    }

    private func layout(animated: Bool) {
        guard enabled else { return }
        syncSmart()
        // "Ocultar em: só nos outros": a principal fica sempre à mostra.
        if !shown && mainStays { shown = true }
        host.layoutSubtreeIfNeeded()
        let size = host.fittingSize
        if fit(size) { return }
        let s = screen.frame
        let gap: CGFloat = 6
        let shownFrame: NSRect
        let hiddenFrame: NSRect
        switch store.look.edge {
        case .bottom:
            shownFrame = NSRect(x: s.midX - size.width / 2, y: s.minY + gap, width: size.width, height: size.height)
            hiddenFrame = shownFrame.offsetBy(dx: 0, dy: -(size.height + gap + 2))
        case .left:
            shownFrame = NSRect(x: s.minX + gap, y: s.midY - size.height / 2, width: size.width, height: size.height)
            hiddenFrame = shownFrame.offsetBy(dx: -(size.width + gap + 2), dy: 0)
        case .right:
            shownFrame = NSRect(x: s.maxX - size.width - gap, y: s.midY - size.height / 2, width: size.width, height: size.height)
            hiddenFrame = shownFrame.offsetBy(dx: size.width + gap + 2, dy: 0)
        }
        let target = shown ? shownFrame : hiddenFrame
        self.target = target
        slideToken += 1
        let token = slideToken

        // A janela nunca sai do lugar (mover uma janela para dentro da tela
        // custa quadros e dá tranco). Escondida, o conteúdo fica deslocado
        // para fora e a janela deixa os cliques passarem.
        panel.setFrame(shownFrame, display: true)
        container.frame = NSRect(origin: .zero, size: shownFrame.size)
        guard let layer = container.layer else { return }
        let away = CATransform3DMakeTranslation(hiddenFrame.minX - shownFrame.minX, hiddenFrame.minY - shownFrame.minY, 0)
        let goal = shown ? CATransform3DIdentity : away
        let current = layer.presentation()?.sublayerTransform ?? layer.sublayerTransform
        layer.removeAnimation(forKey: "slide")
        if shown { panel.ignoresMouseEvents = false }

        var duration = 0.0
        var curve: CAMediaTimingFunction?
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.sublayerTransform = goal
        if animated && !CATransform3DEqualToTransform(current, goal) {
            let anim = CABasicAnimation(keyPath: "sublayerTransform")
            anim.fromValue = NSValue(caTransform3D: current)
            anim.toValue = NSValue(caTransform3D: goal)
            anim.duration = (shown ? 0.28 : 0.22) * max(store.look.speed, 0.05)
            anim.timingFunction = shown ? showCurve : hideCurve
            duration = anim.duration
            curve = anim.timingFunction
            CATransaction.setCompletionBlock { [weak self] in
                MainActor.assumeIsolated {
                    guard let self, self.slideToken == token, !self.shown else { return }
                    self.panel.ignoresMouseEvents = true
                }
            }
            layer.add(anim, forKey: "slide")
        } else if !shown {
            panel.ignoresMouseEvents = true
        }
        CATransaction.commit()
        onLayout(target, duration, curve)
        // O mascote fica na beirada da tela: sobe o que a barra desceu, menos a altura dela.
        let stays = store.look.edge == .bottom && store.prefs.pet != nil && store.prefs.petStays && !shown
        DockPetModel.shared.dock(lift: stays ? dockHeadroom(store.look) + 8 : 0, duration: animated ? duration : 0, showing: shown)

        if store.look.autohide && !shown {
            let strip: NSRect
            switch store.look.edge {
            case .bottom: strip = NSRect(x: target.minX, y: s.minY, width: target.width, height: 3)
            case .left: strip = NSRect(x: s.minX, y: target.minY, width: 3, height: target.height)
            case .right: strip = NSRect(x: s.maxX - 3, y: target.minY, width: 3, height: target.height)
            }
            edge.setFrame(strip, display: false)
            edge.orderFrontRegardless()
        } else {
            edge.orderOut(nil)
        }
        // À mostra com ocultação ligada, sempre há quem confira se o mouse saiu,
        // venha a Dock de onde vier.
        if store.look.autohide && shown && !(watch?.isValid ?? false) {
            startWatching()
        }
        mirrors.reveal = { [weak self] in self?.revealNow() }
        let hideOn = store.prefs.allScreens ? store.prefs.hideOn : ""
        mirrors.sync(store: store, askName: askName, on: store.prefs.allScreens, shown: shown || hideOn == "principal", own: store.look.autohide && hideOn == "outros")
    }

    /// Com "Em todos os monitores" e "Ocultar em: só nos outros", a principal não some.
    private var mainStays: Bool {
        store.look.autohide && store.prefs.allScreens && store.prefs.hideOn == "outros" && NSScreen.screens.count > 1
    }

    /// Como na Dock do macOS: vale a barra (mais a fresta até a borda). O
    /// espaço acima só conta com ampliação ligada, onde os ícones crescem.
    private var hotZone: NSRect {
        let f = panel.frame
        let s = screen.frame
        let extra = store.look.magnify > 1 ? dockHeadroom(store.look) : 4
        let bar = dockHeadroom(store.look)
        switch store.look.edge {
        case .bottom: return NSRect(x: f.minX, y: s.minY, width: f.width, height: f.maxY - bar + extra - s.minY)
        case .left: return NSRect(x: s.minX, y: f.minY, width: f.maxX - bar + extra - s.minX, height: f.height)
        case .right: return NSRect(x: f.minX + bar - extra, y: f.minY, width: s.maxX - f.minX - bar + extra, height: f.height)
        }
    }

    private var pendingReveal: Timer?

    /// Espera o atraso de "mostrar" do macOS com o mouse na borda.
    private func scheduleReveal() {
        pendingReveal?.invalidate()
        let delay = store.look.revealDelay
        guard delay > 0.01 else {
            reveal()
            return
        }
        let t = Timer(timeInterval: delay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.reveal() }
        }
        RunLoop.main.add(t, forMode: .common)
        pendingReveal = t
    }

    // MARK: Teclado

    private var keyMonitor: Any?
    private var keyResign: NSObjectProtocol?
    private var keyPrevious: NSRunningApplication?

    private var keyIDs: [String] { (store.pinned + store.others).map(\.id) }

    /// ⌃⌥D leva o foco para a Dock: as setas andam pelos apps, Return ou
    /// Espaço abrem e Esc sai (de volta ao app de antes).
    func focusByKeyboard() {
        guard enabled else { return }
        if keyMonitor != nil { endKeyboard(); return }
        guard let first = keyIDs.first else { return }
        keyPrevious = NSWorkspace.shared.frontmostApplication
        pendingReveal?.invalidate()
        if store.look.autohide, !shown {
            shown = true
            layout(animated: true)
        }
        store.keyFocus = store.pinned.first { $0.running }?.id ?? first
        panel.keyable = true
        NSApp.activate(ignoringOtherApps: true)
        panel.makeKeyAndOrderFront(nil)
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in
            MainActor.assumeIsolated { (self?.handleKey(e) ?? false) ? nil : e }
        }
        // Clicou em outro lugar: sai do modo sem roubar o foco de volta.
        keyResign = NotificationCenter.default.addObserver(forName: NSWindow.didResignKeyNotification, object: panel, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.endKeyboard(restore: false) }
        }
    }

    private func handleKey(_ e: NSEvent) -> Bool {
        let ids = keyIDs
        guard !ids.isEmpty else { endKeyboard(); return true }
        var i = store.keyFocus.flatMap { ids.firstIndex(of: $0) } ?? 0
        let back = store.look.edge == .bottom ? kVK_LeftArrow : kVK_UpArrow
        let next = store.look.edge == .bottom ? kVK_RightArrow : kVK_DownArrow
        switch Int(e.keyCode) {
        case back: i = (i - 1 + ids.count) % ids.count
        case next: i = (i + 1) % ids.count
        case kVK_Home: i = 0
        case kVK_End: i = ids.count - 1
        case kVK_Return, kVK_Space, kVK_ANSI_KeypadEnter:
            let id = ids[i]
            endKeyboard(restore: false)
            store.open(id)
            return true
        case kVK_Escape:
            endKeyboard()
            return true
        default:
            return true
        }
        store.keyFocus = ids[i]
        return true
    }

    func endKeyboard(restore: Bool = true) {
        guard keyMonitor != nil else { return }
        if let m = keyMonitor { NSEvent.removeMonitor(m) }
        if let o = keyResign { NotificationCenter.default.removeObserver(o) }
        keyMonitor = nil
        keyResign = nil
        store.keyFocus = nil
        panel.keyable = false
        if panel.isKeyWindow { panel.resignKey() }
        if restore { keyPrevious?.activate() }
        keyPrevious = nil
        if store.look.autohide, shown { startWatching() }
    }

    // MARK: Ocultar quando uma janela encosta

    private var smartTimer: Timer?
    private var windowClear = false
    private var shownZone: NSRect?

    /// Liga ou desliga a olhada nas janelas (uma vez por segundo, só com a opção ligada).
    private func syncSmart() {
        let on = store.look.autohide && store.prefs.smartHide
        if on, smartTimer == nil {
            let t = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.smartTick() }
            }
            t.tolerance = 0.3
            RunLoop.main.add(t, forMode: .common)
            smartTimer = t
            smartTick()
        } else if !on, let t = smartTimer {
            t.invalidate()
            smartTimer = nil
            windowClear = false
        }
    }

    private func smartTick() {
        if shown { shownZone = hotZone }
        let s = screen.frame
        let zone = shownZone ?? NSRect(x: panel.frame.minX, y: s.minY, width: panel.frame.width, height: dockHeadroom(store.look))
        windowClear = !Self.windowTouches(zone, screenHeight: NSScreen.screens.first?.frame.height ?? s.height)
        if windowClear && !shown { reveal() }
    }

    /// Alguma janela comum de outro app (camada 0, na tela) encosta na área. Só lê os limites: não pede permissão de gravação.
    static func windowTouches(_ zone: NSRect, screenHeight: CGFloat) -> Bool {
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else { return false }
        let me = ProcessInfo.processInfo.processIdentifier
        for w in list {
            guard (w[kCGWindowLayer as String] as? Int) == 0,
                  (w[kCGWindowOwnerPID as String] as? Int32) != me,
                  let b = w[kCGWindowBounds as String] as? NSDictionary,
                  let r = CGRect(dictionaryRepresentation: b as CFDictionary) else { continue }
            // Os limites vêm com a origem no alto da tela principal; o AppKit conta de baixo.
            if NSRect(x: r.minX, y: screenHeight - r.maxY, width: r.width, height: r.height).intersects(zone) { return true }
        }
        return false
    }

    /// Abre na hora, sem o atraso (ex.: arrastando a Faísca até a borda).
    func revealNow() {
        pendingReveal?.invalidate()
        reveal()
    }

    private func reveal() {
        guard store.look.autohide, !shown else { return }
        shown = true
        layout(animated: true)
    }

    /// Enquanto a Dock está revelada, verifica de vez em quando se o mouse
    /// saiu dela. Escondida ou fixa, nada roda.
    /// Desde quando o mouse está fora da Dock (para o atraso de ocultar).
    private var outSince: Date?

    private func startWatching() {
        watch?.invalidate()
        // Rápido o bastante para sumir na hora; só roda com a Dock à mostra.
        let t = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkHide() }
        }
        // Modo padrão: não roda com um menu de contexto aberto.
        RunLoop.main.add(t, forMode: .default)
        watch = t
    }

    private func checkHide() {
        guard store.look.autohide, shown else {
            watch?.invalidate()
            return
        }
        // Com o botão pressionado (clique ou arraste) ou com a Faísca em cima
        // da Dock, ela não some.
        if hotZone.contains(NSEvent.mouseLocation) || NSEvent.pressedMouseButtons != 0 || keepOpen() || store.keyFocus != nil { outSince = nil; return }
        // "Quando uma janela encosta": sem janela sobre a barra, ela fica.
        if store.prefs.smartHide && windowClear { outSince = nil; return }
        if mirrors.contains(NSEvent.mouseLocation) || mainStays { outSince = nil; return }
        // Mouse fora: some depois do atraso escolhido (na hora, como a Dock do macOS).
        let since = outSince ?? Date()
        outSince = since
        if Date().timeIntervalSince(since) < store.prefs.hideDelay { return }
        outSince = nil
        watch?.invalidate()
        shown = false
        layout(animated: true)
    }
}

/// Arrastar um app para longe da Dock e soltar tira ele da Dock, com a fumacinha
/// do macOS. Enquanto o botão está pressionado, um relógio leve (só durante o
/// arrasto) espera soltar; soltar perto da barra (reordenar, Lixeira) não conta.
@MainActor
enum DockDragOut {
    private static var timer: Timer?

    static func watch(_ id: String, store: DockStore) {
        timer?.invalidate()
        let t = Timer(timeInterval: 0.05, repeats: true) { _ in
            MainActor.assumeIsolated {
                guard NSEvent.pressedMouseButtons == 0 else { return }
                timer?.invalidate()
                timer = nil
                let p = NSEvent.mouseLocation
                guard let bar = NSApp.windows.first(where: { $0 is DockKeyPanel && $0.isVisible })?.frame,
                      !bar.insetBy(dx: -24, dy: -48).contains(p),
                      id != "com.apple.finder", store.current.apps.contains(id) else { return }
                store.unpin(id)
                NSAnimationEffect.poof.show(centeredAt: p, size: NSSize(width: 48, height: 48))
            }
        }
        // Modo comum: o arrasto roda o laço de eventos no modo de acompanhamento.
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }
}

/// O painel da Dock só aceita o teclado durante o ⌃⌥D.
final class DockKeyPanel: NSPanel {
    var keyable = false
    override var canBecomeKey: Bool { keyable }
}

/// Leva os quadros dos ícones da SwiftUI para o controlador. Guarda o último
/// valor: a primeira medida chega antes de o controlador estar pronto.
private final class FrameRelay {
    private var last: [String: CGRect]?
    var receive: (([String: CGRect]) -> Void)? {
        didSet { if let last { receive?(last) } }
    }
    func send(_ f: [String: CGRect]) {
        last = f
        receive?(f)
    }
}
