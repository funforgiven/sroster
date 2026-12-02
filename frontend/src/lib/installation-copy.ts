import type { Translation } from "./locale";

export const installationStatusCopy = {
  awaiting_report: ["Waiting to connect", "Bağlantı bekleniyor", "Warte auf Verbindung", "Esperando conexión", "Aguardando conexão"],
  reporting: ["Live", "Canlı", "Live", "En directo", "Ao vivo"],
  stale: ["Offline", "Çevrimdışı", "Offline", "Sin conexión", "Offline"],
  revoked: ["Revoked", "İptal edildi", "Widerrufen", "Revocada", "Revogada"],
  unavailable: ["Status unavailable", "Durum bilinmiyor", "Status nicht verfügbar", "Estado no disponible", "Status indisponível"],
} satisfies Record<string, Translation>;

export type InstallationStatus = Exclude<keyof typeof installationStatusCopy, "unavailable">;

export const installationCopy = {
  loadingAdmissions: ["Loading new characters…", "Yeni karakterler yükleniyor…", "Neue Charaktere werden geladen…", "Cargando personajes nuevos…", "Carregando personagens novos…"],
  chatKeys: ["Chat keys", "Sohbet anahtarları", "Chat-Schlüssel", "Claves de chat", "Chaves de chat"],
  chatKeysWaiting: ["Chat pairing is available after one of your characters reports.", "Karakterlerinden biri rapor gönderdiğinde sohbet eşleştirmesi kullanılabilir.", "Die Chat-Kopplung ist verfügbar, sobald einer deiner Charaktere Daten meldet.", "Podrás vincular el chat cuando uno de tus personajes envíe un informe.", "Você poderá vincular o chat quando um dos seus personagens enviar um relatório."],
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
  connect: ["Connect a PC", "Bilgisayar bağla", "PC verbinden", "Conectar un PC", "Conectar um PC"],
  setup: [
    "Put Sroster.py in phBot’s Plugins folder. Save this PC’s credential in Config/Sroster.token to connect to the public Sroster service. Reload the plugin list, enable Sroster and log into a character.",
    "Sroster.py dosyasını phBot’un Plugins klasörüne koy. Herkese açık Sroster hizmetine bağlanmak için bu bilgisayarın kimlik bilgisini Config/Sroster.token dosyasına kaydet. Eklenti listesini yeniden yükle, Sroster’ı etkinleştir ve bir karakterle oyuna gir.",
    "Lege Sroster.py im Plugins-Ordner von phBot ab. Speichere die Zugangsdaten dieses PCs in Config/Sroster.token, um den öffentlichen Sroster-Dienst zu verbinden. Lade die Plugin-Liste neu, aktiviere Sroster und melde dich mit einem Charakter an.",
    "Coloca Sroster.py en la carpeta Plugins de phBot. Guarda la credencial de este PC en Config/Sroster.token para conectarlo al servicio público de Sroster. Recarga la lista de complementos, activa Sroster y entra con un personaje.",
    "Coloque Sroster.py na pasta Plugins do phBot. Salve a credencial deste PC em Config/Sroster.token para conectá-lo ao serviço público do Sroster. Recarregue a lista de plugins, ative o Sroster e entre com um personagem.",
  ],
  enrollmentData: [
    "Enrolling this PC sends supported gameplay data for its active characters and enables supported remote controls. Character data starts private.",
    "Bu bilgisayarı kaydettiğinde etkin karakterlerin desteklenen oyun verileri gönderilir ve desteklenen uzaktan kontroller açılır. Karakter verileri başlangıçta gizlidir.",
    "Sobald dieser PC verbunden ist, sendet er unterstützte Spieldaten seiner aktiven Charaktere. Unterstützte Fernsteuerungen werden verfügbar. Charakterdaten sind zunächst privat.",
    "Al registrar este PC, se envían los datos de juego compatibles de sus personajes activos y se habilitan los controles remotos disponibles. Los datos de los personajes son privados al principio.",
    "Ao cadastrar este PC, os dados de jogo compatíveis dos personagens ativos são enviados e os controles remotos disponíveis são ativados. Os dados dos personagens começam privados.",
  ],
  pcName: ["PC name", "Bilgisayar adı", "PC-Name", "Nombre del PC", "Nome do PC"],
  create: ["Create plugin credential", "Eklenti kimlik bilgisi oluştur", "Plugin-Zugangsdaten erstellen", "Crear credencial del complemento", "Criar credencial do plugin"],
  saveCredential: [
    "Save this credential in Config/Sroster.token or in the private file already used by this installation.",
    "Bu kimlik bilgisini Config/Sroster.token dosyasına veya bu kurulumun zaten kullandığı özel dosyaya kaydet.",
    "Speichere diese Zugangsdaten in Config/Sroster.token oder in der privaten Datei, die diese Installation bereits verwendet.",
    "Guarda esta credencial en Config/Sroster.token o en el archivo privado que ya usa esta instalación.",
    "Salve esta credencial em Config/Sroster.token ou no arquivo privado que esta instalação já utiliza.",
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
  reviewCount: [
    "Review new characters ({count})",
    "Yeni karakterleri incele ({count})",
    "Neue Charaktere prüfen ({count})",
    "Revisar personajes nuevos ({count})",
    "Revisar personagens novos ({count})",
  ],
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
