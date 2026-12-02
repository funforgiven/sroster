use super::{ITEM_WATCH, normalized_term, preferences, quiet};
use crate::{db::Result, history::{EVENT_ACCOUNT, EVENT_PRIVACY, StallSale}, locale::Locale, roster::VISIBLE};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) struct Source {
    pub(super) player: i64,
    pub(super) event: Option<i64>,
    pub(super) note: Option<String>,
    pub(super) reminder: Option<String>,
    pub(super) kind: String,
    pub(super) occurred_at: i64,
}

pub(super) enum Content {
    Test,
    Reminder,
    Event {
        character: i64,
        name: String,
        server: String,
        kind: String,
        amount: Option<i64>,
        stall_sale: Option<StallSale>,
    },
}

pub(super) fn content(db: &Connection, source: &Source) -> Result<Option<Content>> {
    match source.kind.as_str() {
        "test" => Ok(Some(Content::Test)),
        "reminder" => {
            let sql = format!("SELECT EXISTS(SELECT 1 FROM notes n JOIN note_reminders r ON r.note=n.id
                LEFT JOIN sroster_character c ON c.id=r.character
                WHERE n.owner=?1 AND n.id=?2 AND r.id=?3 AND r.fired=?4 AND
                (r.character IS NULL OR ({VISIBLE} AND EXISTS(
                    SELECT 1 FROM note_characters nc WHERE nc.note=n.id AND nc.character=r.character))))");
            let current: bool = db.query_row(
                &sql, params![source.player,source.note,source.reminder,source.occurred_at], |r|r.get(0),
            )?;
            Ok(current.then_some(Content::Reminder))
        }
        kind => {
            let rules = preferences(db, source.player)?;
            if kind != ITEM_WATCH && !rules.kinds.iter().any(|selected| selected == kind) {
                return Ok(None);
            }
            let sql = format!("SELECT c.id,c.name,c.server,e.amount,e.label,{} FROM character_events e
                JOIN sroster_character c ON c.id=e.character
                LEFT JOIN stall_sales s ON s.event=e.id AND ?4='stall_sale'
                WHERE e.id=?2 AND {EVENT_PRIVACY} AND {EVENT_ACCOUNT}
                AND (c.owner_id=?1 OR (?3 AND e.account IS c.account_id AND {VISIBLE}))
                AND NOT EXISTS(SELECT 1 FROM muted_group_alerts m WHERE m.player=?1 AND m.kind=?4 AND m.character=c.id)
                AND (e.kind!='entitlement_ending' OR EXISTS(SELECT 1 FROM premium_periods p
                    WHERE p.character=c.id AND p.account IS c.account_id AND p.expires_at>unixepoch()
                    AND json_extract(c.latest,'$.premium.period_ends_at')>unixepoch()
                    AND e.event_key=printf('premium:%d:%d:%d',p.account,p.cycle,e.amount))
                    OR EXISTS(SELECT 1 FROM vip_periods v
                    WHERE v.character=c.id AND v.account IS c.account_id AND v.expires_at>unixepoch()
                    AND json_extract(c.latest,'$.vip.period_ends_at')=v.expires_at
                    AND e.event_key=printf('vip:%d:%d:%d',v.account,v.expires_at,e.amount)))
                AND (e.kind!='no_progress' OR (e.account IS c.account_id
                    AND unixepoch(c.received_at)>=unixepoch()-90
                    AND EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL)
                    AND EXISTS(SELECT 1 FROM alert_no_progress_notices n WHERE n.event=e.id AND n.recipient=?1)))",
                StallSale::COLUMNS);
            let matched = db.query_row(
                &sql, params![source.player,source.event,rules.shared,kind],
                |r| Ok((Content::Event {
                    character:r.get(0)?, name:r.get(1)?, server:r.get(2)?, kind:kind.to_owned(),
                    amount: if matches!(kind, "level_up" | "no_progress" | "entitlement_ending") { r.get(3)? } else { None },
                    stall_sale: StallSale::from_row(r, 5)?,
                }, r.get::<_, Option<String>>(4)?)),
            ).optional()?;
            Ok(matched.filter(|(_, label)| {
                kind != ITEM_WATCH || label.as_deref().map(normalized_term).is_some_and(|label| {
                    rules.watch_terms.as_deref().unwrap_or_default().iter()
                        .any(|term| !term.is_empty() && label.contains(term.as_str()))
                })
            }).map(|(content, _)| content))
        }
    }
}

pub(super) fn audible(db: &Connection, source: &Source, created: i64, now: i64) -> Result<bool> {
    Ok(source.kind == "test"
        || quiet::permits(db, source.player, &source.kind, [source.occurred_at, created, now])?)
}

