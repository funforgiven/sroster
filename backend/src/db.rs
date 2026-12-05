mod commands;
mod grants;

use std::{path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::json;
use tokio::sync::{broadcast, watch};

use crate::{containers::live::FRESH_SECONDS, roster::ONLINE_SECONDS};

const SCHEMA_VERSION: i64 = 159;

#[derive(Clone)]
pub struct App {
    pub path: Arc<PathBuf>,
    pub origin: Arc<str>,
    pub changes: watch::Sender<u64>,
    pub(crate) view_changes: broadcast::Sender<crate::live::Change>,
    pub(crate) discord: Option<Arc<crate::alerts::discord::Discord>>,
    pub(crate) push: Option<Arc<crate::alerts::push::Push>>,
    pub(crate) telegram: Option<Arc<crate::alerts::telegram::Telegram>>,
    pub(crate) feedback: crate::feedback::Config,
    pub(crate) terrain: Option<Arc<crate::map::terrain::Terrain>>,
    pub(crate) monster_spawns: Option<Arc<crate::map::spawn_catalog::Catalog>>,
    pub(crate) job_routes: Option<Arc<crate::map::native::job::Planner>>,
    pub(crate) item_art: Option<Arc<crate::item_cards::art::Art>>,
    pub(crate) native_assets: Option<Arc<crate::native_assets::Assets>>,
    pub(crate) public_market_servers: Arc<[String]>,
    pub(crate) market_listing_signer: Arc<ring::hmac::Key>,
    pub(crate) schedule_target_signer: Arc<ring::hmac::Key>,
    pub(crate) live_measurements: Arc<crate::live_measurements::Measurements>,
    pub(crate) combat: Arc<crate::combat::Combat>,
    pub(crate) matching_passwords: Arc<crate::commands::matching_password::Secrets>,
    pub(crate) world3d: Arc<crate::world3d::World3d>,
    pub(crate) recipient_email_key: Option<Arc<ring::hmac::Key>>,
}

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub &'static str);

pub type Result<T> = std::result::Result<T, ApiError>;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        if matches!(error, rusqlite::Error::QueryReturnedNoRows) {
            Self(StatusCode::NOT_FOUND, "Resource unavailable.")
        } else {
            eprintln!("SQLite operation failed ({:?}).", error.sqlite_error_code());
            Self(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Database operation failed.",
            )
        }
    }
}

