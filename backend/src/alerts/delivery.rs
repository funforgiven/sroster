use super::{ITEM_WATCH, Preferences, normalized_term, preferences, quiet};
use crate::{db::Result, history::{EVENT_ACCOUNT, EVENT_PRIVACY, StallSale}, locale::Locale, roster::VISIBLE};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

#[derive(Clone, Copy)]
pub(super) enum Channel {
    Discord,
    Push,
    Telegram,
}

const CHANNELS: [Channel; 3] = [Channel::Discord, Channel::Push, Channel::Telegram];

impl Channel {
    fn table(self) -> &'static str {
        match self {
            Self::Discord => "discord_alert_deliveries",
            Self::Push => "push_alert_deliveries",
            Self::Telegram => "telegram_alert_deliveries",
        }
    }

    fn recipient_filter(self) -> &'static str {
        match self {
            Self::Discord | Self::Telegram => "q.recipient=?1",
            Self::Push => "q.device IN (SELECT id FROM push_devices WHERE player=?1)",
        }
    }
}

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

fn follows_watch_list(rules: &Preferences, label: Option<&str>) -> bool {
    label.map(normalized_term).is_some_and(|label| {
        rules.watch_terms.as_deref().unwrap_or_default().iter()
            .any(|term| !term.is_empty() && label.contains(term.as_str()))
    })
}

pub(super) fn cancel_withdrawn_rules(tx: &Transaction<'_>, player: i64, rules: &Preferences) -> Result<()> {
    for channel in CHANNELS {
        let (table, recipient) = (channel.table(), channel.recipient_filter());
        let mut query = tx.prepare(&format!(
            "SELECT q.id,q.kind,e.label,c.owner_id FROM {table} q
             JOIN character_events e ON e.id=q.event JOIN sroster_character c ON c.id=e.character
             WHERE {recipient} AND q.state='queued'",
        ))?;
        let mut withdrawn = Vec::new();
        for row in query.query_map([player], |row| Ok((
            row.get::<_, i64>(0)?, row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?, row.get::<_, i64>(3)?,
        )))? {
            let (id, kind, label, owner) = row?;
            let enabled = if kind == ITEM_WATCH {
                follows_watch_list(rules, label.as_deref())
            } else {
                rules.kinds.contains(&kind)
            };
            if !enabled || (owner != player && !rules.shared) {
                withdrawn.push(id);
            }
        }
        let mut update = tx.prepare(&format!("UPDATE {table} SET state='cancelled' WHERE id=?1 AND state='queued'"))?;
        for id in withdrawn {
            update.execute([id])?;
        }
    }
    Ok(())
}

pub(crate) fn cancel_without_grant(tx: &Transaction<'_>, owner: i64, player: i64) -> Result<()> {
    for channel in CHANNELS {
        let (table, recipient) = (channel.table(), channel.recipient_filter());
        tx.execute(&format!(
            "UPDATE {table} AS q
             SET state=CASE WHEN q.state='queued' THEN 'cancelled' ELSE q.state END, retry_cancelled=1
             WHERE {recipient} AND q.state IN ('queued','sending') AND q.retry_cancelled=0
             AND EXISTS(SELECT 1 FROM character_events e JOIN sroster_character c ON c.id=e.character
                 WHERE e.id=q.event AND c.owner_id=?2 AND c.owner_id!=?1
                 AND (e.account IS NOT c.account_id OR NOT {VISIBLE}))",
        ), params![player, owner])?;
    }
    Ok(())
}