pub(super) fn label(kind: &str, locale: Locale) -> &'static str {
    locale.text(match kind {
        "game_disconnect" => ["Disconnected from the game", "Oyun bağlantısı kesildi", "Verbindung zum Spiel getrennt", "Desconectado del juego", "Desconectado do jogo"],
        "back_in_game" => ["Back in game", "Oyuna döndü", "Zurück im Spiel", "De vuelta en el juego", "De volta ao jogo"],
        "login_queue" => ["Login queue completed", "Giriş sırası tamamlandı", "Anmeldewarteschlange abgeschlossen", "Cola de inicio de sesión completada", "Fila de login concluída"],
        "hunter" => ["Hunter or trader nearby", "Yakında avcı veya tüccar var", "Jäger oder Händler in der Nähe", "Cazador o comerciante cercano", "Caçador ou comerciante por perto"],
        "thief" => ["Thief nearby", "Yakında hırsız var", "Dieb in der Nähe", "Ladrón cercano", "Ladrão por perto"],
        "offline" => ["Character offline", "Karakter çevrimdışı", "Charakter offline", "Personaje sin conexión", "Personagem offline"],
        "observed_bot_stop" => ["Bot stopped on its own", "Bot kendiliğinden durdu", "Bot hat von selbst gestoppt", "El bot se detuvo solo", "O bot parou sozinho"],
        "no_progress" => ["Stuck: no progress", "Takıldı: ilerleme yok", "Festgefahren: kein Fortschritt", "Atascado: sin progreso", "Travado: sem progresso"],
        "level_up" => ["Level up", "Seviye atladı", "Stufenaufstieg", "Subida de nivel", "Subida de nível"],
        "death" => ["Died", "Öldü", "Gestorben", "Murió", "Morreu"],
        "repeated_deaths" => ["Three deaths in 30 minutes", "30 dakikada üç ölüm", "Drei Tode in 30 Minuten", "Tres muertes en 30 minutos", "Três mortes em 30 minutos"],
        "transport_death" => ["Pet or transport died", "Hayvan veya binek öldü", "Begleiter oder Transporttier gestorben", "Murió una mascota o un transporte", "Mascote ou transporte morreu"],
        "attack" => ["Attacked by a player", "Bir oyuncu saldırdı", "Von einem Spieler angegriffen", "Atacado por un jugador", "Atacado por um jogador"],
        "gm" => ["GM nearby", "Yakında GM var", "GM in der Nähe", "GM cerca", "GM por perto"],
        "gm_message" => ["GM message received", "GM mesajı alındı", "GM-Nachricht erhalten", "Mensaje de GM recibido", "Mensagem de GM recebida"],
        "private_message" => ["Private message received", "Özel mesaj alındı", "Private Nachricht erhalten", "Mensaje privado recibido", "Mensagem privada recebida"],
        "unique" => ["Unique spawned", "Eşsiz canavar belirdi", "Ein Unique ist erschienen", "Apareció un único", "Um único apareceu"],
        "alchemy" => ["Alchemy finished", "Simya tamamlandı", "Alchemie abgeschlossen", "Alquimia finalizada", "Alquimia concluída"],
        "stall_sale" => ["Stall sale", "Tezgâh satışı", "Verkauf am Stand", "Venta en el puesto", "Venda na barraca"],
        "entitlement_ending" => ["Premium or VIP ending", "Premium veya VIP bitiyor", "Premium oder VIP läuft ab", "Premium o VIP a punto de vencer", "Premium ou VIP perto de vencer"],
        "rare_drop" => ["Rare equipment drop", "Nadir ekipman düştü", "Seltene Ausrüstung erbeutet", "Cayó equipo raro", "Equipamento raro derrubado"],
        "drop" => ["Equipment drop", "Ekipman düştü", "Ausrüstung erbeutet", "Cayó equipo", "Equipamento derrubado"],
        "drop_weapons" => ["Weapon drop", "Silah düştü", "Waffe erbeutet", "Cayó un arma", "Arma derrubada"],
        "drop_armor" => ["Armor drop", "Zırh düştü", "Rüstung erbeutet", "Cayó armadura", "Armadura derrubada"],
        "drop_shields" => ["Shield drop", "Kalkan düştü", "Schild erbeutet", "Cayó un escudo", "Escudo derrubado"],
        "drop_accessories" => ["Accessory drop", "Aksesuar düştü", "Accessoire erbeutet", "Cayó un accesorio", "Acessório derrubado"],
        ITEM_WATCH => ["Watched item acquired", "Takip edilen eşya alındı", "Beobachteter Gegenstand erhalten", "Se obtuvo el objeto vigilado", "Item monitorado obtido"],
        _ => ["Gameplay alert", "Oyun uyarısı", "Spielwarnung", "Alerta de juego", "Alerta de jogo"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_event_kinds_have_specific_labels_in_every_language() {
        for locale in [Locale::En, Locale::Tr, Locale::De, Locale::Es, Locale::PtBr] {
            let fallback = label("unknown_kind", locale);
            for kind in super::super::KINDS.iter().copied().chain([ITEM_WATCH]) {
                assert_ne!(label(kind, locale), fallback, "{kind} ({})", locale.tag());
            }
        }
    }
}
