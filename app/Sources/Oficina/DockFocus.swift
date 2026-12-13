import AppKit

/// Estação que segue o Foco do macOS (opcional). O macOS só conta o Foco ativo a apps
/// com Filtros de Foco; sem eles, o jeito é ler os arquivos do próprio Foco, que o
/// sistema guarda em ~/Library/DoNotDisturb. Ler ali pede Acesso Total ao Disco, por
/// isso a Oficina só tenta quando a pessoa liga a opção. Nada é guardado nem enviado.
@MainActor
final class DockFocusFollow {
    private let store: DockStore
    private var timer: Timer?
    private var lastMode: String?
    /// Estação de antes do Foco, para voltar quando ele acabar.
    private var before: Int?
    private var warned = false

    init(store: DockStore) { self.store = store }

    func update(on: Bool) {
        if on, timer == nil {
            check()
            // A cada 15 s, e só com a opção ligada: lê dois arquivos pequenos.
            let t = Timer(timeInterval: 15, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.check() }
            }
            t.tolerance = 5
            RunLoop.main.add(t, forMode: .common)
            timer = t
        } else if !on, let t = timer {
            t.invalidate()
            timer = nil
            lastMode = nil
            before = nil
        }
    }

    private func check() {
        guard let read = Self.readFocus() else {
            if !warned {
                warned = true
                NSLog("Oficina: Foco sem permissão de leitura")
                store.say(tr("Para a estação seguir o Foco, libere a Oficina em Acesso Total ao Disco."))
                if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles") {
                    NSWorkspace.shared.open(url)
                }
            }
            return
        }
        warned = false
        let mode = read.map { "\($0.id)|\($0.name)" }
        guard mode != lastMode else { return }
        lastMode = mode
        NSLog("Oficina: Foco %@", mode ?? "nenhum")
        if let focus = read, let i = Self.station(for: focus, in: store.envs) {
            if before == nil { before = store.active }
            store.switchTo(i)
        } else if read == nil, let b = before {
            before = nil
            store.switchTo(b)
        }
    }

    struct Focus: Equatable { let id: String; let name: String }

    /// O Foco ativo (nil quando não há nenhum). Volta nil por fora quando não dá para ler.
    static func readFocus() -> Focus?? {
        let db = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/DoNotDisturb/DB")
        let modes = try? Data(contentsOf: db.appendingPathComponent("ModeConfigurations.json"))
        let path = db.appendingPathComponent("Assertions.json").path
        // Sem Foco ligado, o macOS nem cria Assertions.json: dá para ler a pasta, mas não há Foco.
        guard let a = FileManager.default.contents(atPath: path) else {
            return modes != nil && !FileManager.default.fileExists(atPath: path) ? .some(nil) : nil
        }
        return .some(parse(assertions: a, modes: modes))
    }

    /// Lê o modo ativo dos arquivos do Foco. O formato não é público, então a busca
    /// procura as chaves em qualquer profundidade.
    static func parse(assertions: Data, modes: Data?) -> Focus? {
        guard let a = try? JSONSerialization.jsonObject(with: assertions) else { return nil }
        guard let id = find(a, key: "assertionDetailsModeIdentifier").first else { return nil }
        var name = ""
        if let modes, let m = try? JSONSerialization.jsonObject(with: modes) {
            name = modeName(m, id: id) ?? ""
        }
        return Focus(id: id, name: name)
    }

    /// A estação do Foco: a de mesmo nome (sem ligar para maiúsculas e acentos) ou,
    /// nos Focos do sistema, Trabalho e Pessoal.
    static func station(for focus: Focus, in envs: [DockEnv]) -> Int? {
        let fold = { (s: String) in s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil).trimmingCharacters(in: .whitespaces) }
        let name = fold(focus.name)
        if !name.isEmpty, let i = envs.firstIndex(where: { fold($0.title) == name || fold($0.name) == name }) { return i }
        let builtIn = ["com.apple.focus.work": "Trabalho", "com.apple.focus.personal-time": "Pessoal"]
        if let preset = builtIn[focus.id], let i = envs.firstIndex(where: { $0.preset == preset || fold($0.name) == fold(preset) }) { return i }
        return nil
    }

    private static func find(_ v: Any, key: String) -> [String] {
        if let d = v as? [String: Any] {
            var out: [String] = []
            if let s = d[key] as? String { out.append(s) }
            for (_, x) in d { out += find(x, key: key) }
            return out
        }
        if let a = v as? [Any] { return a.flatMap { find($0, key: key) } }
        return []
    }

    private static func modeName(_ v: Any, id: String) -> String? {
        if let d = v as? [String: Any] {
            if d["modeIdentifier"] as? String == id, let n = d["name"] as? String { return n }
            for (_, x) in d { if let n = modeName(x, id: id) { return n } }
        } else if let a = v as? [Any] {
            for x in a { if let n = modeName(x, id: id) { return n } }
        }
        return nil
    }

    /// `Oficina --testar-foco <Assertions.json> <ModeConfigurations.json>`: mostra o Foco lido
    /// e a estação escolhida entre Trabalho, Pessoal e Estudos (para o CI, sem abrir nada).
    static func selfTest(_ args: [String]) {
        guard args.count >= 2, let a = FileManager.default.contents(atPath: args[0]) else { print("uso: --testar-foco A M"); return }
        let focus = parse(assertions: a, modes: FileManager.default.contents(atPath: args[1]))
        let envs = [("trabalho", "Trabalho"), ("pessoal", "Pessoal"), ("estudos", "Estudos")].map {
            DockEnv(id: $0.0, name: $0.1, symbol: "square", apps: [], preset: nil, theme: nil)
        }
        let i = focus.flatMap { station(for: $0, in: envs) }
        print("foco: \(focus.map { "\($0.id) (\($0.name))" } ?? "nenhum") -> estação: \(i.map { envs[$0].name } ?? "nenhuma")")
    }
}