pub(super) fn finish_attempt(
    tx: &Transaction<'_>, channel: Channel, id: i64, state: &str, due: i64,
) -> Result<()> {
    // A rate limit requests a new attempt. Other outcomes describe the claimed send.
    tx.execute(&format!(
        "UPDATE {} SET state=CASE WHEN ?2='queued' AND retry_cancelled=1 THEN 'cancelled' ELSE ?2 END,
         due=?3 WHERE id=?1 AND state='sending'", channel.table(),
    ), params![id, state, due])?;
    Ok(())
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
            Ok(matched.filter(|(_, label)| kind != ITEM_WATCH || follows_watch_list(&rules, label.as_deref()))
                .map(|(content, _)| content))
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

    #[tokio::test]
    async fn withdrawing_general_rules_cancels_pending_sends_without_replaying_them() {
        use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
        use serde_json::{Value, json};
        use tower::ServiceExt;

        let (_temp, app, recipient) = crate::tests::fixture().await;
        let queues = [
            ("discord_alert_deliveries", "recipient=2", "recipient=1", "recipient,revision", "2,1"),
            ("push_alert_deliveries", "device='recipient'", "device='other'", "device", "'recipient'"),
            ("telegram_alert_deliveries", "recipient=2", "recipient=1", "recipient,revision", "2,1"),
        ];
        app.db(move |db| {
            db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
                    VALUES(2,'Second PC','second',CURRENT_TIMESTAMP,2);
                INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                    VALUES(2,'Owned reporter','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
                INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(1,1,1,X'01'),(2,1,1,X'02');
                INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                    VALUES('other',1,'other-endpoint','other-browser','fixture',X'01','vapid','First device',unixepoch()),
                          ('recipient',2,'endpoint','browser','fixture',X'02','vapid','Second device',unixepoch());
                INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                    VALUES(1,1,10,X'01',X'02','[\"death\"]'),
                          (2,1,10,X'03',X'04','[\"death\",\"unique\",\"item_watch\",\"reminder\"]');
                INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,watch_terms)
                    VALUES(2,1,1,1,'[\"death\",\"unique\"]','[\"élixir\",\"élixir potion\",\"astral\"]');
                INSERT INTO notes VALUES('note',2,'Note','Body',0,'[]',1,1);
                INSERT INTO note_reminders(note,id,kind,threshold) VALUES('note','reminder','time',1);
                UPDATE note_reminders SET fired=unixepoch() WHERE note='note';")?;

            for (character, key, kind, label) in [
                (1, "shared-death", "death", None),
                (1, "shared-unique", "unique", None),
                (2, "owned-death", "death", None),
                (2, "owned-unique", "unique", None),
                (2, "still-watched", "item_pickup", Some("ÉLIXIR  Potion")),
                (2, "removed-watch", "item_pickup", Some("Astral Token")),
                (2, "already-sent", "death", None),
                (2, "already-claimed", "death", None),
            ] {
                let id = db.query_row("INSERT INTO character_events(character,at,event_key,kind,label)
                    VALUES(?1,unixepoch(),?2,?3,?4) RETURNING id", params![character,key,kind,label], |row| row.get(0))?;
                super::super::event(db, id, kind)?;
            }
            for (table, scope, _, target, values) in queues {
                db.execute(&format!("INSERT INTO {table}({target},kind,occurred_at,created,due)
                    VALUES({values},'test',unixepoch(),unixepoch(),unixepoch())"), [])?;
                assert_eq!(db.query_row(&format!("SELECT count(*) FROM {table} WHERE {scope} AND state='queued'"),
                    [], |row| row.get::<_, i64>(0))?, 10);
                for (key, state) in [("already-sent", "sent"), ("already-claimed", "sending")] {
                    db.execute(&format!("UPDATE {table} SET state=?1 WHERE {scope} AND event=(
                        SELECT id FROM character_events WHERE event_key=?2)"), params![state,key])?;
                }
            }
            Ok(())
        }).await.unwrap();

        let api = crate::router(app.clone());
        let save = async |revision, shared, kinds: &[&str], watch: &[&str]| {
            api.clone().oneshot(Request::put("/api/alerts/settings")
                .header("cookie", format!("sroster_session={recipient}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(json!({"revision":revision,"in_app":true,"shared":shared,
                    "kinds":kinds,"watch_terms":watch}).to_string())).unwrap()).await.unwrap().status()
        };
        assert_eq!(save(1, false, &["unique"], &[" ÉLIXIR   potion "]).await, StatusCode::OK);
        assert_eq!(save(1, false, &[], &[]).await, StatusCode::CONFLICT);
        assert_eq!(save(2, true, &["death", "unique"], &["élixir", "astral"]).await, StatusCode::OK);

        app.db(move |db| {
            let new_event = db.query_row("INSERT INTO character_events(character,at,event_key,kind)
                VALUES(2,unixepoch(),'new-death','death') RETURNING id", [], |row| row.get(0))?;
            super::super::event(db, new_event, "death")?;
            for (table, scope, other, _, _) in queues {
                let mut state = db.prepare(&format!("SELECT state FROM {table} WHERE {scope}
                    AND event=(SELECT id FROM character_events WHERE event_key=?1)"))?;
                for (key, expected) in [
                    ("shared-death", "cancelled"), ("owned-death", "cancelled"),
                    ("shared-unique", "cancelled"), ("owned-unique", "queued"),
                    ("still-watched", "queued"), ("removed-watch", "cancelled"),
                    ("already-sent", "sent"), ("already-claimed", "sending"), ("new-death", "queued"),
                ] {
                    assert_eq!(state.query_row([key], |row| row.get::<_, String>(0))?, expected, "{table} {key}");
                }
                let untouched: i64 = db.query_row(&format!("SELECT count(*) FROM {table}
                    WHERE state='queued' AND (({scope} AND kind IN ('test','reminder')) OR ({other} AND kind='death'))"),
                    [], |row| row.get(0))?;
                assert_eq!(untouched, 3, "{table}");
            }
            Ok(())
        }).await.unwrap();
        let inbox = api.oneshot(Request::get("/api/alerts")
            .header("cookie", format!("sroster_session={recipient}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(inbox.status(), StatusCode::OK);
        let body: Value = serde_json::from_slice(&to_bytes(inbox.into_body(), 16_384).await.unwrap()).unwrap();
        assert_eq!(body["alerts"].as_array().unwrap().len(), 9);
    }

    #[tokio::test]
    async fn revoking_or_renewing_shares_does_not_replay_old_outbound_alerts() {
        use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
        use rusqlite::TransactionBehavior;
        use serde_json::{Value, json};
        use tower::ServiceExt;

        let (_temp, app, friend) = crate::tests::fixture().await;
        let owner_session = crate::auth::random();
        let owner_digest = crate::auth::digest(&owner_session);
        let code = uuid::Uuid::new_v4().simple().to_string();
        let friend_code = code.clone();
        let account_grant = app.db(move |db| {
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
            db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [friend_code])?;
            db.execute_batch("INSERT INTO sroster_gameaccount VALUES(7,'Legion',10,1);
                UPDATE sroster_character SET account_id=7 WHERE id=1;
                INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
                    VALUES(2,'Second PC','second',CURRENT_TIMESTAMP,2);
                INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples,account_id)
                    VALUES(2,'Wizard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]',7),
                          (3,'Own reporter','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]',NULL);
                INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'01');
                INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                    VALUES('friend-device',2,'endpoint','browser','fixture',X'02','vapid','Push device',unixepoch());
                INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                    VALUES(2,1,10,X'03',X'04','[\"unique\"]');
                INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
                    VALUES(2,1,1,1,'[\"unique\"]');")?;
            let grant = db.query_row("INSERT INTO sroster_friendgrant(access,account_id,grantee_id)
                VALUES('read',7,2) RETURNING id", [], |row| row.get::<_, i64>(0))?;
            for (character, key) in [(1, "overlap"), (1, "throttled"), (1, "in-flight"),
                (2, "account-only"), (3, "owned")] {
                enqueue_unique(db, character, key)?;
            }
            for channel in CHANNELS {
                db.execute(&format!("UPDATE {} SET state='sending',attempts=1,attempted_at=unixepoch()
                    WHERE event IN (SELECT id FROM character_events WHERE event_key IN ('throttled','in-flight'))",
                    channel.table()), [])?;
            }
            Ok(grant)
        }).await.unwrap();

        let api = crate::router(app.clone());
        let post = async |path: &str, body: Value| {
            let response = api.clone().oneshot(Request::post(path)
                .header("cookie", format!("sroster_session={owner_session}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
        };
        post(&format!("/api/grants/{account_grant}/revoke"), json!({})).await;
        let inbox = api.clone().oneshot(Request::get("/api/alerts")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(inbox.status(), StatusCode::OK);
        let inbox: Value = serde_json::from_slice(&to_bytes(inbox.into_body(), 16_384).await.unwrap()).unwrap();
        let receipts = inbox["alerts"].as_array().unwrap();
        assert!(receipts.iter().any(|alert| alert["label"] == "overlap"));
        assert!(receipts.iter().all(|alert| alert["label"] != "account-only"));
        app.db(|db| {
            for channel in CHANNELS {
                assert_eq!(delivery_state(db, channel, "account-only")?, ("cancelled".to_owned(), true));
                assert_eq!(delivery_state(db, channel, "overlap")?, ("queued".to_owned(), false));
                assert_eq!(delivery_state(db, channel, "throttled")?, ("sending".to_owned(), false));
            }
            db.execute("INSERT INTO friend_grant_expirations(grant_id,expires_at)
                SELECT id,unixepoch() FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
            Ok(())
        }).await.unwrap();
        post("/api/grants", json!({"scope":"character","access":"read","targets":[1],
            "friend_code":code,"duration_seconds":null})).await;
        post("/api/grants", json!({"scope":"account","access":"read","targets":[7],"friend_code":code})).await;

        app.db(|db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            enqueue_unique(&tx, 2, "new-share")?;
            let now = chrono::Utc::now().timestamp();
            for channel in CHANNELS {
                for (key, outcome) in [("throttled", "queued"), ("in-flight", "sent")] {
                    let id: i64 = tx.query_row(&format!("SELECT q.id FROM {} q JOIN character_events e ON e.id=q.event
                        WHERE e.event_key=?1", channel.table()), [key], |row| row.get(0))?;
                    assert_eq!(delivery_state(&tx, channel, key)?, ("sending".to_owned(), true));
                    finish_attempt(&tx, channel, id, outcome, now + 5)?;
                }
                for (key, state, cancelled) in [
                    ("account-only", "cancelled", true), ("overlap", "cancelled", true),
                    ("throttled", "cancelled", true), ("in-flight", "sent", true),
                    ("owned", "queued", false), ("new-share", "queued", false),
                ] {
                    assert_eq!(delivery_state(&tx, channel, key)?, (state.to_owned(), cancelled), "{} {key}", channel.table());
                }
            }
            tx.commit()?;
            Ok(())
        }).await.unwrap();
    }

    fn enqueue_unique(db: &Connection, character: i64, key: &str) -> Result<()> {
        let event = db.query_row("INSERT INTO character_events(character,account,at,event_key,kind,label)
            SELECT id,account_id,unixepoch(),?2,'unique',?2 FROM sroster_character WHERE id=?1 RETURNING id",
            params![character, key], |row| row.get(0))?;
        super::super::event(db, event, "unique")?;
        Ok(())
    }

    fn delivery_state(db: &Connection, channel: Channel, key: &str) -> Result<(String, bool)> {
        Ok(db.query_row(&format!("SELECT q.state,q.retry_cancelled FROM {} q JOIN character_events e ON e.id=q.event
            WHERE e.event_key=?1", channel.table()), [key], |row| Ok((row.get(0)?, row.get(1)?)))?)
    }
}
