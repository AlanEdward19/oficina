// Finge um aviso do app Música ("tocando agora"), para o widget de música
// mostrar uma faixa no print. Nada toca de verdade.
import Foundation
DistributedNotificationCenter.default().postNotificationName(
    .init("com.apple.Music.playerInfo"), object: nil,
    userInfo: ["Name": "Faixa de teste", "Artist": "Banda Sintética", "Player State": "Playing"],
    deliverImmediately: true)
RunLoop.main.run(until: Date().addingTimeInterval(1))
