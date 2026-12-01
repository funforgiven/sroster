import type { Translation } from "./locale";

export const installationStatusCopy = {
  awaiting_report: ["Awaiting first report", "İlk rapor bekleniyor", "Erste Meldung ausstehend", "Esperando el primer informe", "Aguardando o primeiro relatório"],
  reporting: ["Reporting", "Rapor gönderiyor", "Meldet", "Enviando informes", "Enviando relatórios"],
  stale: ["Report overdue", "Rapor gecikti", "Meldung überfällig", "Informe atrasado", "Relatório atrasado"],
  revoked: ["Revoked", "İptal edildi", "Widerrufen", "Revocada", "Revogada"],
  unavailable: ["Status unavailable", "Durum bilinmiyor", "Status nicht verfügbar", "Estado no disponible", "Status indisponível"],
} satisfies Record<string, Translation>;

export type InstallationStatus = Exclude<keyof typeof installationStatusCopy, "unavailable">;

export const installationCopy = {
  loadingAdmissions: ["Loading new characters…", "Yeni karakterler yükleniyor…", "Neue Charaktere werden geladen…", "Cargando personajes nuevos…", "Carregando personagens novos…"],
  chatKeys: ["Chat keys", "Sohbet anahtarları", "Chat-Schlüssel", "Claves de chat", "Chaves de chat"],
  chatKeysWaiting: ["Chat pairing is available after one of your characters reports.", "Karakterlerinden biri rapor gönderdiğinde sohbet eşleştirmesi kullanılabilir.", "Die Chat-Kopplung ist verfügbar, sobald einer deiner Charaktere Daten meldet.", "Podrás vincular el chat cuando uno de tus personajes envíe un informe.", "Você poderá vincular o chat quando um dos seus personagens enviar um relatório."],
  publisherNetwork: ["Publisher network", "Eklenti ağı", "Plugin-Netzwerk", "Red del complemento", "Rede do plugin"],
  networkSetup: ["On the phBot PC, open the Sroster tab. Select an automatic connection or choose a Windows adapter and address, then save. The setting applies to every Sroster publisher using that phBot configuration folder.", "phBot bilgisayarında Sroster sekmesini aç. Otomatik bağlantıyı veya bir Windows bağdaştırıcısı ve adresini seçip kaydet. Bu ayar, aynı phBot yapılandırma klasörünü kullanan tüm Sroster eklentileri için geçerlidir.", "Öffne auf dem phBot-PC den Reiter Sroster. Wähle die automatische Verbindung oder einen Windows-Adapter samt Adresse und speichere. Die Einstellung gilt für alle Sroster-Plugins mit diesem phBot-Konfigurationsordner.", "En el PC de phBot, abre la pestaña Sroster. Elige la conexión automática o un adaptador de Windows con su dirección y guarda. El ajuste se aplica a todos los complementos de Sroster que usen esa carpeta de configuración de phBot.", "No PC do phBot, abra a aba Sroster. Escolha a conexão automática ou um adaptador e endereço do Windows e salve. A configuração vale para todos os plugins do Sroster que usam essa pasta de configuração do phBot."],
  networkMissing: ["When the selected address disappears, the publisher pauses sending. Refresh the network list to see current addresses. The Silkroad client and phBot game connection use their own settings.", "Seçili adres kaybolduğunda eklenti gönderimi duraklatır. Güncel adresleri görmek için ağ listesini yenile. Silkroad istemcisi ve phBot oyun bağlantısı kendi ayarlarını kullanır.", "Wenn die ausgewählte Adresse wegfällt, pausiert das Plugin die Übertragung. Aktualisiere die Netzwerkliste, um aktuelle Adressen zu sehen. Der Silkroad-Client und die phBot-Spielverbindung haben eigene Einstellungen.", "Si la dirección seleccionada desaparece, el complemento pausa el envío. Actualiza la lista de redes para ver las direcciones actuales. El cliente de Silkroad y la conexión de juego de phBot tienen sus propios ajustes.", "Se o endereço selecionado desaparecer, o plugin pausa o envio. Atualize a lista de redes para ver os endereços atuais. O cliente do Silkroad e a conexão de jogo do phBot usam configurações próprias."],
  title: ["Installations", "Kurulumlar", "Installationen", "Instalaciones", "Instalações"],
  intro: [
    "Manage phBot PCs, rotate credentials and review new characters.",
    "phBot bilgisayarlarını yönet, kimlik bilgilerini yenile ve yeni karakterleri incele.",
    "Verwalte phBot-PCs und Zugangsdaten und prüfe neue Charaktere.",
    "Gestiona los PC con phBot, renueva credenciales y revisa personajes nuevos.",
    "Gerencie PCs com phBot, renove credenciais e revise novos personagens.",
  ],
  pcList: ["Publisher PCs", "Yayıncı bilgisayarları", "Publisher-PCs", "PC emisores", "PCs publicadores"],
  loading: ["Loading installations…", "Kurulumlar yükleniyor…", "Installationen werden geladen…", "Cargando instalaciones…", "Carregando instalações…"],
  empty: [
    "Create a plugin credential to connect your first phBot PC.",
    "İlk phBot bilgisayarını bağlamak için eklenti kimlik bilgisi oluştur.",
    "Erstelle Zugangsdaten für deinen ersten phBot-PC.",
    "Crea una credencial del complemento para conectar tu primer PC con phBot.",
    "Crie uma credencial do plugin para conectar seu primeiro PC com phBot.",
  ],
  created: ["Created {time}", "{time} oluşturuldu", "Erstellt {time}", "Creada {time}", "Criada {time}"],
  lastReport: ["Last report {time}", "Son rapor {time}", "Letzte Meldung {time}", "Último informe {time}", "Último relatório {time}"],
  connect: ["Connect a PC", "Bilgisayar bağla", "PC verbinden", "Conectar un PC", "Conectar um PC"],
  setup: [
    "Put Sroster.py in phBot’s Plugins folder. In Config/Sroster.json, set the HTTPS publisher endpoint from your operator and the path to this PC’s private credential file. Reload the plugin list, enable Sroster and log into a character.",
    "Sroster.py dosyasını phBot’un Plugins klasörüne koy. Config/Sroster.json dosyasında yöneticinin verdiği HTTPS yayıncı adresini ve bu bilgisayarın özel kimlik bilgisi dosyasının yolunu ayarla. Eklenti listesini yeniden yükle, Sroster’ı etkinleştir ve bir karakterle oyuna gir.",
    "Lege Sroster.py im Plugins-Ordner von phBot ab. Trage in Config/Sroster.json den HTTPS-Endpunkt vom Betreiber und den Pfad zur privaten Zugangsdaten-Datei dieses PCs ein. Lade die Plugin-Liste neu, aktiviere Sroster und melde dich mit einem Charakter an.",
    "Coloca Sroster.py en la carpeta Plugins de phBot. En Config/Sroster.json configura la dirección HTTPS que te dio el administrador y la ruta al archivo privado de credenciales de este PC. Recarga la lista de complementos, activa Sroster y entra con un personaje.",
    "Coloque Sroster.py na pasta Plugins do phBot. Em Config/Sroster.json, configure o endereço HTTPS que o administrador forneceu e o caminho do arquivo privado de credenciais deste PC. Recarregue a lista de plugins, ative o Sroster e entre com um personagem.",
  ],
  pcName: ["PC name", "Bilgisayar adı", "PC-Name", "Nombre del PC", "Nome do PC"],
  create: ["Create plugin credential", "Eklenti kimlik bilgisi oluştur", "Plugin-Zugangsdaten erstellen", "Crear credencial del complemento", "Criar credencial do plugin"],
  saveCredential: [
    "Save this credential in the private file configured for this PC.",
    "Bu kimlik bilgisini bu bilgisayar için ayarlanan özel dosyaya kaydet.",
    "Speichere diese Zugangsdaten in der für diesen PC konfigurierten privaten Datei.",
    "Guarda esta credencial en el archivo privado configurado para este PC.",
    "Salve esta credencial no arquivo privado configurado para este PC.",
  ],
  credential: ["Installation credential", "Kurulum kimlik bilgisi", "Installationszugangsdaten", "Credencial de la instalación", "Credencial da instalação"],
  copy: ["Copy credential", "Kimlik bilgisini kopyala", "Zugangsdaten kopieren", "Copiar credencial", "Copiar credencial"],
  copied: ["Credential copied.", "Kimlik bilgisi kopyalandı.", "Zugangsdaten kopiert.", "Credencial copiada.", "Credencial copiada."],
  copyManually: ["Copy the selected credential.", "Seçili kimlik bilgisini kopyala.", "Kopiere die markierten Zugangsdaten.", "Copia la credencial seleccionada.", "Copie a credencial selecionada."],
  hide: ["Hide credential", "Kimlik bilgisini gizle", "Zugangsdaten ausblenden", "Ocultar credencial", "Ocultar credencial"],
  rotate: ["Rotate credential", "Kimlik bilgisini yenile", "Zugangsdaten erneuern", "Renovar credencial", "Renovar credencial"],
  rotated: ["Last rotated {time}", "Son yenileme {time}", "Zuletzt erneuert {time}", "Última renovación {time}", "Última renovação {time}"],
  pending: [
    "Replace the credential file on this PC before {time}. The next new report with the replacement activates it.",
    "Bu bilgisayardaki kimlik bilgisi dosyasını {time} öncesinde değiştir. Yeni kimlik bilgisiyle gönderilen ilk yeni rapor onu etkinleştirir.",
    "Ersetze die Zugangsdaten-Datei auf diesem PC vor {time}. Die nächste neue Meldung mit den neuen Zugangsdaten aktiviert sie.",
    "Sustituye el archivo de credenciales de este PC antes de {time}. El próximo informe nuevo con la credencial de reemplazo la activa.",
    "Substitua o arquivo de credenciais deste PC antes de {time}. O próximo relatório novo com a credencial substituta a ativa.",
  ],
  cancelRotation: ["Cancel rotation", "Yenilemeyi iptal et", "Erneuerung abbrechen", "Cancelar renovación", "Cancelar renovação"],
  revoke: ["Revoke credential", "Kimlik bilgisini iptal et", "Zugangsdaten widerrufen", "Revocar credencial", "Revogar credencial"],
} satisfies Record<string, Translation>;

