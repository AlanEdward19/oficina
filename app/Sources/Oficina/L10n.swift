import Foundation

// Textos que acompanham o idioma do Mac. A chave é o texto em português;
// idioma sem tradução cai para inglês.

private let language: String = {
    let code = Locale.preferredLanguages.first ?? "en"
    return code.hasPrefix("zh") ? "zh" : String(code.prefix(2))
}()

/// Ordem das colunas: en, es, fr, de, it, ja, ko, zh.
private let columns = ["en", "es", "fr", "de", "it", "ja", "ko", "zh"]

private let table: [String: [String]] = [
    "Trabalho": ["Work", "Trabajo", "Travail", "Arbeit", "Lavoro", "仕事", "업무", "工作"],
    "Pessoal": ["Personal", "Personal", "Personnel", "Privat", "Personale", "個人", "개인", "个人"],
    "Nova estação": ["New station", "Nueva estación", "Nouvelle station", "Neue Station", "Nuova postazione", "新しいステーション", "새 스테이션", "新建工作站"],
    "Nova estação…": ["New station…", "Nueva estación…", "Nouvelle station…", "Neue Station…", "Nuova postazione…", "新しいステーション…", "새 스테이션…", "新建工作站…"],
    "Renomear estação": ["Rename station", "Renombrar estación", "Renommer la station", "Station umbenennen", "Rinomina postazione", "ステーション名を変更", "스테이션 이름 변경", "重命名工作站"],
    "Renomear %@…": ["Rename %@…", "Renombrar %@…", "Renommer %@…", "%@ umbenennen…", "Rinomina %@…", "%@ の名前を変更…", "%@ 이름 변경…", "重命名 %@…"],
    "Apagar %@": ["Delete %@", "Eliminar %@", "Supprimer %@", "%@ löschen", "Elimina %@", "%@ を削除", "%@ 삭제", "删除 %@"],
    "Remover de %@": ["Remove from %@", "Quitar de %@", "Retirer de %@", "Aus %@ entfernen", "Rimuovi da %@", "%@ から削除", "%@에서 제거", "从 %@ 移除"],
    "Fixar em %@": ["Pin to %@", "Fijar en %@", "Épingler à %@", "An %@ anheften", "Fissa in %@", "%@ に固定", "%@에 고정", "固定到 %@"],
    "Mover para": ["Move to", "Mover a", "Déplacer vers", "Verschieben nach", "Sposta in", "移動先", "이동", "移动到"],
    "Mostrar no Finder": ["Show in Finder", "Mostrar en Finder", "Afficher dans le Finder", "Im Finder zeigen", "Mostra nel Finder", "Finder に表示", "Finder에서 보기", "在访达中显示"],
    "Sair": ["Quit", "Salir", "Quitter", "Beenden", "Esci", "終了", "종료", "退出"],
    "Salvar": ["Save", "Guardar", "Enregistrer", "Sichern", "Salva", "保存", "저장", "保存"],
    "Cancelar": ["Cancel", "Cancelar", "Annuler", "Abbrechen", "Annulla", "キャンセル", "취소", "取消"],
    "Estação %@": ["Station %@", "Estación %@", "Station %@", "Station %@", "Postazione %@", "ステーション %@", "스테이션 %@", "工作站 %@"],
    "Casa da Faísca": ["Faísca's home", "Casa de Faísca", "Maison de Faísca", "Faíscas Zuhause", "Casa di Faísca", "Faísca の家", "Faísca의 집", "Faísca 的家"],
    "Galeria de ícones": ["Icon gallery", "Galería de iconos", "Galerie d’icônes", "Symbolgalerie", "Galleria di icone", "アイコンギャラリー", "아이콘 갤러리", "图标图库"],
    // Tour da primeira vez.
    "Suas estações": ["Your stations", "Tus estaciones", "Vos stations", "Deine Stationen", "Le tue stazioni", "あなたのステーション", "나의 스테이션", "你的工作站"],
    "Cada estação guarda os apps de um momento, como Trabalho e Pessoal. Troque com um clique ou com dois dedos no trackpad.": ["Each station keeps the apps for one moment, like Work and Personal. Switch with a click or two fingers on the trackpad.", "Cada estación guarda las apps de un momento, como Trabajo y Personal. Cambia con un clic o con dos dedos en el trackpad.", "Chaque station garde les apps d’un moment, comme Travail et Perso. Changez d’un clic ou à deux doigts sur le trackpad.", "Jede Station merkt sich die Apps für einen Moment, etwa Arbeit und Privat. Wechsle per Klick oder mit zwei Fingern auf dem Trackpad.", "Ogni stazione tiene le app di un momento, come Lavoro e Personale. Cambia con un clic o con due dita sul trackpad.", "ステーションごとに「仕事」や「プライベート」など、その時のアプリをまとめます。クリックかトラックパッドの2本指で切り替えます。", "스테이션마다 업무, 개인처럼 한 순간의 앱을 담아 둡니다. 클릭하거나 트랙패드에서 두 손가락으로 전환하세요.", "每个工作站保存一个时刻的应用，比如工作和个人。点击或在触控板上用两指切换。"],
    "Do seu jeito": ["Your way", "A tu manera", "À votre façon", "Ganz nach dir", "A modo tuo", "自分好みに", "내 방식대로", "随你所好"],
    "Arraste apps para a Dock e para fora dela. Com o botão direito você troca o tema, os widgets e os ajustes.": ["Drag apps into the Dock and out of it. Right-click to change the theme, widgets and settings.", "Arrastra apps al Dock y fuera de él. Con el botón derecho cambias el tema, los widgets y los ajustes.", "Glissez des apps dans le Dock et hors de lui. Clic droit pour changer le thème, les widgets et les réglages.", "Ziehe Apps ins Dock und wieder heraus. Mit Rechtsklick änderst du Thema, Widgets und Einstellungen.", "Trascina le app nel Dock e fuori. Con il tasto destro cambi tema, widget e impostazioni.", "アプリをDockにドラッグして追加・削除できます。右クリックでテーマ、ウィジェット、設定を変更できます。", "앱을 Dock으로 끌어오거나 밖으로 빼세요. 오른쪽 클릭으로 테마, 위젯, 설정을 바꿀 수 있습니다.", "把应用拖进或拖出 Dock。右键可以更换主题、小组件和设置。"],
    "Widgets": ["Widgets", "Widgets", "Widgets", "Widgets", "Widget", "ウィジェット", "위젯", "小组件"],
    "Clique num widget para abrir o painel dele. A Faísca fica de olho nos seus agentes e avisa quando eles precisam de você.": ["Click a widget to open its panel. Faísca keeps an eye on your agents and tells you when they need you.", "Haz clic en un widget para abrir su panel. Faísca vigila a tus agentes y te avisa cuando te necesitan.", "Cliquez sur un widget pour ouvrir son panneau. Faísca surveille vos agents et vous prévient quand ils ont besoin de vous.", "Klicke auf ein Widget, um sein Fenster zu öffnen. Faísca behält deine Agenten im Blick und meldet sich, wenn sie dich brauchen.", "Fai clic su un widget per aprirne il pannello. Faísca tiene d’occhio i tuoi agenti e ti avvisa quando hanno bisogno di te.", "ウィジェットをクリックするとパネルが開きます。Faíscaがエージェントを見守り、あなたが必要なときに知らせます。", "위젯을 클릭하면 패널이 열립니다. Faísca가 에이전트를 지켜보다가 당신이 필요할 때 알려 줍니다.", "点击小组件即可打开它的面板。Faísca 会留意你的代理，在它们需要你时提醒你。"],
    "Agora não": ["Not now", "Ahora no", "Pas maintenant", "Jetzt nicht", "Non ora", "今はやめておく", "나중에", "暂时不要"],
    "Próximo": ["Next", "Siguiente", "Suivant", "Weiter", "Avanti", "次へ", "다음", "下一步"],
    "Pronto": ["Done", "Listo", "Prêt", "Fertig", "Fatto", "完了", "완료", "完成"],
]

func tr(_ key: String) -> String {
    if language == "pt" { return key }
    guard let row = table[key] else { return key }
    return row[columns.firstIndex(of: language) ?? 0]
}

func tr(_ key: String, _ arg: String) -> String { tr(key).replacingOccurrences(of: "%@", with: arg) }

/// Texto dinâmico das telas SwiftUI. Os literais de `Text`, `Button` etc. já
/// são traduzidos sozinhos pelo `Localizable.strings`.
func loc(_ key: String, _ args: String...) -> String {
    let text = Bundle.main.localizedString(forKey: key, value: key, table: nil)
    return args.isEmpty ? text : String(format: text, arguments: args)
}
