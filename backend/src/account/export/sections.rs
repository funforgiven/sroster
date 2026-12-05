// Each query explicitly selects exportable fields. A friend grant never adds a
// character to the exporter's owned roster, including when the grant allows play.
pub(super) const SCOPE: &str = "WITH owned AS (
    SELECT id,account_id,installation_id,reported_at FROM sroster_character WHERE owner_id=?1
), accounts AS (SELECT id FROM sroster_gameaccount WHERE owner_id=?1),
events AS (SELECT e.id FROM character_events e JOIN owned c ON c.id=e.character
           WHERE e.kind!='no_progress' AND (e.account IS NULL OR e.account IN accounts)
             AND (e.kind!='consignment_sale' OR e.account IS c.account_id)
             AND (e.private_owner IS NULL OR (e.private_owner=?1 AND e.account IS c.account_id)))";

pub(super) const SECTIONS: &[(&str, &str, &[&str])] = &[
    ("console_preferences", "SELECT settings FROM console_preferences WHERE player=?1", &["settings"]),
    ("chat_preferences", "SELECT revision,categories FROM chat_preferences WHERE player=?1", &["categories"]),
    ("profile", "SELECT p.issuer,p.subject,p.display_name,n.nickname,EXISTS(SELECT 1 FROM dashboard_pins d WHERE d.player=p.id) AS dashboard_pin_enabled
        FROM sroster_player p LEFT JOIN player_nicknames n ON n.player=p.id WHERE p.id=?1", &[]),
    ("installations", "SELECT i.id,i.name,i.created_at,i.revoked_at,reports.last_report_at,r.expires AS rotation_expires,r.completed AS rotation_completed
        FROM sroster_installation i LEFT JOIN installation_rotations r ON r.installation=i.id
        LEFT JOIN installation_reports reports ON reports.installation=i.id WHERE i.owner_id=?1 ORDER BY i.id", &[]),
    ("game_accounts", "SELECT id,server,number FROM sroster_gameaccount WHERE owner_id=?1 ORDER BY id", &[]),
    ("admission_preferences", "SELECT ask_first FROM admission_preferences WHERE owner=?1", &[]),
    ("admissions", "SELECT server,name,installation,game_account,state,first_seen,admitted_at
        FROM character_admissions WHERE owner=?1 ORDER BY first_seen,id", &[]),
    ("characters", "SELECT id,server,name,account_id,installation_id,reported_at,received_at,latest AS measurements,xp_samples
        FROM sroster_character WHERE owner_id=?1 ORDER BY id", &["measurements","xp_samples"]),
    ("combat_encounters", "SELECT e.character,e.sequence,e.observation FROM combat_encounters e
        JOIN owned c ON c.id=e.character JOIN sroster_character live ON live.id=c.id AND e.run=live.latest->>'combat_run'
        JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
        ORDER BY e.character,e.sequence", &["observation"]),
    ("inventory", "SELECT i.character,i.kind,i.at,i.changed_at,i.contents FROM inventory_containers i
        JOIN owned c ON c.id=i.character AND c.installation_id=i.installation AND c.account_id IS i.account ORDER BY i.character,i.kind", &["contents"]),
    ("guild_storage", "SELECT g.character,g.guild,g.at,g.changed_at,g.contents FROM guild_store_observations g
        JOIN owned c ON c.id=g.character AND c.installation_id=g.installation AND c.account_id IS g.account ORDER BY g.character", &["contents"]),
    ("map", "SELECT character,at,layers FROM map_frames WHERE character IN (SELECT id FROM owned) ORDER BY character", &["layers"]),
    ("monster_area_sightings", "SELECT s.character,s.model,s.name,s.level,s.region,s.x,s.y,s.z,s.zone,s.seen_at
        FROM monster_area_sightings s JOIN owned c ON c.id=s.character AND c.installation_id=s.installation AND c.account_id IS s.account
        JOIN sroster_installation i ON i.id=s.installation AND i.revoked_at IS NULL
        WHERE s.seen_at>=unixepoch()-2592000 ORDER BY s.character,s.seen_at DESC,s.model", &[]),
    ("social", "SELECT f.character,f.at,CASE WHEN EXISTS(SELECT 1 FROM sroster_installation i
        WHERE i.id=f.installation AND i.revoked_at IS NULL) THEN f.observations
        ELSE json_remove(f.observations,'$.players','$.taxi') END AS observations FROM social_frames f JOIN owned c ON c.id=f.character
        AND c.installation_id=f.installation AND c.account_id IS f.account WHERE f.observations IS NOT NULL ORDER BY f.character", &["observations"]),
    ("activity", "SELECT f.character,f.at,f.observations FROM activity_frames f JOIN owned c ON c.id=f.character
        AND c.reported_at=f.at ORDER BY f.character", &["observations"]),
    ("protection", "SELECT p.character,p.profile,p.at,p.settings FROM protection_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("attack", "SELECT p.character,p.profile,p.at,p.settings FROM attack_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("town", "SELECT p.character,p.profile,p.at,p.settings FROM town_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("town_buy", "SELECT p.character,p.at,p.items FROM town_buy_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account
        JOIN sroster_character live ON live.id=c.id AND p.revision=json_extract(live.latest,'$.town_buy_revision')
        JOIN sroster_installation i ON i.id=p.installation AND i.revoked_at IS NULL ORDER BY p.character", &["items"]),
    ("trade_items", "SELECT f.character,f.at,f.items FROM trade_item_frames f
        JOIN owned c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
        JOIN sroster_character live ON live.id=c.id AND f.revision=json_extract(live.latest,'$.trade_items_revision')
        JOIN sroster_installation i ON i.id=f.installation AND i.revoked_at IS NULL ORDER BY f.character", &["items"]),
    ("stall_rules", "SELECT f.character,f.at,f.rules FROM stall_rule_frames f
        JOIN owned c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
        JOIN sroster_character live ON live.id=c.id AND f.revision=json_extract(live.latest,'$.stall_rules_revision')
        JOIN sroster_installation i ON i.id=f.installation AND i.revoked_at IS NULL ORDER BY f.character", &["rules"]),
    ("pick_filter", "SELECT p.character,p.profile,p.at,p.settings FROM pick_filter_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("pick_rules", "SELECT p.character,p.at,p.source,p.rules FROM pick_rule_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account
        JOIN sroster_character live ON live.id=c.id AND p.revision=json_extract(live.latest,'$.pick_rules_revision')
        JOIN sroster_installation i ON i.id=p.installation AND i.revoked_at IS NULL
        WHERE p.source=CASE json_extract(live.latest,'$.pick_rules_source') WHEN 'locale_shared' THEN 'locale_shared' ELSE 'personal' END
            AND (p.source='personal' OR i.owner_id=?1) ORDER BY p.character", &["rules"]),
    ("party_settings", "SELECT p.character,p.profile,p.at,p.settings FROM party_settings_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("training_settings", "SELECT p.character,p.profile,p.at,p.settings,p.areas,p.conditions,
        json_extract(p.standalone,'$.rules') AS standalone_conditions,
        json_remove(p.flowers,'$.choices') AS flowers,json_extract(p.flowers,'$.choices') AS flower_catalog FROM training_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character",
        &["settings", "areas", "conditions", "standalone_conditions", "flowers", "flower_catalog"]),
    ("trace_settings", "SELECT p.character,p.profile,p.at,p.settings FROM trace_settings_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("auto_configure", "SELECT p.character,p.profile,p.at,p.settings FROM auto_configure_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("bot_notifications", "SELECT p.character,p.profile,p.at,p.settings FROM bot_notification_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("pet_settings", "SELECT p.character,p.profile,p.at,p.settings FROM pet_settings_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("quest_options", "SELECT p.character,p.profile,p.at,p.settings FROM quest_option_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("trade_options", "SELECT p.character,p.profile,p.at,p.settings FROM trade_option_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("stall_options", "SELECT p.character,p.profile,p.at,p.settings FROM stall_option_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("exchange", "SELECT p.character,p.profile,p.at,p.settings FROM exchange_settings_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("academy", "SELECT p.character,p.profile,p.at,p.settings FROM academy_settings_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("guild_settings", "SELECT p.character,p.profile,p.at,p.settings FROM guild_settings_frames p
        JOIN owned c ON c.id=p.character AND c.installation_id=p.installation AND c.account_id IS p.account ORDER BY p.character", &["settings"]),
    ("quest_rules", "SELECT f.character,f.at,f.rules FROM quest_rule_frames f
        JOIN owned c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
        JOIN sroster_character live ON live.id=c.id AND f.revision=json_extract(live.latest,'$.quest_rules_revision')
        JOIN sroster_installation i ON i.id=f.installation AND i.revoked_at IS NULL ORDER BY f.character", &["rules"]),
    ("stalls", "SELECT s.character,s.at,s.open,coalesce(p.enabled,0) AS published FROM character_stalls s
        JOIN owned c ON c.id=s.character AND c.installation_id=s.installation AND c.account_id IS s.account
        LEFT JOIN stall_publication p ON p.character=c.id ORDER BY s.character", &[]),
    ("stall_items", "SELECT i.character,i.slot,i.name,i.category,i.quantity,i.unit_gold,
        CAST(i.total_gold AS TEXT) AS total_gold,i.model,i.details FROM stall_items i
        JOIN character_stalls s ON s.character=i.character
        JOIN owned c ON c.id=s.character AND c.installation_id=s.installation AND c.account_id IS s.account
        ORDER BY i.character,i.slot", &["details"]),
    ("consignment", "SELECT f.character,f.observed_at,f.items FROM consignment_frames f
        JOIN owned c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account AND c.reported_at=f.report_at
        JOIN social_frames s ON s.character=c.id AND s.installation=f.installation AND s.account IS f.account AND s.session=f.session
        WHERE f.has_list=1 ORDER BY f.character", &["items"]),
    ("events", "SELECT e.id,e.character,e.account,e.at,e.kind,e.label,e.amount,e.previous,
        l.elapsed AS level_elapsed,d.source AS drop_source,d.category AS drop_category,d.facts AS drop_facts
        FROM character_events e LEFT JOIN character_level_times l ON l.event=e.id LEFT JOIN drop_items d ON d.event=e.id
        WHERE e.id IN events ORDER BY e.id", &["drop_facts"]),
    ("native_console_log", "SELECT n.character,n.at,n.category,n.kind,n.amount,n.x,n.y,n.label,n.sp,n.version,n.python_version
        FROM native_console_log n JOIN owned c ON c.id=n.character AND c.installation_id=n.installation AND c.account_id IS n.account
        JOIN sroster_installation i ON i.id=n.installation AND i.revoked_at IS NULL
        WHERE n.owner=?1 AND n.at>=unixepoch()-86400 ORDER BY n.id", &[]),
    ("map_event_positions", "SELECT event,installation,region,x,y,zone,z FROM map_event_positions
        WHERE event IN events ORDER BY event", &[]),
    ("alchemy_attempts", "SELECT event,slot,success,model,stone FROM alchemy_attempts WHERE event IN events ORDER BY event", &["stone"]),
    ("stall_sales", "SELECT event,slot,buyer,model,name,quantity,CAST(total_gold AS TEXT) AS total_gold
        FROM stall_sales WHERE event IN events ORDER BY event", &[]),
    ("consignment_sales", "SELECT event,model,quantity,listed_price
        FROM consignment_sales WHERE event IN events ORDER BY event", &[]),
    ("death_recaps", "SELECT r.event,r.context FROM death_recaps r
        JOIN character_events e ON e.id=r.event JOIN owned c ON c.id=e.character AND e.account=c.account_id
        WHERE r.event IN events ORDER BY r.event", &["context"]),
    ("party_loot", "SELECT p.event,p.recipient,p.quantity,p.plus,p.category FROM party_loot_receipts p
        JOIN character_events e ON e.id=p.event JOIN owned c ON c.id=e.character AND e.account IS c.account_id
        WHERE p.event IN events ORDER BY p.event", &[]),
    ("gold", "SELECT character,account,at,balance FROM gold_samples WHERE character IN (SELECT id FROM owned)
        AND (account IS NULL OR account IN accounts) ORDER BY character,at", &[]),
    ("game_ping", "SELECT character,account,at,ms,source FROM game_ping_samples WHERE character IN (SELECT id FROM owned)
        AND account IN accounts ORDER BY character,at", &[]),
    ("gold_pickups", "SELECT character,account,at,amount,balance FROM gold_pickups WHERE character IN (SELECT id FROM owned)
        AND (account IS NULL OR account IN accounts) ORDER BY character,at", &[]),
    ("gold_stall_credits", "SELECT character,account,from_at,opening,at,balance,amount FROM gold_stall_credits
        WHERE character IN (SELECT id FROM owned) AND account IN accounts ORDER BY character,at", &[]),
    ("gold_wallet_observations", "SELECT character,account,at,balance FROM gold_wallet_observations
        WHERE character IN (SELECT id FROM owned) AND account IN accounts ORDER BY character,at", &[]),
    ("gold_town_estimates", "SELECT character,account,at,change,balance,from_at FROM gold_town_estimates WHERE character IN (SELECT id FROM owned)
        AND (account IS NULL OR account IN accounts) ORDER BY character,at", &[]),
    ("progress", "SELECT character,account,at,since,from_level,level,xp_gain,levels_gain,sp_change,gold_change,kills,bot_seconds,job_xp_gain,job_levels_gain,botting_spans
        FROM progress_intervals WHERE character IN (SELECT id FROM owned) AND (account IS NULL OR account IN accounts) ORDER BY character,at", &["botting_spans"]),
    ("commands", "SELECT g.id,c.id AS character,g.actor=?1 AS issued_by_me,g.action,
        CASE WHEN c.id IS NOT NULL THEN json_remove(g.parameters,'$.password_proof') END AS parameters,
        RECEIPT_STATUS AS status,g.created,g.expires,g.completed,CASE WHEN c.id IS NOT NULL THEN
            IIF(g.arrival_observed,'true','false') END AS arrival_observed
        FROM gameplay_commands g LEFT JOIN owned c ON c.id=g.target
        WHERE g.actor=?1 OR (c.id IS NOT NULL AND NOT SHARED_PICK_RECEIPT) ORDER BY g.rowid", &["parameters","arrival_observed"]),
    ("schedules", "SELECT s.id,CASE WHEN s.character IS NULL THEN 'all_owned' ELSE 'character' END AS scope,c.id AS character,
        s.action,s.minute,s.weekdays,s.timezone,s.enabled,s.revision,s.next_at,s.last_at,s.last_count
        FROM schedules s LEFT JOIN owned c ON c.id=s.character WHERE s.actor=?1 ORDER BY s.id", &[]),
    ("schedule_receipts", "SELECT sc.schedule,sc.command FROM schedule_commands sc
        JOIN schedules s ON s.id=sc.schedule JOIN gameplay_commands g ON g.id=sc.command
        WHERE s.actor=?1 AND g.target IN (SELECT id FROM owned) ORDER BY sc.schedule,sc.command", &[]),
    ("notes", "SELECT id,title,body,done,todos,revision,updated FROM notes WHERE owner=?1 ORDER BY id", &["todos"]),
    ("note_characters", "SELECT n.note,n.character FROM note_characters n JOIN notes p ON p.id=n.note
        WHERE p.owner=?1 AND n.character IN (SELECT id FROM owned) ORDER BY n.note,n.character", &[]),
    ("reminders", "SELECT r.note,r.id,r.kind,c.id AS character,r.threshold,r.armed,r.fired,r.read_at,
        CASE WHEN c.id IS NOT NULL THEN r.cause END AS cause FROM note_reminders r
        JOIN notes n ON n.id=r.note LEFT JOIN owned c ON c.id=r.character WHERE n.owner=?1 ORDER BY r.note,r.id", &[]),
    ("history_marks", "SELECT id,name,at FROM history_marks WHERE author=?1 ORDER BY id", &[]),
    ("marked_characters", "SELECT t.mark,t.character,t.last_report FROM history_mark_targets t JOIN history_marks m ON m.id=t.mark
        WHERE m.author=?1 AND t.character IN (SELECT id FROM owned) ORDER BY t.mark,t.character", &[]),
    ("marked_events", "SELECT t.mark,t.event FROM history_mark_existing t JOIN history_marks m ON m.id=t.mark
        WHERE m.author=?1 AND t.event IN events ORDER BY t.mark,t.event", &[]),
    ("routes", "SELECT id,server,name,script,created_at,fare_quote FROM saved_route_scripts WHERE player=?1 ORDER BY id", &["fare_quote"]),
    ("route_calculations", "SELECT n.id,n.mode,n.status,n.destination,n.created,n.expires,n.script,n.character,n.itinerary
        FROM native_route_requests n JOIN owned c ON c.id=n.character AND c.installation_id=n.installation AND c.account_id IS n.account
        WHERE n.actor=?1 AND n.expires>unixepoch()-900 ORDER BY n.created,n.id", &["destination","itinerary"]),
    ("roster_groups", "SELECT revision,organization FROM roster_organization WHERE player=?1", &["organization"]),
    ("alert_group_mutes", "SELECT group_id,kind FROM alert_group_mutes WHERE player=?1 ORDER BY group_id,kind", &[]),
    ("roster_summary_preferences", "SELECT settings FROM roster_summary_preferences WHERE player=?1", &["settings"]),
    ("roster_columns", "SELECT revision,visible,widths FROM roster_columns WHERE player=?1", &["visible", "widths"]),
    ("appearance_preferences", "SELECT revision,character_page,icon_style,theme,locale,
        CASE alchemy_show_all_items WHEN 1 THEN 'true' ELSE 'false' END AS alchemy_show_all_items
        FROM appearance_preferences WHERE player=?1", &["alchemy_show_all_items"]),
    ("expiry_warning_preferences", "SELECT revision,days,style FROM expiry_warning_preferences WHERE player=?1", &[]),
    ("feedback", "SELECT id,created,category,page,message,contact FROM feedback WHERE author=?1 ORDER BY created,id", &[]),
    ("roster_next_steps", "SELECT dismissed_at FROM roster_next_steps_dismissals WHERE player=?1", &[]),
    ("gold_preferences", "SELECT revision,aggregation,components,(SELECT json_group_array(e.value) FROM json_each(p.excluded) e
        WHERE e.value IN (SELECT id FROM owned)) AS excluded FROM gold_preferences p WHERE p.player=?1", &["components","excluded"]),
    ("dashboard_layout", "SELECT revision,settings FROM dashboard_layouts WHERE player=?1", &["settings"]),
    ("overview_layouts", "SELECT json_set(settings,'$.overrides',json((
        SELECT json_group_array(json(o.value)) FROM json_each(settings,'$.overrides') o
        WHERE json_extract(o.value,'$.character_id') IN (SELECT id FROM owned)))) AS settings
        FROM overview_layouts WHERE player=?1", &["settings"]),
    ("layout_publications", "SELECT id,surface,device,source,title,author,visibility,board,created,revision
        FROM layout_gallery WHERE owner=?1 ORDER BY created,id", &["board"]),
    ("layout_likes", "SELECT publication FROM layout_gallery_likes WHERE player=?1 ORDER BY publication", &[]),
    ("layout_adoptions", "SELECT publication,surface,device FROM layout_gallery_uses WHERE player=?1
        ORDER BY surface,device", &[]),
    ("hidden_map_layers", "SELECT layer FROM hidden_map_layers WHERE player=?1 ORDER BY layer", &[]),
    ("map_idle_preferences", "SELECT minutes FROM map_idle_preferences WHERE player=?1", &[]),
    ("map_event_preferences", "SELECT visible,hours,deaths,rares,equipment FROM map_event_preferences WHERE player=?1", &[]),
    ("viewer3d_preferences", "SELECT revision,settings FROM viewer3d_preferences WHERE player=?1", &["settings"]),
    ("viewer3d_scene_consents", "SELECT server,region,granted_at FROM viewer3d_scene_consents WHERE player=?1 ORDER BY server,region", &[]),
    ("alert_preferences", "SELECT revision,in_app,shared,kinds,no_progress_minutes,
        coalesce(watch_term_labels,watch_terms) AS watch_terms FROM alert_preferences WHERE player=?1", &["kinds","watch_terms"]),
    ("quiet_hours", "SELECT revision,enabled,timezone,starts,ends,exceptions FROM alert_quiet_hours WHERE player=?1", &["exceptions"]),
    ("discord_delivery", "SELECT revision,enabled,webhook IS NOT NULL AS configured FROM discord_alert_settings WHERE player=?1", &[]),
    ("discord_receipts", "SELECT CASE WHEN kind IN ('test','reminder') THEN kind ELSE 'event' END AS kind,
        state,created,attempted_at FROM discord_alert_deliveries WHERE recipient=?1 ORDER BY created,id", &[]),
    ("telegram_delivery", "SELECT revision,kinds,destination IS NOT NULL AS connected FROM telegram_alert_settings WHERE player=?1", &["kinds"]),
    ("telegram_receipts", "SELECT CASE WHEN kind IN ('test','reminder') THEN kind ELSE 'event' END AS kind,
        state,created,attempted_at FROM telegram_alert_deliveries WHERE recipient=?1 ORDER BY created,id", &[]),
    ("push_devices", "SELECT id,name,created,expires FROM push_devices WHERE player=?1 ORDER BY created,id", &[]),
    ("push_receipts", "SELECT q.device,CASE WHEN q.kind IN ('test','reminder') THEN q.kind ELSE 'event' END AS kind,
        q.state,q.created,q.attempted_at FROM push_alert_deliveries q
        JOIN push_devices d ON d.id=q.device WHERE d.player=?1 ORDER BY q.created,q.id", &[]),
    ("alerts", "SELECT id,kind,at,read_at,CASE WHEN event IN events THEN event END AS event,
        CASE WHEN kind='no_progress' THEN (SELECT amount FROM character_events e WHERE e.id=gameplay_alerts.event) END AS no_progress_minutes
        FROM gameplay_alerts WHERE recipient=?1 ORDER BY id", &[]),
    ("overlay", "SELECT revision,settings,session_at FROM stream_overlays WHERE owner=?1", &["settings"]),
    ("overlay_session_reports", "SELECT character,report_at FROM overlay_session_reports WHERE owner=?1 ORDER BY character", &[]),
    ("overlay_previews", "SELECT kind,started FROM overlay_preview_samples WHERE owner=?1 ORDER BY kind", &[]),
    ("outgoing_grants", "SELECT g.access,g.permissions,g.character_id,g.account_id,g.all_accounts_owner IS NOT NULL AS all_accounts,
        coalesce(n.nickname,p.display_name) AS friend,x.expires_at
        FROM sroster_friendgrant g JOIN sroster_player p ON p.id=g.grantee_id LEFT JOIN player_nicknames n ON n.player=p.id
        LEFT JOIN friend_grant_expirations x ON x.grant_id=g.id
        WHERE g.character_id IN (SELECT id FROM owned) OR g.account_id IN accounts OR g.all_accounts_owner=?1 ORDER BY g.id", &["permissions"]),
    ("incoming_grants", "SELECT g.access,g.permissions,
        CASE WHEN g.all_accounts_owner IS NOT NULL THEN 'all_accounts' WHEN g.account_id IS NOT NULL THEN 'account' ELSE 'character' END AS scope,
        coalesce(n.nickname,p.display_name) AS owner,x.expires_at FROM active_friend_grants g
        LEFT JOIN sroster_character c ON c.id=g.character_id LEFT JOIN sroster_gameaccount a ON a.id=g.account_id
        JOIN sroster_player p ON p.id=coalesce(g.all_accounts_owner,c.owner_id,a.owner_id) LEFT JOIN player_nicknames n ON n.player=p.id
        LEFT JOIN friend_grant_expirations x ON x.grant_id=g.id WHERE g.grantee_id=?1 ORDER BY g.id", &["permissions"]),
    ("public_links", "SELECT character_id,label,sections,created_at,revoked_at FROM sroster_publiclink
        WHERE character_id IN (SELECT id FROM owned) ORDER BY id", &["sections"]),
    ("item_pictures", "SELECT character,item,theme,show_name,revision,expires_at,locale,png AS png_base64
        FROM item_picture_links WHERE owner=?1 AND character IN (SELECT id FROM owned) ORDER BY id", &["item"]),
    ("browser_sessions", "SELECT d.device,d.started,d.last_used,s.expires FROM web_sessions s
        JOIN browser_session_details d ON d.session=s.digest WHERE s.player=?1 AND s.expires>unixepoch() ORDER BY s.expires,d.started", &[]),
];