export const admissionCopy = {
  title: ["New characters", "Yeni karakterler", "Neue Charaktere", "Personajes nuevos", "Personagens novos"],
  policy: ["When a new character reports", "Yeni bir karakter rapor gönderdiğinde", "Wenn ein neuer Charakter Daten meldet", "Cuando un personaje nuevo envíe un informe", "Quando um personagem novo enviar um relatório"],
  ask: ["Ask me first", "Önce bana sor", "Zuerst nachfragen", "Preguntarme primero", "Perguntar antes"],
  direct: ["Join at once", "Hemen ekle", "Sofort aufnehmen", "Añadir de inmediato", "Adicionar imediatamente"],
  help: ["Join at once admits waiting characters on their next report. Sroster discards reports from ignored characters until you reconsider them.", "Hemen ekle seçeneği, bekleyen karakterleri sonraki raporlarında kabul eder. Sroster, yeniden değerlendirene kadar yok sayılan karakterlerin raporlarını atar.", "Bei sofortiger Aufnahme werden wartende Charaktere mit ihrer nächsten Meldung aufgenommen. Sroster verwirft Meldungen ignorierter Charaktere, bis du sie erneut prüfst.", "La admisión inmediata acepta a los personajes pendientes con su siguiente informe. Sroster descarta los informes de personajes ignorados hasta que los reconsideres.", "A admissão imediata aceita os personagens pendentes no próximo relatório. O Sroster descarta os relatórios de personagens ignorados até que você os reavalie."],
  empty: ["No characters awaiting review or ignored.", "İnceleme bekleyen veya yok sayılan karakter yok.", "Keine Charaktere warten auf eine Prüfung oder werden ignoriert.", "No hay personajes pendientes de revisión ni ignorados.", "Nenhum personagem aguardando revisão ou ignorado."],
  pending: ["Waiting for approval", "Onay bekliyor", "Wartet auf Freigabe", "Pendiente de aprobación", "Aguardando aprovação"],
  approved: ["Waiting for next report", "Sonraki rapor bekleniyor", "Wartet auf den nächsten Bericht", "Esperando el próximo informe", "Aguardando o próximo relatório"],
  ignored: ["Ignored", "Yok sayıldı", "Ignoriert", "Ignorado", "Ignorado"],
  revoked: ["{name} (revoked)", "{name} (iptal edildi)", "{name} (widerrufen)", "{name} (revocada)", "{name} (revogada)"],
  approve: ["Approve", "Onayla", "Freigeben", "Aprobar", "Aprovar"],
  ignore: ["Ignore", "Yok say", "Ignorieren", "Ignorar", "Ignorar"],
  reconsider: ["Reconsider", "Yeniden değerlendir", "Erneut prüfen", "Reconsiderar", "Reavaliar"],
  loading: ["Loading admission policy…", "Kabul ayarları yükleniyor…", "Aufnahmeregeln werden geladen…", "Cargando la política de admisión…", "Carregando a política de admissão…"],
} satisfies Record<string, Translation>;
