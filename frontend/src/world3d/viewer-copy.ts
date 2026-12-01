import type { Translation } from "../lib/locale";

export const viewerCopy = {
  checkingSession: ["Checking session…", "Oturum kontrol ediliyor…", "Sitzung wird geprüft…", "Comprobando la sesión…", "Verificando a sessão…"],
  signInRequired: ["Sign in required", "Oturum açman gerekiyor", "Anmeldung erforderlich", "Es necesario iniciar sesión", "É necessário entrar"],
  signInDetached: [
    "Sign in to open the 3D viewer in its own window.",
    "3B görüntüleyiciyi kendi penceresinde açmak için oturum aç.",
    "Melde dich an, um die 3D-Ansicht in einem eigenen Fenster zu öffnen.",
    "Inicia sesión para abrir el visor 3D en su propia ventana.",
    "Entre para abrir o visualizador 3D em uma janela própria.",
  ],
  invalidCharacter: ["Invalid character", "Geçersiz karakter", "Ungültiger Charakter", "Personaje no válido", "Personagem inválido"],
} satisfies Record<string, Translation>;
