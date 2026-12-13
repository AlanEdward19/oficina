import CryptoKit
import Foundation
import IOKit

/// Cifra o histórico da área de transferência no disco (AES-GCM). A chave sai
/// de um sal aleatório guardado só para você (permissão 0600) e do
/// identificador deste Mac: o arquivo levado para outro computador (cópia de
/// segurança, nuvem) não abre. Arquivos antigos, sem cifra, ainda são lidos e
/// passam a ser cifrados na próxima gravação.
enum ClipVault {
    private static let magic = Data("OFC1".utf8)

    static func key(dir: URL) -> SymmetricKey? {
        let file = dir.appendingPathComponent(".chave-copias")
        var salt = (try? Data(contentsOf: file)) ?? Data()
        if salt.count != 32 {
            var bytes = [UInt8](repeating: 0, count: 32)
            guard SecRandomCopyBytes(kSecRandomDefault, 32, &bytes) == errSecSuccess else { return nil }
            salt = Data(bytes)
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            guard (try? salt.write(to: file, options: .atomic)) != nil else { return nil }
            try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
        }
        return HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: salt), salt: Data(machineID().utf8),
                                      info: Data("oficina-copias".utf8), outputByteCount: 32)
    }

    static func seal(_ data: Data, dir: URL) -> Data? {
        guard let key = key(dir: dir), let box = try? AES.GCM.seal(data, using: key), let combined = box.combined else { return nil }
        return magic + combined
    }

    /// Devolve o conteúdo aberto; sem o prefixo, é um arquivo antigo sem cifra.
    static func open(_ data: Data, dir: URL) -> Data? {
        guard data.starts(with: magic) else { return data }
        guard let key = key(dir: dir), let box = try? AES.GCM.SealedBox(combined: data.dropFirst(magic.count)) else { return nil }
        return try? AES.GCM.open(box, using: key)
    }

    private static func machineID() -> String {
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOPlatformExpertDevice"))
        defer { IOObjectRelease(service) }
        return IORegistryEntryCreateCFProperty(service, "IOPlatformUUID" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? String ?? "oficina"
    }

    /// Vai e volta numa pasta temporária; o conteúdo cifrado não traz o texto.
    static func selfTest() -> [(String, Bool)] {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("oficina-cofre-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let plain = Data(#"[{"text":"segredo de teste"}]"#.utf8)
        let sealed = seal(plain, dir: dir)
        var tampered = sealed ?? Data()
        if tampered.count > 10 { tampered[tampered.count - 1] ^= 1 }
        return [
            ("cópias cifradas vão e voltam", sealed.flatMap { open($0, dir: dir) } == plain),
            ("cifrado não mostra o texto", sealed.map { $0.range(of: Data("segredo".utf8)) == nil } ?? false),
            ("arquivo antigo sem cifra ainda abre", open(plain, dir: dir) == plain),
            ("arquivo mexido não abre", open(tampered, dir: dir) == nil),
        ]
    }
}
