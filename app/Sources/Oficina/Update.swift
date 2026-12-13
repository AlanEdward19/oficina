import AppKit
import UserNotifications

/// Procura uma build nova da Oficina na página de builds do GitHub. Só os apps
/// publicados pela main têm número de build; compilado em casa, não procura nada.
/// O único pedido é à API pública do GitHub, sem dado nenhum de quem usa.
@MainActor
final class Updates {
    static let build: Int? = (Bundle.main.object(forInfoDictionaryKey: "OficinaBuild") as? String).flatMap { Int($0) }

    /// A build nova encontrada e o download do Mac.
    private(set) var newer: (build: Int, url: URL)?
    /// Avisa (uma vez por build) que saiu uma nova.
    var found: ((Int) -> Void)?
    /// Resposta de uma procura pedida no menu.
    var answer: ((String) -> Void)?
    private var timer: Timer?

    func start() {
        guard Self.build != nil else { return }
        // A notificação do macOS com o botão Atualizar (o macOS pede permissão na primeira).
        let center = UNUserNotificationCenter.current()
        let action = UNNotificationAction(identifier: "atualizar", title: tr("Atualizar"), options: [.foreground])
        center.setNotificationCategories([UNNotificationCategory(identifier: "build-nova", actions: [action], intentIdentifiers: [])])
        UpdateNotifier.shared.open = { [weak self] in self?.open() }
        center.delegate = UpdateNotifier.shared
        DispatchQueue.main.asyncAfter(deadline: .now() + 30) { [weak self] in self?.check() }
        let t = Timer(timeInterval: 6 * 3600, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.check() }
        }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    func check(manual: Bool = false) {
        // OFICINA_RELEASES_URL só serve para o teste do CI (uma release de exemplo local).
        let source = ProcessInfo.processInfo.environment["OFICINA_RELEASES_URL"] ?? "https://api.github.com/repos/AlanEdward19/oficina/releases/latest"
        guard let build = Self.build, let api = URL(string: source) else { return }
        var req = URLRequest(url: api)
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        Task {
            guard let (data, resp) = try? await URLSession.shared.data(for: req),
                  (resp as? HTTPURLResponse)?.statusCode == 200,
                  let rel = try? JSONDecoder().decode(Release.self, from: data) else {
                NSLog("Oficina: não deu para ver se há build nova agora")
                if manual {
                    answer?(tr("Não consegui ver se há build nova agora. Tente daqui a pouco."))
                } else {
                    // Sem internet ou limite da API: tenta de novo daqui a 20 min.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 20 * 60) { [weak self] in self?.check() }
                }
                return
            }
            guard let n = rel.build, n > build else {
                if manual { answer?(tr("Você já está na build mais nova (%@).", "\(build)")) }
                return
            }
            let asset = rel.assets.first { $0.name == "Oficina-macOS.zip" }?.browser_download_url ?? rel.html_url
            guard let url = URL(string: asset), url.absoluteString.hasPrefix("https://github.com/AlanEdward19/oficina/releases/") else { return }
            newer = (n, url)
            NSLog("Oficina: build nova %d em %@", n, url.absoluteString)
            let seen = UserDefaults.standard.integer(forKey: "buildAvisada")
            if manual || seen != n {
                UserDefaults.standard.set(n, forKey: "buildAvisada")
                found?(n)
                notify(n)
            }
        }
    }

    private func notify(_ n: Int) {
        let content = UNMutableNotificationContent()
        content.title = "Oficina"
        content.body = tr("Saiu uma Oficina nova (build %@).", "\(n)")
        content.categoryIdentifier = "build-nova"
        let request = UNNotificationRequest(identifier: "build-\(n)", content: content, trigger: nil)
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert]) { ok, _ in
            guard ok else { return }
            UNUserNotificationCenter.current().add(request)
        }
    }

    /// Abre o download da build nova (ou procura, se ainda não achou).
    func open() {
        if let url = newer?.url { NSWorkspace.shared.open(url) } else { check(manual: true) }
    }

    private struct Release: Decodable {
        struct Asset: Decodable { let name: String; let browser_download_url: String }
        let tag_name: String
        let html_url: String
        let assets: [Asset]
        var build: Int? { tag_name.hasPrefix("b") ? Int(tag_name.dropFirst()) : nil }
    }
}

/// Recebe o clique na notificação (no botão Atualizar ou nela mesma).
final class UpdateNotifier: NSObject, UNUserNotificationCenterDelegate {
    static let shared = UpdateNotifier()
    var open: (@MainActor () -> Void)?

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        let open = self.open
        DispatchQueue.main.async { MainActor.assumeIsolated { open?() } }
        done()
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done([.banner])
    }
}