fn initialize(db: &mut Connection) -> Result<()> {
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=OFF;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Database requires a newer Sroster version.",
        ));
    }
    let staged = commands::stage(&tx, version)?;
    let staged_grants = grants::stage(&tx, version)?;
    let legacy_stall_prices = tx.prepare(
        "SELECT 1 FROM pragma_table_info('stall_items') WHERE name='unit_gold' AND \"notnull\"=1",
    )?.exists([])?;
    if legacy_stall_prices {
        tx.execute_batch("ALTER TABLE stall_items RENAME TO stall_items_legacy")?;
    }
    let legacy_consignment = version < 140 && tx.prepare(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='consignment_frames'
            AND sql LIKE '%report_at >= observed_at%'",
    )?.exists([])?;
    if legacy_consignment {
        tx.execute_batch("ALTER TABLE consignment_frames RENAME TO prior_consignment_frames")?;
    }
    let new_gold_samples = !tx
        .prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='gold_samples'")?
        .exists([])?;
    let old_routes = version < 105 && tx.prepare(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='native_route_requests'",
    )?.exists([])?;
    if old_routes {
        tx.execute_batch("CREATE TEMP TABLE prior_native_routes AS SELECT * FROM native_route_requests;
            DROP TABLE native_route_requests;")?;
    }
    let old_monster_areas = tx.prepare(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='monster_area_sightings'
            AND NOT EXISTS (SELECT 1 FROM sqlite_schema WHERE type='index' AND name='monster_area_sightings_cell_height')",
    )?.exists([])?;
    if old_monster_areas {
        tx.execute_batch("CREATE TEMP TABLE prior_monster_areas AS SELECT * FROM monster_area_sightings;
            DROP TRIGGER IF EXISTS reset_monster_area_scope;
            DROP TABLE monster_area_sightings;")?;
    }
    let expand_live_inventory = version < 122 && tx.prepare("SELECT 1 FROM sqlite_schema
        WHERE type='table' AND name='live_inventory_frames' AND sql NOT LIKE '%job_pouch%'")?.exists([])?;
    if expand_live_inventory {
        tx.execute_batch("DROP VIEW IF EXISTS current_carried_inventory;
            DROP VIEW IF EXISTS inventory_display_containers;
            DROP VIEW IF EXISTS current_live_inventory;
            ALTER TABLE live_inventory_frames RENAME TO prior_live_inventory_frames;")?;
    }
    if tx.prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='command_accounts'")?.exists([])?
        && !tx.prepare("SELECT 1 FROM pragma_table_info('command_accounts') WHERE name='game_session'")?.exists([])?
    {
        tx.execute_batch("DROP TRIGGER IF EXISTS capture_command_account;
            ALTER TABLE command_accounts ADD COLUMN game_session TEXT;")?;
    }
    let old_town_estimates = version < 145 && tx.prepare("SELECT 1 FROM sqlite_schema
        WHERE type='table' AND name='gold_town_estimates'")?.exists([])?
        && !tx.prepare("SELECT 1 FROM pragma_table_info('gold_town_estimates') WHERE name='from_at'")?.exists([])?;
    if old_town_estimates {
        tx.execute_batch("CREATE TEMP TABLE prior_gold_town_estimates AS
            SELECT character,account,at,change,balance FROM gold_town_estimates;
            DROP TABLE gold_town_estimates;")?;
    }
    tx.execute_batch(include_str!("schema.sql"))?;
    if old_town_estimates {
        tx.execute_batch("INSERT INTO gold_town_estimates(character,account,at,change,balance,from_at)
            SELECT t.character,t.account,t.at,t.change,t.balance,w.from_at FROM prior_gold_town_estimates t
            LEFT JOIN gold_stall_windows w ON w.character=t.character AND w.account IS t.account
                AND w.at=t.at AND w.town_residual IS NOT NULL;
            DROP TABLE prior_gold_town_estimates;")?;
    }
    if version < 143 {
        crate::combat::backfill_monster_totals(&tx)?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('training_frames') WHERE name='standalone'")?.exists([])? {
        tx.execute_batch("ALTER TABLE training_frames ADD COLUMN standalone TEXT
            CHECK(standalone IS NULL OR json_type(standalone)='object');")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('social_frames') WHERE name='game_disconnected_at'")?.exists([])? {
        tx.execute_batch("ALTER TABLE social_frames ADD COLUMN game_disconnected_at INTEGER CHECK(game_disconnected_at>0)")?;
    }
    if expand_live_inventory {
        let observed_at = if tx.prepare("SELECT 1 FROM pragma_table_info('prior_live_inventory_frames')
            WHERE name='observed_at'")?.exists([])? { "observed_at" } else { "NULL" };
        tx.execute_batch(&format!("INSERT INTO live_inventory_frames
            (character,kind,installation,account,game_session,report_at,observed_at,sequence,at,changed_at,contents)
            SELECT character,kind,installation,account,game_session,report_at,{observed_at},sequence,at,changed_at,contents
            FROM prior_live_inventory_frames;
            DROP TABLE prior_live_inventory_frames;"))?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('gameplay_commands') WHERE name='arrival_observed'")?.exists([])? {
        tx.execute_batch("ALTER TABLE gameplay_commands ADD COLUMN arrival_observed INTEGER NOT NULL DEFAULT 0
            CHECK(arrival_observed IN (0,1));")?;
    }
    if old_monster_areas {
        tx.execute_batch("INSERT INTO monster_area_sightings
            (character,installation,account,model,name,level,region,cell_x,cell_y,x,y,z,zone,seen_at)
            SELECT character,installation,account,model,name,level,region,cell_x,cell_y,x,y,z,zone,seen_at FROM prior_monster_areas;
            DROP TABLE prior_monster_areas;")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('native_route_requests') WHERE name='itinerary'")?.exists([])? {
        tx.execute_batch("ALTER TABLE native_route_requests ADD COLUMN itinerary TEXT
            CHECK(itinerary IS NULL OR json_type(itinerary)='object');")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('native_route_requests') WHERE name='walk_on_preview'")?.exists([])? {
        tx.execute_batch("ALTER TABLE native_route_requests ADD COLUMN walk_on_preview TEXT
            CHECK(walk_on_preview IS NULL OR (script IS NULL AND json_type(walk_on_preview)='object'));")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('native_route_requests') WHERE name='walk_on_steps'")?.exists([])? {
        tx.execute_batch("ALTER TABLE native_route_requests ADD COLUMN walk_on_steps TEXT
            CHECK(walk_on_steps IS NULL OR (script IS NOT NULL AND json_type(walk_on_steps)='array'));")?;
    }
    if legacy_stall_prices {
        tx.execute_batch("INSERT INTO stall_items(character,slot,name,search_name,category,quantity,unit_gold)
            SELECT character,slot,name,search_name,category,quantity,unit_gold FROM stall_items_legacy;
            DROP TABLE stall_items_legacy;")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('stall_items') WHERE name='details'")?.exists([])? {
        tx.execute_batch("ALTER TABLE stall_items ADD COLUMN details TEXT
            CHECK(details IS NULL OR json_type(details)='object');")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('character_stalls') WHERE name='native'")?.exists([])? {
        tx.execute_batch("ALTER TABLE character_stalls ADD COLUMN native INTEGER NOT NULL DEFAULT 0 CHECK(native IN (0,1))")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('stall_sales') WHERE name='sale_session'")?.exists([])? {
        tx.execute_batch("ALTER TABLE stall_sales ADD COLUMN sale_installation INTEGER REFERENCES sroster_installation(id);
            ALTER TABLE stall_sales ADD COLUMN sale_session TEXT;
            ALTER TABLE stall_sales ADD COLUMN balance_from_at INTEGER CHECK(balance_from_at>0);")?;
    }
    if legacy_consignment {
        let revisioned = tx.prepare(
            "SELECT 1 FROM pragma_table_info('prior_consignment_frames') WHERE name='revision'",
        )?.exists([])?;
        let revision = if revisioned { "revision,has_list" } else { "0,1" };
        tx.execute_batch(&format!("INSERT INTO consignment_frames
            (character,installation,account,session,observed_at,report_at,items,revision,has_list)
            SELECT character,installation,account,session,observed_at,report_at,items,{revision}
            FROM prior_consignment_frames;
            DROP TABLE prior_consignment_frames;"))?;
    } else if !tx.prepare("SELECT 1 FROM pragma_table_info('consignment_frames') WHERE name='revision'")?.exists([])? {
        tx.execute_batch("ALTER TABLE consignment_frames ADD COLUMN revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0);
            ALTER TABLE consignment_frames ADD COLUMN has_list INTEGER NOT NULL DEFAULT 1 CHECK(has_list IN (0,1));")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('sroster_friendgrant') WHERE name='permissions'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE sroster_friendgrant ADD COLUMN permissions TEXT NOT NULL
            DEFAULT '[]' CHECK(json_type(permissions)='array')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('pick_rule_frames') WHERE name='source'")?.exists([])? {
        tx.execute_batch("ALTER TABLE pick_rule_frames ADD COLUMN source TEXT NOT NULL DEFAULT 'personal'
            CHECK(source IN ('personal','locale_shared'))")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('training_script_catalogs') WHERE name='saved_area_choices'")?.exists([])? {
        tx.execute_batch("ALTER TABLE training_script_catalogs ADD COLUMN saved_area_choices TEXT
            CHECK(saved_area_choices IS NULL OR json_type(saved_area_choices)='array')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('character_admissions') WHERE name='report_after'")?.exists([])? {
        tx.execute_batch("ALTER TABLE character_admissions ADD COLUMN report_after INTEGER")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('character_admissions') WHERE name='deleted_game_session'")?.exists([])? {
        tx.execute_batch("ALTER TABLE character_admissions ADD COLUMN deleted_game_session TEXT")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('oidc_attempts') WHERE name='feedback_entry'")?.exists([])? {
        tx.execute_batch("ALTER TABLE oidc_attempts ADD COLUMN feedback_entry TEXT;")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('oidc_attempts') WHERE name='notification_target'")?.exists([])? {
        tx.execute_batch("ALTER TABLE oidc_attempts ADD COLUMN notification_target TEXT;")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('character_events') WHERE name='private_owner'")?.exists([])? {
        tx.execute_batch("ALTER TABLE character_events ADD COLUMN private_owner INTEGER REFERENCES sroster_player(id) ON DELETE CASCADE")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('character_events') WHERE name='wallet_since'")?.exists([])? {
        tx.execute_batch("ALTER TABLE character_events ADD COLUMN wallet_since INTEGER")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('character_events') WHERE name='game_locale'")?.exists([])? {
        tx.execute_batch("ALTER TABLE character_events ADD COLUMN game_locale INTEGER CHECK(game_locale BETWEEN 1 AND 255)")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('drop_items') WHERE name='facts'")?.exists([])? {
        tx.execute_batch("ALTER TABLE drop_items ADD COLUMN facts TEXT CHECK(facts IS NULL OR json_valid(facts))")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('roster_columns') WHERE name='widths'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE roster_columns ADD COLUMN widths TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(widths))")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('appearance_preferences') WHERE name='icon_style'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE appearance_preferences ADD COLUMN icon_style TEXT NOT NULL DEFAULT 'standard'
            CHECK(icon_style IN ('standard','soft_color','color_badge'))")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('appearance_preferences') WHERE name='theme'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE appearance_preferences ADD COLUMN theme TEXT NOT NULL DEFAULT 'system'
            CHECK(theme IN ('light','dark','system'))")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('appearance_preferences') WHERE name='locale'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE appearance_preferences ADD COLUMN locale TEXT
            CHECK(locale IN ('en','tr','de','es','pt-BR'))")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('appearance_preferences') WHERE name='alchemy_show_all_items'")?.exists([])? {
        tx.execute_batch("ALTER TABLE appearance_preferences ADD COLUMN alchemy_show_all_items INTEGER NOT NULL DEFAULT 0
            CHECK(alchemy_show_all_items IN (0,1))")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('item_picture_links') WHERE name='locale'")?.exists([])? {
        tx.execute_batch("ALTER TABLE item_picture_links ADD COLUMN locale TEXT NOT NULL DEFAULT 'en'
            CHECK(locale IN ('en','tr','de','es','pt-BR'))")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('item_picture_links') WHERE name='icon_png'")?.exists([])? {
        tx.execute_batch("ALTER TABLE item_picture_links ADD COLUMN icon_png BLOB
            CHECK(icon_png IS NULL OR length(icon_png) <= 65536);")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('progress_intervals') WHERE name='job_xp_gain'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE progress_intervals ADD COLUMN job_xp_gain INTEGER")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('progress_intervals') WHERE name='job_levels_gain'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE progress_intervals ADD COLUMN job_levels_gain REAL")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('progress_intervals') WHERE name='botting_spans'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE progress_intervals ADD COLUMN botting_spans TEXT
            CHECK(botting_spans IS NULL OR json_valid(botting_spans))")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('protection_frames') WHERE name='revision'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE protection_frames ADD COLUMN revision TEXT")?;
    }
    if version == 35
        && !tx.prepare("SELECT 1 FROM pragma_table_info('training_frames') WHERE name='area_revision'")?.exists([])?
    {
        tx.execute_batch("ALTER TABLE training_frames ADD COLUMN area_revision TEXT")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('training_frames') WHERE name='conditions'")?.exists([])? {
        tx.execute_batch("ALTER TABLE training_frames ADD COLUMN conditions TEXT CHECK(conditions IS NULL OR json_type(conditions)='array')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('training_frames') WHERE name='condition_revision'")?.exists([])? {
        tx.execute_batch("ALTER TABLE training_frames ADD COLUMN condition_revision TEXT")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('training_frames') WHERE name='flowers'")?.exists([])? {
        tx.execute_batch("ALTER TABLE training_frames ADD COLUMN flowers TEXT CHECK(flowers IS NULL OR json_type(flowers)='object')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('training_frames') WHERE name='flower_revision'")?.exists([])? {
        tx.execute_batch("ALTER TABLE training_frames ADD COLUMN flower_revision TEXT")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('quest_rule_frames') WHERE name='script_catalog'")?.exists([])? {
        tx.execute_batch("ALTER TABLE quest_rule_frames ADD COLUMN script_catalog TEXT
            CHECK(script_catalog IS NULL OR json_type(script_catalog)='object')")?;
    }
    if !tx
        .prepare(
            "SELECT 1 FROM pragma_table_info('history_mark_targets') WHERE name='last_report'",
        )?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE history_mark_targets ADD COLUMN last_report INTEGER;")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('inventory_containers') WHERE name='changed_at'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE inventory_containers ADD COLUMN changed_at INTEGER")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('live_inventory_frames') WHERE name='observed_at'")?.exists([])? {
        tx.execute_batch("ALTER TABLE live_inventory_frames ADD COLUMN observed_at INTEGER")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('live_inventory_frames') WHERE name='job_units'")?.exists([])? {
        tx.execute_batch("ALTER TABLE live_inventory_frames ADD COLUMN job_units TEXT
            CHECK(job_units IS NULL OR job_units='null' OR
                (json_type(job_units)='integer' AND CAST(job_units AS INTEGER) BETWEEN 0 AND 9007199254740991))")?;
    }
    if version < 157 {
        tx.execute_batch("DROP VIEW IF EXISTS current_carried_inventory;
            DROP VIEW IF EXISTS inventory_display_containers;
            DROP VIEW IF EXISTS current_live_inventory;")?;
    }
    tx.execute_batch(&format!("CREATE VIEW IF NOT EXISTS current_live_inventory AS
        SELECT f.character,f.kind,f.installation,f.account,coalesce(r.renewed_at,f.at) AS at,
            f.changed_at,f.contents,CASE WHEN r.renewed_at IS NULL THEN f.observed_at ELSE r.observed_at END AS observed_at,f.job_units
        FROM live_inventory_frames f JOIN sroster_character c ON c.id=f.character AND c.installation_id=f.installation
          AND c.account_id IS f.account
          AND (c.reported_at=f.report_at OR c.latest->>'previous_snapshot_at'=f.report_at)
        JOIN sroster_installation i ON i.id=f.installation AND i.revoked_at IS NULL
        JOIN social_frames s ON s.character=f.character AND s.installation=f.installation
          AND s.account IS f.account AND s.session=f.game_session AND s.game_disconnected_at IS NULL
        LEFT JOIN live_inventory_leases r ON r.character=f.character AND r.report_at=f.report_at
          AND r.frame_sequence=f.sequence AND r.credential_digest=i.credential_digest
        WHERE coalesce(r.renewed_at,f.at)>unixepoch()-{FRESH_SECONDS} AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS};
        CREATE VIEW IF NOT EXISTS inventory_display_containers AS
        SELECT character,kind,installation,account,at,changed_at,contents,1 AS live FROM current_live_inventory
        UNION ALL
        SELECT d.character,d.kind,d.installation,d.account,d.at,d.changed_at,d.contents,0 AS live
        FROM inventory_containers d WHERE NOT EXISTS(
            SELECT 1 FROM current_live_inventory f WHERE f.character=d.character AND f.kind=d.kind
        );
        CREATE VIEW IF NOT EXISTS current_carried_inventory AS
        SELECT c.id AS character,c.reported_at AS report_at,coalesce(l.at,d.at,c.reported_at) AS at,
            coalesce(l.observed_at,c.reported_at) AS observed_at,
            coalesce(l.changed_at,d.changed_at,d.at,c.reported_at) AS changed_at,l.character IS NOT NULL AS live,
            (l.character IS NOT NULL OR d.character IS NOT NULL) AS has_container,
            CASE WHEN l.character IS NOT NULL THEN l.contents ELSE d.contents END AS contents,
            CASE WHEN l.character IS NOT NULL THEN json_extract(l.contents,'$.items')
                 WHEN d.character IS NOT NULL THEN json_extract(d.contents,'$.items')
                 ELSE json_extract(c.latest,'$.inventory') END AS items
        FROM sroster_character c LEFT JOIN current_live_inventory l ON l.character=c.id AND l.kind='carried'
        LEFT JOIN inventory_containers d ON d.character=c.id AND d.kind='carried' AND d.at=c.reported_at
            AND d.installation=c.installation_id AND d.account IS c.account_id;"))?;
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('alert_preferences') WHERE name='no_progress_minutes'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE alert_preferences ADD COLUMN no_progress_minutes INTEGER NOT NULL DEFAULT 15
            CHECK(no_progress_minutes IN (1,5,10,15,20,30,60))")?;
    } else if tx.prepare(
        "SELECT 1 FROM sqlite_schema WHERE name='alert_preferences' AND type='table'
         AND sql LIKE '%no_progress_minutes IN (10,15,20,30,60)%'",
    )?.exists([])? {
        tx.execute_batch("ALTER TABLE alert_preferences RENAME COLUMN no_progress_minutes TO prior_no_progress_minutes;
            ALTER TABLE alert_preferences ADD COLUMN no_progress_minutes INTEGER NOT NULL DEFAULT 15
                CHECK(no_progress_minutes IN (1,5,10,15,20,30,60));
            UPDATE alert_preferences SET no_progress_minutes=prior_no_progress_minutes;
            ALTER TABLE alert_preferences DROP COLUMN prior_no_progress_minutes;")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('alert_preferences') WHERE name='watch_terms'")?.exists([])? {
        tx.execute_batch("ALTER TABLE alert_preferences ADD COLUMN watch_terms TEXT NOT NULL DEFAULT '[]' CHECK(json_type(watch_terms)='array')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('alert_preferences') WHERE name='watch_term_labels'")?.exists([])? {
        tx.execute_batch("ALTER TABLE alert_preferences ADD COLUMN watch_term_labels TEXT CHECK(json_type(watch_term_labels)='array')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('alchemy_attempts') WHERE name='model'")?.exists([])? {
        tx.execute_batch("ALTER TABLE alchemy_attempts ADD COLUMN model INTEGER CHECK(model BETWEEN 1 AND 4294967295)")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('alchemy_attempts') WHERE name='stone'")?.exists([])? {
        tx.execute_batch("ALTER TABLE alchemy_attempts ADD COLUMN stone TEXT CHECK(json_type(stone)='object')")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('native_console_log') WHERE name='label'")?.exists([])? {
        tx.execute_batch("ALTER TABLE native_console_log ADD COLUMN label TEXT;
            ALTER TABLE native_console_log ADD COLUMN sp INTEGER;")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('native_console_log') WHERE name='version'")?.exists([])? {
        tx.execute_batch("ALTER TABLE native_console_log ADD COLUMN version TEXT;
            ALTER TABLE native_console_log ADD COLUMN python_version TEXT;")?;
    }
    if old_routes {
        let legacy_column = |column: &str| -> Result<String> {
            Ok(if tx.prepare("SELECT 1 FROM pragma_table_info('prior_native_routes') WHERE name=?1")?.exists([column])? {
                column.into()
            } else {
                "NULL".into()
            })
        };
        let (account, fares) = (legacy_column("account")?, legacy_column("teleport_fares")?);
        tx.execute_batch(&format!("INSERT INTO native_route_requests
            (id,actor,character,installation,account,destination,mode,status,created,expires,dispatched,script,teleport_fares)
            SELECT id,actor,character,installation,{account},destination,mode,status,created,expires,dispatched,script,{fares}
            FROM prior_native_routes; DROP TABLE prior_native_routes;"))?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('saved_route_scripts') WHERE name='fare_quote'")?.exists([])? {
        tx.execute_batch("ALTER TABLE saved_route_scripts ADD COLUMN fare_quote TEXT
            CHECK(fare_quote IS NULL OR json_type(fare_quote)='object')")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('note_reminders') WHERE name='armed_after'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE note_reminders ADD COLUMN armed_after INTEGER")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('note_reminders') WHERE name='cause'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE note_reminders ADD COLUMN cause TEXT
            CHECK(cause IS NULL OR (kind='offline' AND cause IN ('game_disconnect','report_timeout')))")?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('map_event_positions') WHERE name='zone'")?
        .exists([])?
    {
        tx.execute_batch("ALTER TABLE map_event_positions ADD COLUMN zone TEXT
            CHECK(zone IS NULL OR length(zone) BETWEEN 1 AND 120)")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('map_event_positions') WHERE name='z'")?.exists([])? {
        tx.execute_batch("ALTER TABLE map_event_positions ADD COLUMN z REAL
            CHECK(z IS NULL OR z BETWEEN -1000000 AND 1000000)")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('map_radar_frames') WHERE name='observer_region'")?.exists([])? {
        tx.execute_batch("ALTER TABLE map_radar_frames ADD COLUMN observer_region INTEGER CHECK(observer_region BETWEEN 1 AND 65535);
            ALTER TABLE map_radar_frames ADD COLUMN observer_z REAL CHECK(observer_z BETWEEN -1000000 AND 1000000);")?;
    }
    if !tx.prepare("SELECT 1 FROM pragma_table_info('map_radar_frames') WHERE name='location_epoch'")?.exists([])? {
        tx.execute_batch("ALTER TABLE map_radar_frames ADD COLUMN location_epoch INTEGER
            CHECK(location_epoch BETWEEN 0 AND 4294967295);")?;
    }
    if new_gold_samples {
        crate::gold::backfill(&tx, chrono::Utc::now().timestamp())?;
    }
    if !tx
        .prepare("SELECT 1 FROM pragma_table_info('gold_preferences') WHERE name='components'")?
        .exists([])?
    {
        tx.execute_batch(r#"ALTER TABLE gold_preferences ADD COLUMN components TEXT NOT NULL
            DEFAULT '{"picked_up":true,"other":true}' CHECK(json_valid(components));"#)?;
    }
    commands::restore(&tx, staged)?;
    grants::restore(&tx, staged_grants)?;
    if version < 111 {
        tx.execute_batch("DROP TABLE IF EXISTS tour_preferences;")?;
    }
    if version < 112 {
        tx.execute_batch("INSERT INTO installation_reports(installation,last_report_at)
            SELECT i.id,max(unixepoch(c.received_at)) FROM sroster_installation i
            JOIN sroster_character c ON c.installation_id=i.id AND c.owner_id=i.owner_id
            WHERE unixepoch(c.received_at)>=0 GROUP BY i.id
            ON CONFLICT(installation) DO NOTHING;")?;
    }
    if version < 131 {
        crate::market::reconcile_disconnected_stalls(&tx)?;
    }
    if version < 137 {
        tx.execute_batch("UPDATE chat_publishers SET channels='[]';
            UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=unixepoch()
            WHERE status='queued';")?;
    }
    if version < 139 {
        tx.execute_batch("INSERT INTO schedule_accounts(schedule,account)
            SELECT s.id,c.account_id FROM schedules s JOIN sroster_character c ON c.id=s.character
            WHERE c.account_id IS NOT NULL ON CONFLICT(schedule) DO NOTHING;")?;
    }
    if version < 141 {
        for table in ["discord_alert_deliveries", "push_alert_deliveries", "telegram_alert_deliveries"] {
            if !tx.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name='retry_cancelled'")?.exists([table])? {
                tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN retry_cancelled INTEGER
                    NOT NULL DEFAULT 0 CHECK(retry_cancelled IN (0,1))"))?;
            }
        }
    }
    if version < 158 {
        crate::roster::returns::backfill(&tx)?;
    }
    if version < 159 {
        tx.execute("DELETE FROM pick_rule_pickups", [])?;
        crate::pick_rules::index_pickups(&tx, None)?;
    }
    if version < SCHEMA_VERSION {
        if tx.prepare("PRAGMA foreign_key_check")?.exists([])? {
            return Err(ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Schema migration failed its reference check.",
            ));
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

impl App {
    pub async fn new(path: PathBuf, origin: String) -> Result<Self> {
        let (changes, _) = watch::channel(0);
        let (view_changes, _) = broadcast::channel(64);
        let app = Self {
            path: Arc::new(path),
            origin: origin.into(),
            changes,
            view_changes,
            discord: None,
            push: None,
            telegram: None,
            feedback: Default::default(),
            terrain: None,
            monster_spawns: None,
            job_routes: None,
            item_art: None,
            native_assets: None,
            public_market_servers: Arc::default(),
            market_listing_signer: Arc::new(ring::hmac::Key::new(
                ring::hmac::HMAC_SHA256, crate::auth::random().as_bytes(),
            )),
            schedule_target_signer: Arc::new(ring::hmac::Key::new(
                ring::hmac::HMAC_SHA256, crate::auth::random().as_bytes(),
            )),
            live_measurements: Arc::new(crate::live_measurements::Measurements::default()),
            combat: Arc::new(crate::combat::Combat::default()),
            matching_passwords: Arc::new(crate::commands::matching_password::Secrets::new()),
            world3d: Arc::new(crate::world3d::World3d::empty()),
            recipient_email_key: std::env::var("SROSTER_OIDC_CLIENT_SECRET").ok()
                .filter(|secret| !secret.is_empty())
                .map(|secret| Arc::new(crate::sharing::recipients::email_key(&secret))),
        };
        app.db(initialize).await?;
        Ok(app)
    }

    pub async fn db<T: Send + 'static>(
        &self,
        query: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let path = Arc::clone(&self.path);
        tokio::task::spawn_blocking(move || {
            let mut db = Connection::open(path.as_ref())?;
            db.busy_timeout(Duration::from_secs(10))?;
            db.pragma_update(None, "foreign_keys", true)?;
            query(&mut db)
        })
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable."))?
    }

    pub fn notify(&self) {
        self.changes
            .send_modify(|version| *version = version.wrapping_add(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_pick_filters_are_indexed_without_changing_native_or_user_choices() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(r#"DROP TABLE pick_rule_pickups;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO pick_rule_frames(character,installation,at,revision,rules) VALUES(1,1,30,'revision',
                '[{"id":7,"pick":false,"pet_pick":true},{"id":8,"pick":false,"pet_pick":false},{"id":9,"pick":null,"pet_pick":false}]');
            INSERT INTO roster_summary_preferences(player,settings)
                VALUES(1,'{"revision":3,"view":"table","visible":[],"drop_items":[]}');"#).unwrap();
        db.pragma_update(None,"user_version",SCHEMA_VERSION-1).unwrap();
        initialize(&mut db).unwrap();
        initialize(&mut db).unwrap();
        let flags = db.prepare("SELECT model,enabled FROM pick_rule_pickups ORDER BY model").unwrap()
            .query_map([], |r| Ok((r.get::<_,i64>(0)?, r.get::<_,Option<bool>>(1)?))).unwrap()
            .collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(flags, vec![(7, Some(true)), (9, None)]);
        let prefs = crate::organization::summary::snapshot(&db,1).unwrap();
        assert_eq!(prefs["revision"],3);
        assert_eq!(prefs["drop_mode"],"selected");
        assert_eq!(prefs["drop_period"],"24h");
    }

    #[test]
    fn version_147_creates_pending_receipts_alongside_existing_storage_windows() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE gold_pending_personal_transfers;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO gold_storage_windows(character,account,installation,session,from_at,at,opening,balance,bank_change,same_guild)
                VALUES(1,1,1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',10,30,100,50,50,1);
            PRAGMA user_version=146;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_,i64>(0)).unwrap(), SCHEMA_VERSION);
        assert!(db.prepare("SELECT 1 FROM gold_storage_windows WHERE character=1 AND at=30 AND bank_change=50")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM gold_pending_personal_transfers").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_146_preserves_receipts_while_starting_storage_window_capture() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE gold_pending_personal_transfers; DROP TABLE gold_storage_windows;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO character_events(character,account,event_key,at,kind,amount,wallet_since)
                VALUES(1,1,'report:30:storage_deposit',30,'storage_deposit',90,10);
            INSERT INTO gold_town_estimates VALUES(1,1,30,-20,100,10);
            PRAGMA user_version=145;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_,i64>(0)).unwrap(), SCHEMA_VERSION);
        assert!(!db.prepare("SELECT 1 FROM gold_storage_windows").unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM character_events WHERE kind='storage_deposit' AND amount=90")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM gold_town_estimates WHERE at=30 AND change=-20")
            .unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_145_recovers_only_known_merchant_opening_times() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE gold_town_estimates;
            CREATE TABLE gold_town_estimates(character INTEGER NOT NULL,account INTEGER,at INTEGER NOT NULL,
                change INTEGER NOT NULL CHECK(change!=0),balance INTEGER NOT NULL,PRIMARY KEY(character,at));
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO gold_town_estimates VALUES(1,1,20,20,120),(1,1,30,-20,100);
            INSERT INTO gold_stall_windows VALUES(1,1,1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',10,100,20,120,1,'20');
            PRAGMA user_version=144;").unwrap();
        initialize(&mut db).unwrap();
        let rows = db.prepare("SELECT at,from_at,change FROM gold_town_estimates ORDER BY at").unwrap()
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?, row.get::<_, i64>(2)?)))
            .unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(rows, [(20, Some(10), 20), (30, None, -20)]);
        db.execute("INSERT INTO gold_town_estimates VALUES(1,1,40,0,100,30)", []).unwrap();
    }

    #[test]
    fn version_144_preserves_existing_disconnect_receipts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE alert_disconnect_events;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,10,'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES(1,1,'legacy',10,'game_disconnect');
            INSERT INTO gameplay_alerts(id,recipient,event,kind,at,read_at) VALUES(1,1,1,'game_disconnect',10,20);
            PRAGMA user_version=143;").unwrap();
        initialize(&mut db).unwrap();
        let inbox = crate::alerts::inbox_snapshot(&db, 1).unwrap();
        assert_eq!(inbox["unread"], 0);
        assert_eq!(inbox["alerts"][0]["id"], 1);
        assert_eq!(inbox["alerts"][0]["characters"], serde_json::Value::Null);
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_143_groups_existing_encounters_by_native_model_and_keeps_latest_known_name() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(r#"DROP TRIGGER reset_combat_monster_totals;
            DROP TABLE combat_monster_totals;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,10,'{"combat_run":"capture"}','[]');
            INSERT INTO combat_encounters VALUES
                (1,'capture',5,5,'{"model":1933,"name":"Current name","hits":2,"damage":20}'),
                (1,'capture',2,8,'{"model":1933,"name":"Old name","hits":3,"damage":100}'),
                (1,'capture',6,9,'{"model":1933,"name":null,"hits":1,"damage":8}'),
                (1,'capture',3,7,'{"model":1934,"name":"Current name","hits":8,"damage":200}');
            PRAGMA user_version=142;"#).unwrap();
        initialize(&mut db).unwrap();
        let mut list = db.prepare("SELECT model,name,encounters,hits,damage FROM combat_monster_totals ORDER BY model").unwrap();
        let totals = list.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?, row.get::<_, i64>(3)?, row.get::<_, i64>(4)?)))
            .unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(totals, [(1933, "Current name".to_owned(), 3, 6, 128), (1934, "Current name".to_owned(), 1, 8, 200)]);
    }

    #[test]
    fn version_142_adds_the_combat_archive_and_cascades_character_deletion() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER reset_combat_encounters;
            DROP TABLE combat_encounters;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,10,'{}','[]');
            PRAGMA user_version=141;").unwrap();
        initialize(&mut db).unwrap();
        db.execute_batch("INSERT INTO combat_encounters VALUES(1,'capture',1,1,'{}');
            DELETE FROM sroster_character WHERE id=1;").unwrap();
        assert!(!db.prepare("SELECT 1 FROM combat_encounters").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_141_preserves_outbound_delivery_attempts() {
        let mut db = Connection::open_in_memory().unwrap();
        let prior = include_str!("schema.sql").replace(
            "    retry_cancelled INTEGER NOT NULL DEFAULT 0 CHECK(retry_cancelled IN (0,1)),\n", "",
        );
        db.execute_batch(&prior).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(1,1,1,X'01');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                VALUES('device',1,'endpoint','browser','fixture',X'02','vapid','Device',1);
            INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination)
                VALUES(1,1,10,X'03',X'04');
            PRAGMA user_version=140;").unwrap();
        let queues = [
            ("discord_alert_deliveries", "recipient,revision", "1,1"),
            ("push_alert_deliveries", "device", "'device'"),
            ("telegram_alert_deliveries", "recipient,revision", "1,1"),
        ];
        for (table, target, values) in queues {
            db.execute_batch(&format!("INSERT INTO {table}
                ({target},kind,occurred_at,created,due,state,attempts,attempted_at)
                VALUES({values},'test',10,10,10,'sending',1,11),({values},'test',12,12,12,'queued',0,NULL);"))
                .unwrap();
        }
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        for (table, _, _) in queues {
            let mut rows = db.prepare(&format!(
                "SELECT state,attempts,attempted_at,retry_cancelled FROM {table} ORDER BY id",
            )).unwrap();
            let states: Vec<(String, i64, Option<i64>, bool)> = rows.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            }).unwrap().collect::<rusqlite::Result<_>>().unwrap();
            assert_eq!(states, [("sending".to_owned(), 1, Some(11), false), ("queued".to_owned(), 0, None, false)]);
        }
    }

    #[test]
    fn version_138_preserves_older_commands_and_schedule_provenance_without_inventing_a_browser() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE command_browser_sessions;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',10,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES('schedule',1,1,'stop_bot',60,127,'UTC',1,1,20);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('browser','first',1,1,1,'stop_bot','dispatched',10,70),
                      ('scheduled','second',1,1,1,'stop_bot','queued',20,80);
            INSERT INTO command_dispatch(command,game_session,authorized) VALUES('browser','accepted-login',1);
            INSERT INTO schedule_commands(schedule,command) VALUES('schedule','scheduled');
            PRAGMA user_version=137;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        assert!(db.prepare("SELECT 1 FROM command_dispatch WHERE command='browser' AND authorized=1").unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM schedule_commands WHERE command='scheduled' AND schedule='schedule'").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM command_browser_sessions").unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_139_binds_existing_individual_schedules_to_their_current_accounts_once() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE schedule_accounts;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(17,'Legion',17,1),(18,'Legion',18,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,17,1,CURRENT_TIMESTAMP,1,'{}','[]'),
                      (2,'Legacy','Legion',1,NULL,1,CURRENT_TIMESTAMP,1,'{}','[]');
            INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES('selected',1,1,'stop_bot',60,127,'UTC',1,5,20),
                      ('unlinked',1,2,'stop_bot',60,127,'UTC',1,6,20),
                      ('fleet',1,NULL,'stop_bot',60,127,'UTC',1,7,20);
            PRAGMA user_version=138;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        let binding = |db: &Connection| db.query_row("SELECT account FROM schedule_accounts WHERE schedule='selected'",
            [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(binding(&db), 17);
        assert_eq!(db.query_row("SELECT count(*) FROM schedule_accounts", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert!(db.prepare("SELECT 1 FROM schedules WHERE id='selected' AND revision=5 AND enabled=1").unwrap().exists([]).unwrap());
        db.execute("UPDATE sroster_character SET account_id=18 WHERE id=1", []).unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(binding(&db), 17);
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_137_disables_legacy_sending_and_preserves_receipts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER cancel_claimed_chat_on_browser_revocation;
            DROP TABLE chat_dispatch;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',10,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO chat_pairings VALUES(1,1,NULL,1,'key','binding');
            INSERT INTO chat_publishers VALUES(1,1,'game','binding','[\"private\"]');
            INSERT INTO chat_outbox(id,character,binding,game_session,nonce,digest,ciphertext,status,created,expires)
                VALUES('queued',1,'binding','game',zeroblob(12),'digest',zeroblob(17),'queued',1,2),
                    ('dispatched',1,'binding','game',randomblob(12),'digest',NULL,'dispatched',1,2);
            PRAGMA user_version=136;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        assert_eq!(db.query_row("SELECT channels FROM chat_publishers", [], |r| r.get::<_, String>(0)).unwrap(), "[]");
        assert_eq!(db.query_row("SELECT status FROM chat_outbox WHERE id='dispatched'", [], |r| r.get::<_, String>(0)).unwrap(), "dispatched");
        assert!(db.prepare("SELECT 1 FROM chat_outbox WHERE id='queued' AND status='cancelled'
            AND ciphertext IS NULL AND finished IS NOT NULL").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM chat_dispatch").unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_136_keeps_saved_training_frames_without_inventing_standalone_rules() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE training_frames DROP COLUMN standalone;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',10,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO training_frames(character,installation,profile,at,conditions,condition_revision)
                VALUES(1,1,'Hunt',10,'[{\"kind\":\"unsupported\"}]','earlier');
            PRAGMA user_version=135;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        let reading = db.query_row("SELECT conditions,condition_revision,standalone FROM training_frames WHERE character=1", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
        }).unwrap();
        assert_eq!(reading, (r#"[{"kind":"unsupported"}]"#.into(), "earlier".into(), None));
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_135_preserves_wallet_events_without_inventing_interval_starts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE character_events DROP COLUMN wallet_since;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',10,CURRENT_TIMESTAMP,'{}','[]',1,1,1);
            INSERT INTO character_events(id,character,account,event_key,at,kind,amount,previous)
                VALUES(50,1,1,'report:10:gold',10,'gold',330,350);
            PRAGMA user_version=134;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        assert_eq!(db.query_row("SELECT id,amount,previous,wallet_since FROM character_events WHERE account=1", [], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?, row.get::<_, Option<i64>>(3)?))
        }).unwrap(), (50, 330, 350, None));
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_134_captures_new_queue_logins_without_rebinding_old_commands() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER capture_command_account;
            ALTER TABLE command_accounts DROP COLUMN game_session;
            CREATE TRIGGER capture_command_account AFTER INSERT ON gameplay_commands BEGIN
                INSERT INTO command_accounts(command,account) SELECT NEW.id,account_id FROM sroster_character WHERE id=NEW.target;
            END;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',10,CURRENT_TIMESTAMP,'{}','[]',1,1,1);
            INSERT INTO social_frames(character,installation,account,session) VALUES(1,1,1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(50,'old','original',1,1,1,'stop_bot','queued',1,61);
            PRAGMA user_version=133;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        let saved = |id: &str| db.query_row("SELECT g.rowid,g.status,a.account,a.game_session FROM gameplay_commands g
            JOIN command_accounts a ON a.command=g.id WHERE g.id=?1", [id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, Option<String>>(3)?))
        }).unwrap();
        assert_eq!(saved("old"), (50, "queued".into(), 1, None));
        db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('new','current',1,1,1,'start_bot','queued',2,62);
            UPDATE social_frames SET session='bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' WHERE character=1;").unwrap();
        assert_eq!(saved("new").3, Some("a".repeat(32)));
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_133_adds_pending_job_progress_without_rewriting_history() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE pending_job_progress;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',10,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO character_events(id,character,event_key,at,kind,amount,previous)
            VALUES(1,1,'report:10:job_level_up',10,'job_level_up',8,7);
            INSERT INTO character_level_times VALUES(1,2);
            PRAGMA user_version=132;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
        assert_eq!(db.query_row("SELECT e.amount,t.elapsed FROM character_events e
            JOIN character_level_times t ON t.event=e.id WHERE e.id=1", [],
            |row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?))).unwrap(), (8,2));
        assert!(!db.prepare("SELECT 1 FROM pending_job_progress").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_132_rebuilds_the_inventory_views_and_preserves_saved_and_live_rows() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(r#"INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',unixepoch(),CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO social_frames(character,installation,session,game_disconnected_at)
            VALUES(1,1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',unixepoch());
            INSERT INTO inventory_containers(character,kind,installation,at,contents)
            VALUES(1,'carried',1,(SELECT reported_at FROM sroster_character WHERE id=1),
                '{"size":16,"items":[{"slot":13,"name":"Saved blade"}]}');
            INSERT INTO live_inventory_frames(character,kind,installation,game_session,report_at,sequence,at,changed_at,contents)
            VALUES(1,'carried',1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
                (SELECT reported_at FROM sroster_character WHERE id=1),1,unixepoch(),unixepoch(),'{"size":16,"items":[]}');
            CREATE VIEW current_live_inventory AS SELECT * FROM live_inventory_frames;
            CREATE VIEW inventory_display_containers AS SELECT * FROM current_live_inventory;
            CREATE VIEW current_carried_inventory AS SELECT * FROM current_live_inventory;
            PRAGMA user_version=131;"#).unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM live_inventory_frames WHERE character=1").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM current_live_inventory WHERE character=1").unwrap().exists([]).unwrap());
        let (live, name) = db.query_row("SELECT live,json_extract(items,'$[0].name') FROM current_carried_inventory WHERE character=1",
            [], |row| Ok((row.get::<_, bool>(0)?, row.get::<_, String>(1)?))).unwrap();
        assert!(!live);
        assert_eq!(name, "Saved blade");
    }

    #[test]
    fn version_131_reconciles_only_stalls_whose_current_login_disconnected() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES
                (1,'Legion','Blade',unixepoch(),CURRENT_TIMESTAMP,'{}','[]',1,1,NULL),
                (2,'Legion','Bard',unixepoch(),CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO social_frames(character,installation,session,game_disconnected_at)
            VALUES(1,1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',unixepoch());
            INSERT INTO character_stalls(character,installation,at,received,open)
            VALUES(1,1,unixepoch(),unixepoch(),1),(2,1,unixepoch(),unixepoch(),1);
            INSERT INTO stall_items(character,slot,name,search_name,category,quantity,unit_gold)
            VALUES(1,1,'Blade stock','blade stock','other',1,20),(2,1,'Bard stock','bard stock','other',1,30);
            INSERT INTO stall_publication VALUES(1,1,1),(2,1,1);
            PRAGMA user_version=130;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.query_row("SELECT open FROM character_stalls WHERE character=1", [], |row| row.get::<_, bool>(0)).unwrap(), false);
        assert!(!db.prepare("SELECT 1 FROM stall_items WHERE character=1").unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM stall_publication WHERE character=1 AND enabled=1").unwrap().exists([]).unwrap());
        assert_eq!(db.query_row("SELECT character FROM public_stalls", [], |row| row.get::<_, i64>(0)).unwrap(), 2);
    }

    #[test]
    fn version_130_preserves_bound_logins_and_adds_unknown_disconnect_state() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER capture_command_account;
            ALTER TABLE social_frames DROP COLUMN game_disconnected_at;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',40,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO social_frames(character,installation,session,guild,at,received,observations)
            VALUES(1,1,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','Guild',40,43,'{}');
            PRAGMA user_version=129;").unwrap();
        initialize(&mut db).unwrap();
        let state = db.query_row("SELECT session,guild,at,received,observations,game_disconnected_at FROM social_frames WHERE character=1",
            [], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, String>(4)?, row.get::<_, Option<i64>>(5)?))).unwrap();
        assert_eq!(state, ("a".repeat(32), "Guild".to_owned(), 40, 43, "{}".to_owned(), None));
    }

    #[test]
    fn version_129_keeps_older_level_events_and_durations() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE pending_character_levels;
            INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Legion','Blade',40,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO character_events(id,character,event_key,at,kind,amount,previous)
            VALUES(1,1,'report:40:level_up',40,'level_up',52,51);
            INSERT INTO character_level_times VALUES(1,20);
            PRAGMA user_version=128;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.query_row("SELECT e.amount,t.elapsed FROM character_events e JOIN character_level_times t ON t.event=e.id",
            [], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))).unwrap(), (52,20));
        assert!(!db.prepare("SELECT 1 FROM pending_character_levels").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_128_preserves_existing_overlay_sessions_without_inventing_report_anchors() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE overlay_session_reports;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO stream_overlays(owner,revision,settings,session_at,session_event)
            VALUES(1,3,'{}',120,42);
            PRAGMA user_version=127;").unwrap();
        initialize(&mut db).unwrap();
        let session = db.query_row("SELECT revision,session_at,session_event FROM stream_overlays WHERE owner=1",
            [], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))).unwrap();
        assert_eq!(session, (3, 120, 42));
        assert_eq!(db.query_row("SELECT count(*) FROM overlay_session_reports", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn version_123_keeps_existing_command_receipts_and_claims() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE command_dispatch;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,10,'{}','[]');
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires,completed)
                VALUES('past','request-1',1,1,1,'start_bot','done',5,65,6),
                      ('waiting','request-2',1,1,1,'stop_bot','dispatched',10,70,NULL);
            PRAGMA user_version=123;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='past' AND status='done' AND completed=6")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='waiting' AND status='dispatched'
            AND NOT EXISTS(SELECT 1 FROM command_dispatch WHERE command='waiting')").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_122_keeps_live_cargo_slots_without_inventing_counts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE live_inventory_frames DROP COLUMN job_units;
            CREATE VIEW current_live_inventory AS SELECT character,kind,installation,account,at,changed_at,contents,observed_at
                FROM live_inventory_frames;
            CREATE VIEW inventory_display_containers AS SELECT * FROM current_live_inventory;
            CREATE VIEW current_carried_inventory AS SELECT * FROM current_live_inventory;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                 VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,10,'{}','[]');
            INSERT INTO social_frames(character,installation,account,session) VALUES(1,1,NULL,'session');
            INSERT INTO live_inventory_frames(character,kind,installation,game_session,report_at,sequence,at,changed_at,contents)
                 VALUES(1,'job_pouch',1,'session',10,2,unixepoch(),unixepoch(),'{\"size\":4,\"items\":[]}');
            PRAGMA user_version=122;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM current_live_inventory WHERE character=1 AND kind='job_pouch'
            AND json_extract(contents,'$.size')=4 AND job_units IS NULL").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_121_preserves_live_inventory_when_adding_cargo() {
        let mut db = Connection::open_in_memory().unwrap();
        let old = include_str!("schema.sql").replace("'job_equipment','pickup_pet','job_pouch','transport'", "'job_equipment'");
        db.execute_batch(&old).unwrap();
        db.execute_batch("CREATE VIEW current_live_inventory AS SELECT * FROM live_inventory_frames;
            CREATE VIEW inventory_display_containers AS SELECT * FROM current_live_inventory;
            CREATE VIEW current_carried_inventory AS SELECT * FROM current_live_inventory;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                 VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,10,'{}','[]');
            INSERT INTO social_frames(character,installation,account,session) VALUES(1,1,NULL,'session');
            INSERT INTO live_inventory_frames(character,kind,installation,account,game_session,report_at,observed_at,sequence,at,changed_at,contents)
                 VALUES(1,'carried',1,NULL,'session',10,11,2,unixepoch(),unixepoch(),'{\"size\":16,\"items\":[]}');
            PRAGMA user_version=121;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM current_carried_inventory WHERE character=1 AND observed_at=11 AND items='[]'")
            .unwrap().exists([]).unwrap());
        db.execute("INSERT INTO live_inventory_frames(character,kind,installation,game_session,report_at,sequence,at,changed_at,contents)
            VALUES(1,'pickup_pet',1,'session',10,3,unixepoch(),unixepoch(),NULL)", []).unwrap();
        assert!(db.prepare("SELECT 1 FROM inventory_display_containers WHERE kind='pickup_pet' AND live AND contents IS NULL")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_124_keeps_prior_gold_without_inventing_scoped_wallet_windows() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE gold_stall_windows; DROP TABLE gold_wallet_observations;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO gold_stall_credits VALUES(1,1,unixepoch()-10,1000,unixepoch(),1100,'100');
            INSERT INTO gold_town_estimates(character,account,at,change,balance) VALUES(1,1,unixepoch(),-25,1100);
            PRAGMA user_version=124;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gold_stall_credits WHERE character=1 AND amount='100'").unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM gold_town_estimates WHERE character=1 AND change=-25").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM gold_stall_windows").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM gold_wallet_observations").unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_120_keeps_older_stall_receipts_without_inventing_wallet_anchors() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE stall_sales DROP COLUMN sale_installation;
            ALTER TABLE stall_sales DROP COLUMN sale_session;
            ALTER TABLE stall_sales DROP COLUMN balance_from_at;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES(1,1,'sale',unixepoch(),'stall_sale');
            INSERT INTO stall_sales VALUES(1,2,'Buyer',731,'Native blade',3,101);
            PRAGMA user_version=120;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM stall_sales WHERE event=1 AND total_gold=101
            AND sale_installation IS NULL AND sale_session IS NULL AND balance_from_at IS NULL").unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_119_preserves_native_stock_and_publication_when_adding_revisions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER reset_stall_native_revision;
            DROP TABLE stall_native_revisions;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO character_stalls(character,installation,account,at,received,open,native)
                VALUES(1,1,1,unixepoch(),unixepoch(),1,1);
            INSERT INTO stall_items(character,slot,name,search_name,category,quantity,total_gold,model)
                VALUES(1,2,'Native blade','native blade','weapons',3,101,731);
            INSERT INTO stall_publication VALUES(1,4,1);
            PRAGMA user_version=119;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM public_stalls s JOIN stall_items i ON s.character=i.character
            WHERE s.character=1 AND i.slot=2 AND i.total_gold=101").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM stall_native_revisions").unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_118_preserves_the_confirmed_consignment_list() {
        let mut db = Connection::open_in_memory().unwrap();
        let old = include_str!("schema.sql").replace(
            "report_at INTEGER NOT NULL CHECK(report_at > 0)",
            "report_at INTEGER NOT NULL CHECK(report_at >= observed_at)",
        );
        db.execute_batch(&old).unwrap();
        db.execute_batch("ALTER TABLE consignment_frames DROP COLUMN revision;
            ALTER TABLE consignment_frames DROP COLUMN has_list;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO consignment_frames VALUES(1,1,1,'session',11,12,'[{\"id\":2,\"price\":\"25\"}]');
            PRAGMA user_version=118;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM consignment_frames WHERE character=1 AND report_at=12 AND observed_at=11
            AND revision=0 AND has_list=1 AND items->> '$[0].price'='25'").unwrap().exists([]).unwrap());
        db.execute("UPDATE consignment_frames SET revision=1,observed_at=13 WHERE character=1", []).unwrap();
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_117_preserves_inventory_without_a_sample_time() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE live_inventory_frames DROP COLUMN observed_at;
            CREATE VIEW current_live_inventory AS SELECT character,kind,installation,account,at,changed_at,contents
                FROM live_inventory_frames;
            CREATE VIEW inventory_display_containers AS SELECT * FROM current_live_inventory;
            CREATE VIEW current_carried_inventory AS SELECT character,at,contents FROM current_live_inventory;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO social_frames(character,installation,account,session) VALUES(1,1,1,'session');
            INSERT INTO live_inventory_frames(character,kind,installation,account,game_session,report_at,sequence,at,changed_at,contents)
                VALUES(1,'carried',1,1,'session',12,2,unixepoch(),unixepoch(),'{\"size\":16,\"items\":[]}');
            PRAGMA user_version=117;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM live_inventory_frames WHERE sequence=2 AND observed_at IS NULL")
            .unwrap().exists([]).unwrap());
        let bag = || db.query_row("SELECT observed_at,items FROM current_carried_inventory WHERE character=1", [],
            |row| Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?))).unwrap();
        assert_eq!(bag(), (12, "[]".into()));
        db.execute("UPDATE live_inventory_frames SET observed_at=13,at=unixepoch()", []).unwrap();
        assert_eq!(bag(), (13, "[]".into()));
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_114_preserves_native_stall_quotes_and_publication() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE stall_items DROP COLUMN details;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO character_stalls(character,installation,account,at,received,open,native) VALUES(1,1,1,12,12,1,1);
            INSERT INTO stall_items(character,slot,name,search_name,category,quantity,total_gold,model)
                VALUES(1,7,'Fixture weapon','fixture weapon','weapons',1,9007199254740993,41);
            INSERT INTO stall_publication VALUES(1,6,1);
            PRAGMA user_version=114;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM character_stalls s JOIN stall_items i ON i.character=s.character
            JOIN stall_publication p ON p.character=s.character
            WHERE s.native=1 AND i.slot=7 AND i.model=41 AND i.total_gold=9007199254740993
              AND i.details IS NULL AND p.revision=6 AND p.enabled=1").unwrap().exists([]).unwrap());
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_110_removes_only_obsolete_guide_progress() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            CREATE TABLE tour_preferences (
                player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
                generation INTEGER NOT NULL, completed TEXT NOT NULL);
            INSERT INTO tour_preferences VALUES(1,4,'[\"roster\"]');
            INSERT INTO roster_next_steps_dismissals VALUES(1,13);
            INSERT INTO appearance_preferences(player,revision,character_page,icon_style)
                VALUES(1,7,'simple','color_badge');
            PRAGMA user_version=110;").unwrap();
        initialize(&mut db).unwrap();
        assert!(!db.prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='tour_preferences'")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM roster_next_steps_dismissals WHERE player=1 AND dismissed_at=13")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM appearance_preferences WHERE player=1 AND revision=7
            AND character_page='simple' AND icon_style='color_badge'").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_109_retains_reverse_receipts_without_inventing_arrival() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE gameplay_commands DROP COLUMN arrival_observed;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires,completed)
                VALUES('reverse','req',1,1,1,'reverse_return','done',100,160,103);
            PRAGMA user_version=109;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='reverse' AND status='done'
            AND completed=103 AND arrival_observed=0").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_107_preserves_ready_route_variants_with_optional_recording_metadata() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE native_route_requests DROP COLUMN walk_on_steps;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_route_requests(id,actor,character,installation,destination,mode,status,created,expires,
                script,walk_on_preview,teleport_fares)
                VALUES('named',1,1,1,'{}','allow_teleports','ready',10,55,'walk,1,2,3',NULL,'[]'),
                      ('inspection',1,1,1,'{}','allow_teleports','ready',10,55,NULL,'{}',NULL);
            PRAGMA user_version=107;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM native_route_requests
            WHERE id='named' AND teleport_fares='[]' AND script='walk,1,2,3' AND walk_on_steps IS NULL")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM native_route_requests
            WHERE id='inspection' AND walk_on_preview='{}' AND walk_on_steps IS NULL")
            .unwrap().exists([]).unwrap());
        assert!(db.execute("UPDATE native_route_requests SET walk_on_steps='[]' WHERE id='inspection'", []).is_err());
        assert_eq!(db.execute("UPDATE native_route_requests SET walk_on_steps='[]' WHERE id='named'", []).unwrap(), 1);
    }

    #[test]
    fn version_106_preserves_script_results_and_adds_walk_on_previews() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE native_route_requests DROP COLUMN walk_on_preview;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_route_requests(id,actor,character,installation,destination,mode,status,created,expires,script,itinerary)
                VALUES('named',1,1,1,'{}','allow_teleports','ready',10,55,'walk,1,2,3','{}');
            PRAGMA user_version=106;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM native_route_requests
            WHERE id='named' AND script='walk,1,2,3' AND itinerary='{}' AND walk_on_preview IS NULL")
            .unwrap().exists([]).unwrap());
        assert!(db.execute("UPDATE native_route_requests SET walk_on_preview='{}' WHERE id='named'", []).is_err());
        db.execute("UPDATE native_route_requests SET script=NULL,walk_on_preview='{}' WHERE id='named'", []).unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM native_route_requests WHERE id='named' AND walk_on_preview='{}'")
            .unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_105_adds_itinerary_without_reclassifying_existing_routes() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE native_route_requests DROP COLUMN itinerary;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_route_requests(id,actor,character,installation,destination,mode,status,created,expires)
                VALUES('walking',1,1,1,'{}','walking','queued',10,55),
                      ('ferry',1,1,1,'{}','job_ferries','queued',10,55);
            PRAGMA user_version=105;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.query_row("SELECT count(*) FROM native_route_requests WHERE itinerary IS NULL",
            [], |row| row.get::<_, i64>(0)).unwrap(), 2);
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_104_preserves_scoped_route_results_and_adds_job_mode() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'job_ferries'", "")).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_route_requests(id,actor,character,installation,account,destination,mode,status,created,expires,dispatched,script,teleport_fares)
                VALUES('old',1,1,1,1,'{}','allow_teleports','ready',10,55,11,'walk,1,2,3','[null]');
            PRAGMA user_version=104;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM native_route_requests WHERE id='old' AND account=1 AND script='walk,1,2,3'
            AND status='ready' AND dispatched=11 AND teleport_fares='[null]'").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO native_route_requests(id,actor,character,installation,account,destination,mode,status,created,expires)
            VALUES('new',1,1,1,1,'{}','job_ferries','queued',20,60)", []).unwrap();
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_95_preserves_legacy_stall_quotes_and_consent() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE stall_items;
            CREATE TABLE stall_items (
                character INTEGER NOT NULL REFERENCES character_stalls(character) ON DELETE CASCADE,
                slot INTEGER NOT NULL,name TEXT NOT NULL,search_name TEXT NOT NULL,category TEXT NOT NULL,
                quantity INTEGER NOT NULL,unit_gold INTEGER NOT NULL,PRIMARY KEY(character,slot));
            ALTER TABLE character_stalls DROP COLUMN native;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO character_stalls VALUES(1,1,NULL,12,12,1);
            INSERT INTO stall_items VALUES(1,7,'Fixture item','fixture item','other',3,9);
            INSERT INTO stall_publication VALUES(1,6,1);
            PRAGMA user_version=95;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM character_stalls s JOIN stall_items i ON i.character=s.character
            JOIN stall_publication p ON p.character=s.character
            WHERE s.native=0 AND i.slot=7 AND i.quantity=3 AND i.unit_gold=9 AND i.total_gold IS NULL
              AND i.model IS NULL AND p.revision=6 AND p.enabled=1").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_89_preserves_existing_friend_access_when_adding_permissions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE sroster_friendgrant DROP COLUMN permissions;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code'),(2,'issuer','friend','Friend','friend');
            INSERT INTO sroster_friendgrant(id,access,grantee_id,all_accounts_owner) VALUES(9,'play',2,1);
            INSERT INTO friend_grant_expirations VALUES(9,unixepoch()+3600);
            PRAGMA user_version=89;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM active_friend_grants WHERE id=9 AND access='play'
            AND grantee_id=2 AND all_accounts_owner=1 AND permissions='[]'")
            .unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_88_preserves_legacy_event_locations_when_adding_zone_names() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE map_event_positions DROP COLUMN zone;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES(5,1,'legacy-death',12,'death');
            INSERT INTO map_event_positions(event,installation,region,x,y) VALUES(5,1,32775,-542.5,14);
            PRAGMA user_version=88;").unwrap();
        initialize(&mut db).unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM map_event_positions WHERE event=5 AND installation=1
            AND region=32775 AND x=-542.5 AND y=14 AND zone IS NULL")
            .unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_125_keeps_the_original_event_location_with_unknown_height() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE map_event_positions DROP COLUMN z;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES(5,1,'legacy-death',12,'death');
            INSERT INTO map_event_positions(event,installation,region,x,y,zone) VALUES(5,1,32775,-542.5,14,'Cave');
            PRAGMA user_version=125;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM map_event_positions WHERE event=5 AND installation=1
            AND region=32775 AND x=-542.5 AND y=14 AND zone='Cave' AND z IS NULL")
            .unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_126_keeps_radar_frames_with_unknown_observer_positions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE map_radar_frames DROP COLUMN observer_region;
            ALTER TABLE map_radar_frames DROP COLUMN observer_z;
            ALTER TABLE map_radar_frames DROP COLUMN location_epoch;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO map_radar_frames(character,installation,account,report_at,claim,at,layers)
                VALUES(1,1,NULL,12,13,14,'{\"monsters\":[]}');
            PRAGMA user_version=126;").unwrap();
        initialize(&mut db).unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM map_radar_frames
            WHERE character=1 AND report_at=12 AND claim=13 AND at=14 AND json_array_length(layers,'$.monsters')=0
              AND observer_region IS NULL AND observer_z IS NULL AND location_epoch IS NULL")
            .unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_86_preserves_old_picture_links_without_icon_snapshots() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE item_picture_links DROP COLUMN icon_png;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO item_picture_links(id,digest,owner,request_id,character,item,theme,show_name,png,revision,expires_at,locale)
                VALUES(7,'picture',1,'request',1,'{}','dark',0,X'01',3,120,'tr');
            PRAGMA user_version=86;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM item_picture_links WHERE id=7 AND digest='picture' AND
            png=X'01' AND revision=3 AND expires_at=120 AND locale='tr' AND icon_png IS NULL")
            .unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_85_adds_guild_settings_and_keeps_academy_profile_and_receipt() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'set_guild'", "")).unwrap();
        db.execute_batch("DROP TABLE guild_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO academy_settings_frames VALUES(1,1,1,'Hunt',12,'{}','academy-revision');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(85,'previous','request',1,1,1,'set_academy','done',1,60);
            PRAGMA user_version=85;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN academy_settings_frames f ON f.character=g.target AND f.account=a.account
            WHERE g.id='previous' AND g.rowid=85 AND g.status='done' AND f.revision='academy-revision'")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM guild_settings_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('guild','request-guild',1,1,1,'set_guild','queued',2,60)", []).unwrap();
    }

    #[test]
    fn version_84_adds_academy_settings_and_preserves_command_associations() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'set_academy'", "")).unwrap();
        db.execute_batch("DROP TABLE academy_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(84,'previous','request',1,1,1,'start_bot','done',1,60);
            INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES('schedule',1,1,'start_bot',480,127,'UTC',1,1,1);
            INSERT INTO schedule_commands(schedule,command) VALUES('schedule','previous');
            PRAGMA user_version=84;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN schedule_commands s ON s.command=g.id
            WHERE g.id='previous' AND g.rowid=84 AND g.status='done' AND a.account=1 AND s.schedule='schedule'")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM academy_settings_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('academy','request-academy',1,1,1,'set_academy','queued',2,60)", []).unwrap();
        assert!(!db.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_81_preserves_calculated_routes_when_adding_teleport_fares() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE native_route_requests DROP COLUMN teleport_fares;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_route_requests(id,actor,character,installation,destination,mode,status,created,expires,script)
                VALUES('old',1,1,1,'{}','allow_teleports','ready',10,55,'walk,0,0,0');
            PRAGMA user_version=81;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM native_route_requests WHERE id='old' AND status='ready'
            AND script='walk,0,0,0' AND expires=55 AND teleport_fares IS NULL").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_91_preserves_saved_route_text_and_leaves_its_fare_unknown() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE saved_route_scripts DROP COLUMN fare_quote;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO saved_route_scripts(id,player,server,name,script,created_at)
                VALUES(42,1,'Legion','Original','walk,0,0,0',10);
            PRAGMA user_version=91;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM saved_route_scripts WHERE id=42 AND player=1 AND server='Legion'
            AND name='Original' AND script='walk,0,0,0' AND created_at=10 AND fare_quote IS NULL")
            .unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_92_adds_expiry_warning_preferences_without_changing_appearance() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE expiry_warning_preferences;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO appearance_preferences(player,revision,character_page,theme,locale)
                VALUES(1,7,'simple','dark','de');
            PRAGMA user_version=92;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM appearance_preferences
            WHERE player=1 AND revision=7 AND character_page='simple' AND theme='dark' AND locale='de'")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM expiry_warning_preferences").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_80_keeps_existing_picture_bytes_and_metadata_with_english_locale() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE item_picture_links DROP COLUMN locale;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO item_picture_links(id,digest,owner,request_id,character,item,theme,show_name,png,revision,expires_at)
                VALUES(5,'picture-digest',1,'request',1,'{\"name\":\"Bow\"}','dark',0,X'89504E47',4,12345);
            PRAGMA user_version=80;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM item_picture_links WHERE id=5 AND digest='picture-digest'
            AND locale='en' AND png=X'89504E47' AND revision=4 AND expires_at=12345").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_79_preserves_native_console_progress_fields_when_adding_plugin_versions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE native_console_log DROP COLUMN version;
            ALTER TABLE native_console_log DROP COLUMN python_version;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_console_log(id,character,owner,installation,at,category,kind,amount,sp)
                VALUES(5,1,1,1,12,'experience','experience_gain',20,0);
            PRAGMA user_version=79;").unwrap();
        initialize(&mut db).unwrap();
        let row = db.query_row("SELECT amount,sp,version,python_version FROM native_console_log WHERE id=5", [], |r|
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?))).unwrap();
        assert_eq!(row, (20, 0, None, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_78_preserves_native_console_rows_when_adding_progress_fields() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE native_console_log DROP COLUMN label;
            ALTER TABLE native_console_log DROP COLUMN sp;
            ALTER TABLE native_console_log DROP COLUMN version;
            ALTER TABLE native_console_log DROP COLUMN python_version;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO native_console_log(id,character,owner,installation,at,category,kind,amount)
                VALUES(5,1,1,1,12,'gold','gold_pickup',20);
            PRAGMA user_version=78;").unwrap();
        initialize(&mut db).unwrap();
        let row = db.query_row("SELECT kind,amount,label,sp FROM native_console_log WHERE id=5", [], |r|
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?))).unwrap();
        assert_eq!(row, (String::from("gold_pickup"), 20, None, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_77_preserves_alchemy_attempts_without_an_observed_model() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE alchemy_attempts DROP COLUMN model;
            ALTER TABLE alchemy_attempts DROP COLUMN stone;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind,label,amount)
                VALUES(1,1,'attempt',12,'alchemy_attempt','Sword',4);
            INSERT INTO alchemy_attempts(event,slot,success) VALUES(1,13,1);
            PRAGMA user_version=77;").unwrap();
        initialize(&mut db).unwrap();
        let attempt = db.query_row("SELECT a.slot,a.success,a.model,e.amount,a.stone FROM alchemy_attempts a
            JOIN character_events e ON e.id=a.event WHERE a.event=1", [], |r|
            Ok((r.get::<_, u8>(0)?, r.get::<_, bool>(1)?, r.get::<_, Option<u32>>(2)?, r.get::<_, u8>(3)?,
                r.get::<_, Option<String>>(4)?))).unwrap();
        assert_eq!(attempt, (13, true, None, 4, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_76_keeps_configured_training_script_choices_when_adding_native_ones() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE training_script_catalogs DROP COLUMN saved_area_choices;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO training_frames(character,installation,profile,at,areas,area_revision)
                VALUES(1,1,'Hunt',12,'[]','native-revision');
            INSERT INTO training_script_catalogs(character,choices) VALUES(1,'[{\"label\":\"Configured route\"}]');
            PRAGMA user_version=76;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM training_frames f JOIN training_script_catalogs c ON c.character=f.character
            WHERE f.area_revision='native-revision' AND c.saved_area_choices IS NULL
                AND json_extract(c.choices,'$[0].label')='Configured route'").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_115_adds_world3d_tables_and_commands_while_preserving_receipts() {
        let mut db = Connection::open_in_memory().unwrap();
        let old = include_str!("schema.sql").replace(",'walk_to','use_teleport'", "");
        db.execute_batch(&old).unwrap();
        db.execute_batch(
            "DROP TABLE viewer3d_preferences;
             DROP TABLE viewer3d_scene_consents;
             DROP TRIGGER IF EXISTS reset_world3d_scope;
             DROP TABLE world3d_frames;
             DROP TABLE world3d_live_demands;
             INSERT INTO sroster_player VALUES(1,'issuer','owner','Owner','code');
             INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
             INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
             INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                 VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
             INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires,arrival_observed)
                 VALUES(110,'prior-rev','req-rev',1,1,1,'reverse_return','done',1,60,1);
             PRAGMA user_version=115;",
        )
        .unwrap();
        initialize(&mut db).unwrap();
        assert!(
            db.prepare(
                "SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
                 WHERE g.id='prior-rev' AND g.rowid=110 AND g.arrival_observed=1 AND a.account=1"
            )
            .unwrap()
            .exists([])
            .unwrap()
        );
        db.execute(
            "INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
             VALUES('walk-cmd','req-walk',1,1,1,'walk_to','queued',2,60),
                   ('tp-cmd','req-tp',1,1,1,'use_teleport','queued',3,60)",
            [],
        )
        .unwrap();
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            SCHEMA_VERSION
        );
    }

    #[test]
    fn version_108_preserves_monster_locations_and_keys_new_cave_heights_separately() {
        let mut db = Connection::open_in_memory().unwrap();
        let schema = include_str!("schema.sql");
        let old = schema.replace(
            "    seen_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS monster_area_sightings_cell_height
    ON monster_area_sightings(character,model,region,cell_x,cell_y,
        CASE WHEN region>=32768 THEN coalesce(z,-1000001) ELSE -1000001 END);",
            "    seen_at INTEGER NOT NULL,\n    PRIMARY KEY(character,model,region,cell_x,cell_y)\n);",
        );
        assert_ne!(old, schema);
        db.execute_batch(&old).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO monster_area_sightings VALUES(1,1,NULL,1,'Native wolf',31,32769,0,0,3,4,-8,'Native cave',12);
            PRAGMA user_version=108;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.query_row("SELECT name,z,zone,seen_at FROM monster_area_sightings", [], |row| Ok((
            row.get::<_, String>(0)?, row.get::<_, f64>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?,
        ))).unwrap(), ("Native wolf".to_string(), -8., "Native cave".to_string(), 12));
        db.execute_batch("INSERT INTO monster_area_sightings VALUES(1,1,NULL,1,'Native wolf',31,32769,0,0,3,4,20,'Native cave',13);").unwrap();
        assert_eq!(db.query_row("SELECT count(*) FROM monster_area_sightings", [], |row| row.get::<_, i64>(0)).unwrap(), 2);
        db.execute("UPDATE sroster_character SET server='Other' WHERE id=1", []).unwrap();
        assert!(!db.prepare("SELECT 1 FROM monster_area_sightings").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_75_adds_the_monster_location_index_and_preserves_existing_maps() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER reset_monster_area_scope;
            DROP TABLE monster_area_sightings;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO map_frames VALUES(1,12,'{\"monsters\":[]}');
            INSERT INTO pick_rule_frames(character,installation,at,revision,rules,source)
                VALUES(1,1,12,'shared-filter','[]','locale_shared');
            PRAGMA user_version=75;").unwrap();
        initialize(&mut db).unwrap();
        assert!(!db.prepare("SELECT 1 FROM monster_area_sightings").unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM map_frames f JOIN pick_rule_frames p ON p.character=f.character
            WHERE f.at=12 AND p.revision='shared-filter' AND p.source='locale_shared'").unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_74_keeps_existing_pick_frames_and_receipts_personal() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE pick_rule_frames DROP COLUMN source;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO pick_rule_frames VALUES(1,1,1,12,'personal-revision','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires,parameters)
                VALUES(74,'previous','request',1,1,1,'edit_pick_rules','done',1,60,'{}');
            PRAGMA user_version=74;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN pick_rule_frames f ON f.character=g.target AND f.account=a.account
            WHERE g.rowid=74 AND g.status='done' AND f.revision='personal-revision' AND f.source='personal'")
            .unwrap().exists([]).unwrap());
    }

    #[test]
    fn version_73_adds_exchange_settings_and_preserves_stall_rule_receipts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'set_exchange'", "")).unwrap();
        db.execute_batch("DROP TABLE exchange_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO stall_rule_frames VALUES(1,1,1,12,'stall-revision','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(73,'previous','request',1,1,1,'edit_stall_rules','done',1,60);
            PRAGMA user_version=73;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN stall_rule_frames f ON f.character=g.target AND f.account=a.account
            WHERE g.id='previous' AND g.rowid=73 AND g.status='done' AND f.revision='stall-revision'").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM exchange_settings_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('exchange','request-exchange',1,1,1,'set_exchange','queued',2,60)", []).unwrap();
    }

    #[test]
    fn version_72_adds_stall_rule_commands_without_discarding_the_filter_or_receipts() {
        let mut db = Connection::open_in_memory().unwrap();
        let schema = include_str!("schema.sql").replace(",'edit_stall_rules','set_exchange'", "");
        db.execute_batch(&schema).unwrap();
        db.execute_batch("DROP TABLE exchange_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO stall_rule_frames VALUES(1,1,1,12,'native-rules','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(72,'previous','request',1,1,1,'set_stall_options','done',1,60);
            PRAGMA user_version=72;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN stall_rule_frames f ON f.character=g.target AND f.account=a.account
            WHERE g.id='previous' AND g.rowid=72 AND g.status='done' AND f.revision='native-rules'").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('stall','request-stall-rules',1,1,1,'edit_stall_rules','queued',2,60)", []).unwrap();
    }

    #[test]
    fn version_71_adds_the_private_stall_filter_table() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'edit_stall_rules','set_exchange'", "")).unwrap();
        db.execute_batch("DROP TABLE stall_rule_frames; DROP TABLE exchange_settings_frames; PRAGMA user_version=71;").unwrap();
        initialize(&mut db).unwrap();
        assert!(!db.prepare("SELECT 1 FROM stall_rule_frames").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_70_adds_stall_options_and_preserves_trade_frames_and_commands() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'set_stall_options','edit_stall_rules','set_exchange'", "")).unwrap();
        db.execute_batch("DROP TABLE stall_option_frames;
            DROP TABLE stall_rule_frames;
            DROP TABLE exchange_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO trade_option_frames VALUES(1,1,1,'Hunt',12,'{}',NULL);
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(70,'previous','request',1,1,1,'edit_trade_items','done',1,60);
            PRAGMA user_version=70;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN trade_option_frames f ON f.character=g.target AND a.account=f.account
            WHERE g.id='previous' AND g.rowid=70 AND g.status='done' AND f.profile='Hunt'").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM stall_option_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('stall','request-stall',1,1,1,'set_stall_options','queued',2,60)", []).unwrap();
    }

    #[test]
    fn version_69_adds_trade_items_and_preserves_trade_settings_and_receipts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'edit_trade_items','set_stall_options','edit_stall_rules','set_exchange'", "")).unwrap();
        db.execute_batch("DROP TABLE trade_item_frames;
            DROP TABLE stall_option_frames;
            DROP TABLE stall_rule_frames;
            DROP TABLE exchange_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO trade_option_frames VALUES(1,1,1,'Hunt',12,'{}',NULL);
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(69,'previous','request',1,1,1,'set_trade_options','done',1,60);
            PRAGMA user_version=69;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN trade_option_frames f ON f.character=g.target AND a.account=f.account
            WHERE g.id='previous' AND g.rowid=69 AND g.status='done' AND f.profile='Hunt'").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM trade_item_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('trade','request-items',1,1,1,'edit_trade_items','queued',2,60)", []).unwrap();
    }

    #[test]
    fn version_68_adds_trade_settings_and_keeps_existing_command_accounts() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("schema.sql").replace(",'set_trade_options','edit_trade_items','set_stall_options','edit_stall_rules','set_exchange'", "")).unwrap();
        db.execute_batch("DROP TABLE trade_option_frames;
            DROP TABLE trade_item_frames;
            DROP TABLE stall_option_frames;
            DROP TABLE stall_rule_frames;
            DROP TABLE exchange_settings_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(68,'previous','request',1,1,1,'edit_quest_rules','done',1,60);
            PRAGMA user_version=68;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            WHERE g.id='previous' AND g.rowid=68 AND g.status='done' AND a.account=1").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM trade_option_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('trade','request-trade',1,1,1,'set_trade_options','queued',2,60)", []).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_67_adds_alchemy_item_scope_without_changing_appearance() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE appearance_preferences DROP COLUMN alchemy_show_all_items;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO appearance_preferences(player,revision,character_page,icon_style,theme,locale)
                VALUES(1,7,'simple','color_badge','light','tr');
            PRAGMA user_version=67;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM appearance_preferences WHERE player=1 AND revision=7
            AND character_page='simple' AND icon_style='color_badge' AND theme='light' AND locale='tr'
            AND alchemy_show_all_items=0").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_66_adds_nullable_script_choices_to_existing_quest_rules() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE quest_rule_frames DROP COLUMN script_catalog;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO quest_rule_frames(character,installation,at,revision,rules) VALUES(1,1,12,'fixture','[]');
            PRAGMA user_version=66;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM quest_rule_frames WHERE character=1 AND revision='fixture'
            AND rules='[]' AND script_catalog IS NULL").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_65_adds_quest_rules_and_keeps_quest_option_commands() {
        let mut db = Connection::open_in_memory().unwrap();
        let schema = include_str!("schema.sql").replace(",'edit_quest_rules'", "");
        db.execute_batch(&schema).unwrap();
        db.execute_batch("DROP TABLE quest_rule_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(65,'previous','request',1,1,1,'set_quest_options','done',1,60);
            PRAGMA user_version=65;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            WHERE g.id='previous' AND g.rowid=65 AND g.status='done' AND a.account=1")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM quest_rule_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('quest','request-quest',1,1,1,'edit_quest_rules','queued',2,60)", []).unwrap();
    }

    #[test]
    fn version_64_adds_quest_options_and_preserves_pet_settings() {
        let mut db = Connection::open_in_memory().unwrap();
        let schema = include_str!("schema.sql").replace(",'set_quest_options'", "");
        db.execute_batch(&schema).unwrap();
        db.execute_batch("DROP TABLE quest_option_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO pet_settings_frames VALUES(1,1,1,'Hunt',12,'{\"attack.UseAttackPet\":true}',NULL);
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(64,'previous','request',1,1,1,'set_pet','done',1,60);
            PRAGMA user_version=64;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            WHERE g.id='previous' AND g.rowid=64 AND g.status='done' AND a.account=1")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM pet_settings_frames WHERE character=1 AND profile='Hunt'")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM quest_option_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('quest','request-quest',1,1,1,'set_quest_options','queued',2,60)", []).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_63_adds_pet_frames_and_preserves_existing_command_accounts() {
        let mut db = Connection::open_in_memory().unwrap();
        let schema = include_str!("schema.sql").replace(",'set_quest_options'", "").replace(",'set_pet'", "");
        db.execute_batch(&schema).unwrap();
        db.execute_batch("DROP TABLE pet_settings_frames; DROP TABLE quest_option_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(63,'previous','request',1,1,1,'set_party','done',1,60);
            PRAGMA user_version=63;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            WHERE g.id='previous' AND g.rowid=63 AND g.status='done' AND a.account=1")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM pet_settings_frames").unwrap().exists([]).unwrap());
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('pet','request-pet',1,1,1,'set_pet','queued',2,60)", []).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_62_adds_local_script_choices_without_replacing_training_frames() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE training_script_catalogs;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,12,'{}','[]');
            INSERT INTO training_frames(character,installation,profile,at,areas,area_revision)
                VALUES(1,1,'Hunt',12,'[]','area-revision');
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous','request',1,1,1,'assign_training_script','done',1,60);
            PRAGMA user_version=62;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM training_frames WHERE character=1 AND area_revision='area-revision'")
            .unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='previous' AND status='done'")
            .unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM training_script_catalogs").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_53_adds_group_alert_mutes_without_changing_rosters_or_alert_rules() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP VIEW muted_group_alerts;
            DROP TABLE alert_group_mutes;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO roster_organization VALUES(1,4,'{\"revision\":4,\"order\":[],\"groups\":[]}');
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(1,2,1,1,'[\"death\"]');
            PRAGMA user_version=53;").unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM roster_organization WHERE player=1 AND revision=4").unwrap().exists([]).unwrap());
        assert!(db.prepare("SELECT 1 FROM alert_preferences WHERE player=1 AND revision=2 AND kinds='[\"death\"]'").unwrap().exists([]).unwrap());
        assert!(!db.prepare("SELECT 1 FROM muted_group_alerts").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_52_adds_a_deleted_session_without_changing_existing_ignores() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE character_admissions DROP COLUMN deleted_game_session;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','secret',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO character_admissions(id,owner,server,name,installation,state,first_seen,report_after)
                VALUES('ignored',1,'Game','Name',1,'ignored',12,19);
            PRAGMA user_version=52;").unwrap();
        initialize(&mut db).unwrap();
        let saved: (String, i64, Option<String>) = db.query_row(
            "SELECT state,report_after,deleted_game_session FROM character_admissions WHERE id='ignored'",
            [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(saved, ("ignored".into(), 19, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_51_adds_optional_locale_and_preserves_appearance() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE appearance_preferences DROP COLUMN locale;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO appearance_preferences(player,revision,character_page,icon_style,theme)
            VALUES(1,7,'simple','color_badge','dark');
            PRAGMA user_version=51;").unwrap();
        initialize(&mut db).unwrap();
        let saved: (i64, String, String, String, Option<String>) = db.query_row(
            "SELECT revision,character_page,icon_style,theme,locale FROM appearance_preferences WHERE player=1",
            [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).unwrap();
        assert_eq!(saved, (7, "simple".into(), "color_badge".into(), "dark".into(), None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_50_keeps_existing_admission_decisions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE character_admissions DROP COLUMN report_after;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            INSERT INTO sroster_installation VALUES(1,'PC','secret',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO character_admissions(id,owner,server,name,installation,state,first_seen)
                VALUES('ignored',1,'Game','Name',1,'ignored',12);
            PRAGMA user_version=50;").unwrap();
        initialize(&mut db).unwrap();
        let saved: (String, i64, Option<i64>) = db.query_row(
            "SELECT state,first_seen,report_after FROM character_admissions WHERE id='ignored'",
            [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(saved, ("ignored".into(), 12, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_49_adds_roster_dismissals() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE roster_next_steps_dismissals;
            INSERT INTO sroster_player VALUES(1,'issuer','player','Name','code');
            PRAGMA user_version=49;").unwrap();
        initialize(&mut db).unwrap();
        assert!(!db.prepare("SELECT 1 FROM roster_next_steps_dismissals").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_48_preserves_active_sign_ins_when_adding_feedback() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE feedback;
            ALTER TABLE oidc_attempts DROP COLUMN feedback_entry;
            INSERT INTO oidc_attempts(digest,state,nonce,verifier,expires) VALUES('fixture','state','nonce','verifier',12345);
            PRAGMA user_version=48;").unwrap();
        initialize(&mut db).unwrap();
        let prior: (String, Option<String>) = db.query_row(
            "SELECT verifier,feedback_entry FROM oidc_attempts WHERE digest='fixture'",
            [], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(prior, ("verifier".into(), None));
        assert!(!db.prepare("SELECT 1 FROM feedback").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_155_keeps_existing_sign_in_attempts_when_adding_a_notification_target() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(
            "ALTER TABLE oidc_attempts DROP COLUMN notification_target;
             INSERT INTO oidc_attempts(digest,state,nonce,verifier,expires,feedback_entry)
                VALUES('fixture','state','nonce','verifier',unixepoch()+60,'feedback');
             PRAGMA user_version=155;",
        ).unwrap();
        initialize(&mut db).unwrap();
        assert!(db.prepare("SELECT 1 FROM oidc_attempts WHERE digest='fixture' AND verifier='verifier'
            AND feedback_entry='feedback' AND notification_target IS NULL").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_47_adds_the_system_theme_without_revising_saved_appearance() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE appearance_preferences DROP COLUMN theme;
            INSERT INTO sroster_player VALUES(1,'issuer','user','Name','code');
            INSERT INTO appearance_preferences(player,revision,character_page,icon_style)
            VALUES(1,12,'simple','color_badge');
            PRAGMA user_version=47;").unwrap();
        initialize(&mut db).unwrap();
        let saved: (i64, String, String, String) = db.query_row(
            "SELECT revision,character_page,icon_style,theme FROM appearance_preferences WHERE player=1",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).unwrap();
        assert_eq!(saved, (12, "simple".into(), "color_badge".into(), "system".into()));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_45_adds_an_empty_catalog_and_preserves_active_quests() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE quest_catalog_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO activity_frames(character,at,observations)
            VALUES(1,30,'{\"quests\":[{\"id\":1044,\"code\":\"QNO_NEWBIE_1\"}]}');
            PRAGMA user_version=45;").unwrap();

        initialize(&mut db).unwrap();

        let code: String = db.query_row(
            "SELECT json_extract(observations,'$.quests[0].code') FROM activity_frames WHERE character=1",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(code, "QNO_NEWBIE_1");
        assert!(!db.prepare("SELECT 1 FROM quest_catalog_frames").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_43_adds_an_empty_console_log_and_preserves_chat_preferences() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE native_console_log;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO chat_preferences(player,revision,categories) VALUES(1,2,'[\"guild\"]');
            PRAGMA user_version=43;").unwrap();
        initialize(&mut db).unwrap();
        let selected: (i64, String) = db.query_row(
            "SELECT revision,categories FROM chat_preferences WHERE player=1", [],
            |row| Ok((row.get(0)?,row.get(1)?)),
        ).unwrap();
        assert_eq!(selected, (2, "[\"guild\"]".into()));
        assert!(!db.prepare("SELECT 1 FROM native_console_log").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_41_leaves_existing_game_events_in_their_original_visibility_scope() {
        let mut db = Connection::open_in_memory().unwrap();
        let old = include_str!("schema.sql").replace(
            "    private_owner INTEGER REFERENCES sroster_player(id) ON DELETE CASCADE,\n", "",
        );
        db.execute_batch(&old).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES(1,1,'drop',30,'drop');
            PRAGMA user_version=41;").unwrap();
        initialize(&mut db).unwrap();
        let event = db.query_row("SELECT kind,private_owner FROM character_events WHERE id=1", [],
            |row| Ok((row.get::<_,String>(0)?,row.get::<_,Option<i64>>(1)?))).unwrap();
        assert_eq!(event, ("drop".to_owned(), None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_149_keeps_existing_watch_terms_available_after_the_label_upgrade() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(r#"ALTER TABLE alert_preferences DROP COLUMN watch_term_labels;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,watch_terms)
                VALUES(1,7,1,0,'[]','["ébène bow","ring"]');
            PRAGMA user_version=149;"#).unwrap();
        initialize(&mut db).unwrap();
        let settings = crate::alerts::settings_snapshot(&db, 1).unwrap();
        assert_eq!(settings["settings"]["revision"], 7);
        assert_eq!(settings["settings"]["watch_terms"], serde_json::json!(["ébène bow", "ring"]));
        let labels = db.query_row("SELECT watch_term_labels FROM alert_preferences WHERE player=1",
            [], |row| row.get::<_, Option<String>>(0)).unwrap();
        assert!(labels.is_none());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_40_keeps_alert_choices_and_starts_with_an_empty_watch_list() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE alert_preferences DROP COLUMN watch_terms;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes)
            VALUES(1,7,0,1,'[\"rare_drop\"]',20);
            PRAGMA user_version=40;").unwrap();
        initialize(&mut db).unwrap();
        let prefs: (i64, bool, bool, String, i64, String) = db.query_row(
            "SELECT revision,in_app,shared,kinds,no_progress_minutes,watch_terms FROM alert_preferences WHERE player=1", [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
        ).unwrap();
        assert_eq!(prefs, (7,false,true,"[\"rare_drop\"]".into(),20,"[]".into()));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_39_preserves_the_drop_source_and_category() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE drop_items DROP COLUMN facts;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES(1,1,'event',30,'drop');
            INSERT INTO drop_items(event,source,category) VALUES(1,'equipment','weapons');
            PRAGMA user_version=39;").unwrap();
        initialize(&mut db).unwrap();
        let drop: (String, String, Option<String>) = db.query_row(
            "SELECT source,category,facts FROM drop_items WHERE event=1", [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(drop, ("equipment".into(), "weapons".into(), None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_38_preserves_raw_job_progress_and_leaves_level_fractions_unavailable() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE progress_intervals DROP COLUMN job_levels_gain;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO progress_intervals(character,at,since,level,job_xp_gain) VALUES(1,30,10,60,42);
            PRAGMA user_version=38;").unwrap();
        initialize(&mut db).unwrap();
        let progress: (i64, Option<f64>) = db.query_row(
            "SELECT job_xp_gain,job_levels_gain FROM progress_intervals WHERE character=1 AND at=30",
            [], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(progress, (42, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_37_adds_widths_without_resetting_column_selection_or_revision() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(
            "ALTER TABLE roster_columns DROP COLUMN widths;
             INSERT INTO sroster_player VALUES(1,'issuer','user','Name','code');
             INSERT INTO roster_columns VALUES(1,7,'[\"character\",\"status\",\"gold\"]');
             PRAGMA user_version=37;",
        ).unwrap();
        initialize(&mut db).unwrap();
        let saved: (i64, String, String) = db.query_row(
            "SELECT revision,visible,widths FROM roster_columns WHERE player=1", [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(saved, (7, r#"["character","status","gold"]"#.to_owned(), "{}".to_owned()));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_30_keeps_saved_appearance() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(
            "INSERT INTO sroster_player VALUES(1,'issuer','user','Name','code');
             INSERT INTO appearance_preferences(player,revision,character_page,icon_style)
             VALUES(1,7,'simple','color_badge');
             PRAGMA user_version=30;",
        ).unwrap();
        initialize(&mut db).unwrap();
        let saved: (i64, String, String) = db.query_row(
            "SELECT revision,character_page,icon_style FROM appearance_preferences WHERE player=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).unwrap();
        assert_eq!(saved, (7, String::from("simple"), String::from("color_badge")));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_29_appearance_migration_preserves_page_and_revision() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(
            "DROP TABLE appearance_preferences;
             CREATE TABLE appearance_preferences (
                player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
                revision INTEGER NOT NULL,
                character_page TEXT NOT NULL CHECK(character_page IN ('full','simple'))
             );
             INSERT INTO sroster_player VALUES(1,'issuer','user','Name','code');
             INSERT INTO appearance_preferences VALUES(1,7,'simple');
             PRAGMA user_version=29;",
        ).unwrap();
        initialize(&mut db).unwrap();
        initialize(&mut db).unwrap();
        let stored: (i64, String, String) = db.query_row(
            "SELECT revision,character_page,icon_style FROM appearance_preferences WHERE player=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).unwrap();
        assert_eq!(stored, (7, String::from("simple"), String::from("standard")));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn gold_components_upgrade_preserves_existing_grouping_and_exclusions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE gold_preferences;
            CREATE TABLE gold_preferences(player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
                revision INTEGER NOT NULL, aggregation TEXT NOT NULL, excluded TEXT NOT NULL);
            INSERT INTO sroster_player VALUES(1,'issuer','user','name','friend');
            INSERT INTO gold_preferences VALUES(1,7,'by_group','[42]');
            PRAGMA user_version=12;").unwrap();
        initialize(&mut db).unwrap();
        let actual = db.query_row(
            "SELECT revision,aggregation,excluded,json_extract(components,'$.picked_up'),
                json_extract(components,'$.other') FROM gold_preferences WHERE player=1",
            [], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,
                        r.get::<_,bool>(3)?,r.get::<_,bool>(4)?)),
        ).unwrap();
        assert_eq!(actual,(7,"by_group".to_string(),"[42]".to_string(),true,true));
    }

    #[test]
    fn version_56_keeps_saved_pick_options_when_adding_item_rules() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("DROP TABLE pick_rule_frames;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,1,'{}','[]');
            INSERT INTO pick_filter_frames VALUES(1,1,NULL,'Hunt',1,'{\"options.PickPet\":true}',NULL);
            PRAGMA user_version=56;").unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(db.query_row("SELECT settings FROM pick_filter_frames WHERE character=1", [], |row| row.get::<_, String>(0)).unwrap(),
            r#"{"options.PickPet":true}"#);
        assert!(!db.prepare("SELECT 1 FROM pick_rule_frames").unwrap().exists([]).unwrap());
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_26_progress_migration_preserves_old_intervals() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE progress_intervals DROP COLUMN job_xp_gain;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO progress_intervals(character,at,since,level,xp_gain) VALUES(1,30,10,60,4);
            PRAGMA user_version=26;").unwrap();
        initialize(&mut db).unwrap();
        let (xp, job): (f64, Option<i64>) = db.query_row(
            "SELECT xp_gain,job_xp_gain FROM progress_intervals WHERE character=1 AND at=30",
            [], |r| Ok((r.get(0)?, r.get(1)?)),
        ).unwrap();
        assert_eq!((xp, job), (4.0, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_147_progress_migration_preserves_legacy_botting_seconds() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("ALTER TABLE progress_intervals DROP COLUMN botting_spans;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{}','[]');
            INSERT INTO progress_intervals(character,at,since,level,bot_seconds) VALUES(1,30,10,60,20);
            PRAGMA user_version=147;").unwrap();
        initialize(&mut db).unwrap();
        let saved: (i64, Option<String>) = db.query_row(
            "SELECT bot_seconds,botting_spans FROM progress_intervals WHERE character=1 AND at=30",
            [], |r| Ok((r.get(0)?, r.get(1)?)),
        ).unwrap();
        assert_eq!(saved, (20, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_150_history_migration_preserves_rows_without_guessing_their_locale() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch(r#"ALTER TABLE character_events DROP COLUMN game_locale;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,30,'{"game_locale":56}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind,label,amount)
            VALUES(51,1,'prior-drop',20,'drop','IŞIK',340);
            PRAGMA user_version=150;"#).unwrap();
        initialize(&mut db).unwrap();
        let saved: (String, i64, Option<i64>) = db.query_row(
            "SELECT label,amount,game_locale FROM character_events WHERE id=51 AND event_key='prior-drop'",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).unwrap();
        assert_eq!(saved, ("IŞIK".into(), 340, None));
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn version_151_preserves_alert_preferences_and_accepts_short_stuck_waits() {
        let mut db = Connection::open_in_memory().unwrap();
        let old = include_str!("schema.sql").replace(
            "CHECK(no_progress_minutes IN (1,5,10,15,20,30,60))",
            "CHECK(no_progress_minutes IN (10,15,20,30,60))",
        );
        db.execute_batch(&old).unwrap();
        db.execute_batch(r#"INSERT INTO sroster_player VALUES(1,'issuer','user','name','friend');
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes,watch_terms,watch_term_labels)
            VALUES(1,9,0,1,'["no_progress","death"]',20,'["rare blade"]','["Rare Blade"]');
            PRAGMA user_version=151;"#).unwrap();
        assert!(db.execute("UPDATE alert_preferences SET no_progress_minutes=1", []).is_err());

        initialize(&mut db).unwrap();
        let saved: (i64, bool, bool, String, i64, String, String) = db.query_row(
            "SELECT revision,in_app,shared,kinds,no_progress_minutes,watch_terms,watch_term_labels
             FROM alert_preferences WHERE player=1",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        ).unwrap();
        assert_eq!(saved, (9, false, true, r#"["no_progress","death"]"#.to_owned(), 20,
            r#"["rare blade"]"#.to_owned(), r#"["Rare Blade"]"#.to_owned()));
        for wait in [1, 5] {
            assert_eq!(db.execute("UPDATE alert_preferences SET no_progress_minutes=?1", [wait]).unwrap(), 1);
        }
        assert!(db.execute("UPDATE alert_preferences SET no_progress_minutes=2", []).is_err());
        initialize(&mut db).unwrap();
        assert_eq!(db.query_row("SELECT no_progress_minutes FROM alert_preferences", [], |r| r.get::<_, i64>(0)).unwrap(), 5);
    }

    #[test]
    fn upgrades_existing_alert_rules_with_the_default_wait() {
        let mut db = Connection::open_in_memory().unwrap();
        let old = include_str!("schema.sql").replace(
            ",\n    no_progress_minutes INTEGER NOT NULL DEFAULT 15 CHECK(no_progress_minutes IN (1,5,10,15,20,30,60))",
            "",
        );
        db.execute_batch(&old).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','user','name','friend');
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(1,4,0,1,'[\"death\"]');
            PRAGMA user_version=7;").unwrap();
        initialize(&mut db).unwrap();
        let found = db.query_row(
            "SELECT revision,in_app,shared,kinds,no_progress_minutes FROM alert_preferences WHERE player=1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?, r.get::<_, bool>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)),
        ).unwrap();
        assert_eq!(found, (4, false, true, "[\"death\"]".to_string(), 15));
    }

    #[test]
    fn preserves_legacy_receipts_row_order_and_schedule_links() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;
            INSERT INTO sroster_player VALUES(1,'issuer','user','name','friend');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'test','char',0,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
            INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES('wake',1,1,'start_bot',60,3,'UTC',1,1,unixepoch()+120);
            DROP TABLE gameplay_commands;
            CREATE TABLE gameplay_commands(id TEXT PRIMARY KEY,request_id TEXT,actor INTEGER,target INTEGER,installation INTEGER,
                action TEXT CHECK(action IN ('start_bot','stop_bot')),status TEXT,created INTEGER,expires INTEGER,completed INTEGER);
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires,completed)
                VALUES(42,'a','k',1,1,1,'start_bot','done',1,2,2),(61,'b','l',1,1,1,'stop_bot','queued',3,4,NULL);
            INSERT INTO schedule_commands VALUES('wake','a');").unwrap();
        initialize(&mut db).unwrap();
        initialize(&mut db).unwrap();
        assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM schedule_commands s JOIN gameplay_commands g ON s.command=g.id
            WHERE s.schedule='wake' AND g.rowid=42 AND g.completed=2 AND g.parameters='{}')",[],|r|r.get::<_,bool>(0)).unwrap());
        assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM gameplay_commands WHERE rowid=61 AND status='queued' AND request_id='l')",[],|r|r.get::<_,bool>(0)).unwrap());
        assert!(
            !db.prepare("PRAGMA foreign_key_check")
                .unwrap()
                .exists([])
                .unwrap()
        );
    }
}
