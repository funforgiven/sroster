-- Tables created by the initial Sroster development receiver are adopted in place.

CREATE TABLE IF NOT EXISTS "sroster_installation" (
    "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
    "name" varchar(100) NOT NULL,
    "credential_digest" varchar(64) NOT NULL UNIQUE,
    "created_at" datetime NOT NULL,
    "revoked_at" datetime NULL,
    "owner_id" bigint NOT NULL REFERENCES "sroster_player" ("id") DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE IF NOT EXISTS installation_reports (
    installation INTEGER PRIMARY KEY REFERENCES sroster_installation(id) ON DELETE CASCADE,
    last_report_at INTEGER NOT NULL CHECK(last_report_at>=0)
);

CREATE TABLE IF NOT EXISTS "sroster_character" (
    "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
    "server" varchar(120) NOT NULL,
    "name" varchar(120) NOT NULL,
    "reported_at" bigint NOT NULL,
    "received_at" datetime NOT NULL,
    "latest" text NOT NULL CHECK ((JSON_VALID("latest") OR "latest" IS NULL)),
    "xp_samples" text NOT NULL CHECK ((JSON_VALID("xp_samples") OR "xp_samples" IS NULL)),
    "owner_id" bigint NOT NULL REFERENCES "sroster_player" ("id") DEFERRABLE INITIALLY DEFERRED,
    "installation_id" bigint NOT NULL REFERENCES "sroster_installation" ("id") DEFERRABLE INITIALLY DEFERRED,
    "account_id" bigint NULL REFERENCES "sroster_gameaccount" ("id") DEFERRABLE INITIALLY DEFERRED,
    CONSTRAINT "unique_owned_character" UNIQUE ("owner_id", "server", "name")
);

CREATE TABLE IF NOT EXISTS "sroster_publiclink" (
    "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
    "digest" varchar(64) NOT NULL UNIQUE,
    "label" varchar(80) NOT NULL,
    "sections" text NOT NULL CHECK ((JSON_VALID("sections") OR "sections" IS NULL)),
    "created_at" datetime NOT NULL,
    "revoked_at" datetime NULL,
    "character_id" bigint NOT NULL REFERENCES "sroster_character" ("id") DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE IF NOT EXISTS "sroster_player" (
    "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
    "issuer" varchar(200) NOT NULL,
    "subject" varchar(255) NOT NULL,
    "display_name" varchar(255) NOT NULL,
    "friend_code" char(32) NOT NULL UNIQUE,
    CONSTRAINT "unique_oidc_identity" UNIQUE ("issuer", "subject")
);

CREATE TABLE IF NOT EXISTS "sroster_gameaccount" (
    "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
    "server" varchar(120) NOT NULL,
    "number" bigint unsigned NOT NULL CHECK ("number" >= 0),
    "owner_id" bigint NOT NULL REFERENCES "sroster_player" ("id") DEFERRABLE INITIALLY DEFERRED,
    CONSTRAINT "unique_game_account" UNIQUE ("owner_id", "server", "number")
);

CREATE TABLE IF NOT EXISTS "sroster_friendgrant" (
    "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
    "access" varchar(4) NOT NULL,
    "character_id" bigint NULL REFERENCES "sroster_character" ("id") DEFERRABLE INITIALLY DEFERRED,
    "grantee_id" bigint NOT NULL REFERENCES "sroster_player" ("id") DEFERRABLE INITIALLY DEFERRED,
    "account_id" bigint NULL REFERENCES "sroster_gameaccount" ("id") DEFERRABLE INITIALLY DEFERRED,
    "all_accounts_owner" bigint NULL REFERENCES "sroster_player" ("id") ON DELETE CASCADE,
    permissions TEXT NOT NULL DEFAULT '[]' CHECK(json_type(permissions)='array'),
    CONSTRAINT "one_grant_target" CHECK (
        ("character_id" IS NOT NULL) + ("account_id" IS NOT NULL) + ("all_accounts_owner" IS NOT NULL) = 1),
    CONSTRAINT "unique_character_grant" UNIQUE ("grantee_id", "character_id"),
    CONSTRAINT "unique_account_grant" UNIQUE ("grantee_id", "account_id"),
    CONSTRAINT "unique_all_accounts_grant" UNIQUE ("grantee_id", "all_accounts_owner")
);

CREATE INDEX IF NOT EXISTS "sroster_installation_owner_id_c3b887d4" ON "sroster_installation" ("owner_id");

CREATE INDEX IF NOT EXISTS "sroster_character_owner_id_da3aecfc" ON "sroster_character" ("owner_id");

CREATE INDEX IF NOT EXISTS "sroster_character_installation_id_40dfbf0e" ON "sroster_character" ("installation_id");

CREATE INDEX IF NOT EXISTS "sroster_publiclink_character_id_334e131a" ON "sroster_publiclink" ("character_id");

CREATE INDEX IF NOT EXISTS "sroster_character_account_id_364e848c" ON "sroster_character" ("account_id");

CREATE INDEX IF NOT EXISTS "sroster_gameaccount_owner_id_e8d8de14" ON "sroster_gameaccount" ("owner_id");

CREATE INDEX IF NOT EXISTS "sroster_friendgrant_character_id_a22a1150" ON "sroster_friendgrant" ("character_id");

CREATE INDEX IF NOT EXISTS "sroster_friendgrant_grantee_id_473b15c8" ON "sroster_friendgrant" ("grantee_id");

CREATE INDEX IF NOT EXISTS "sroster_friendgrant_account_id_66742765" ON "sroster_friendgrant" ("account_id");
CREATE INDEX IF NOT EXISTS friendgrant_all_accounts_owner ON sroster_friendgrant(all_accounts_owner)
    WHERE all_accounts_owner IS NOT NULL;

CREATE TABLE IF NOT EXISTS web_sessions (
    digest TEXT PRIMARY KEY,
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    csrf TEXT NOT NULL,
    expires INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS player_verified_emails (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    digest TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS player_verified_emails_by_digest ON player_verified_emails(digest);

CREATE TABLE IF NOT EXISTS friend_recipient_reviews (
    digest TEXT PRIMARY KEY,
    session TEXT NOT NULL REFERENCES web_sessions(digest) ON DELETE CASCADE,
    recipient INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    email_digest TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS friend_recipient_reviews_expiry ON friend_recipient_reviews(expires_at);
CREATE INDEX IF NOT EXISTS friend_recipient_reviews_session ON friend_recipient_reviews(session);

CREATE TABLE IF NOT EXISTS friend_email_lookup_limits (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    minute INTEGER NOT NULL,
    lookups INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS browser_session_details (
    session TEXT PRIMARY KEY REFERENCES web_sessions(digest) ON DELETE CASCADE,
    handle TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
    device TEXT,
    started INTEGER,
    last_used INTEGER
);
CREATE TRIGGER IF NOT EXISTS track_new_browser_session AFTER INSERT ON web_sessions
BEGIN
    INSERT INTO browser_session_details(session,started,last_used) VALUES(NEW.digest,unixepoch(),unixepoch());
END;
INSERT INTO browser_session_details(session)
    SELECT digest FROM web_sessions s WHERE NOT EXISTS (
        SELECT 1 FROM browser_session_details d WHERE d.session=s.digest
    );

CREATE TABLE IF NOT EXISTS oidc_attempts (
    digest TEXT PRIMARY KEY,
    state TEXT NOT NULL,
    nonce TEXT NOT NULL,
    verifier TEXT NOT NULL,
    expires INTEGER NOT NULL,
    feedback_entry TEXT,
    notification_target TEXT
);

CREATE TABLE IF NOT EXISTS oidc_deletion_attempts (
    digest TEXT PRIMARY KEY,
    state TEXT NOT NULL,
    nonce TEXT NOT NULL,
    verifier TEXT NOT NULL,
    session TEXT NOT NULL UNIQUE REFERENCES web_sessions(digest) ON DELETE CASCADE,
    started INTEGER NOT NULL,
    expires INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS account_deletion_proofs (
    session TEXT PRIMARY KEY REFERENCES web_sessions(digest) ON DELETE CASCADE,
    digest TEXT NOT NULL UNIQUE,
    expires INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS gameplay_commands (
    id TEXT PRIMARY KEY,
    request_id TEXT NOT NULL,
    actor INTEGER NOT NULL REFERENCES sroster_player(id),
    target INTEGER NOT NULL REFERENCES sroster_character(id),
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    action TEXT NOT NULL CHECK (action IN ('start_bot','stop_bot','set_training_radius','return_to_town','disconnect','sort_inventory','set_profile','set_training_area','start_trace','stop_trace','reverse_return','leave_party','job_suit_on','job_suit_off','start_trade','stop_trade','add_alchemy_plus','start_alchemy','stop_alchemy','clear_alchemy_queue','set_auto_mastery','set_protection','set_attack','set_town','set_party','set_training','edit_training_area','assign_training_script','set_trace','set_auto_configure','set_bot_notifications','set_pick_filter','edit_training_condition','edit_pick_rules','restore_profile_backup','edit_town_buy','edit_training_flowers','set_pet','set_quest_options','edit_quest_rules','set_trade_options','edit_trade_items','set_stall_options','edit_stall_rules','set_exchange','set_academy','set_guild','donate_guild_gp','invite_guild_member','walk_to','use_teleport')),
    parameters TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(parameters) AND json_type(parameters)='object'),
    status TEXT NOT NULL CHECK (status IN ('queued','dispatched','done','failed','cancelled')),
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    completed INTEGER,
    arrival_observed INTEGER NOT NULL DEFAULT 0 CHECK(arrival_observed IN (0,1)),
    UNIQUE (actor, request_id)
);
CREATE INDEX IF NOT EXISTS commands_by_target ON gameplay_commands(target, created);

CREATE TABLE IF NOT EXISTS command_dispatch (
    command TEXT PRIMARY KEY REFERENCES gameplay_commands(id) ON DELETE CASCADE,
    game_session TEXT NOT NULL,
    authorized INTEGER NOT NULL DEFAULT 0 CHECK(authorized IN (0,1))
);

CREATE TABLE IF NOT EXISTS command_browser_sessions (
    command TEXT PRIMARY KEY REFERENCES gameplay_commands(id) ON DELETE CASCADE,
    browser_session TEXT REFERENCES web_sessions(digest) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS commands_by_browser_session ON command_browser_sessions(browser_session);

CREATE TRIGGER IF NOT EXISTS cancel_commands_on_browser_withdrawal
AFTER UPDATE OF browser_session ON command_browser_sessions
WHEN NEW.browser_session IS NULL AND OLD.browser_session IS NOT NULL
BEGIN
    UPDATE gameplay_commands SET status='cancelled',completed=unixepoch()
    WHERE id=NEW.command AND expires>unixepoch() AND (status='queued' OR (status='dispatched' AND EXISTS (
        SELECT 1 FROM command_dispatch WHERE command=NEW.command AND authorized=0)));
END;

CREATE TABLE IF NOT EXISTS inventory_containers (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    contents TEXT CHECK (contents IS NULL OR json_valid(contents)),
    changed_at INTEGER,
    PRIMARY KEY(character,kind)
);

CREATE TABLE IF NOT EXISTS notes (
    id TEXT PRIMARY KEY,
    owner INTEGER NOT NULL REFERENCES sroster_player(id),
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    done INTEGER NOT NULL,
    todos TEXT NOT NULL CHECK(json_valid(todos)),
    revision INTEGER NOT NULL,
    updated INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS notes_by_owner ON notes(owner,updated DESC,id);

CREATE TABLE IF NOT EXISTS feedback (
    id TEXT PRIMARY KEY,
    author INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    request_id TEXT NOT NULL,
    category TEXT NOT NULL CHECK(category IN ('incorrect','missing','idea','problem','translation','other')),
    page TEXT,
    message TEXT NOT NULL CHECK(length(message) BETWEEN 10 AND 2000),
    contact TEXT,
    created INTEGER NOT NULL,
    relay_state TEXT NOT NULL CHECK(relay_state IN ('not_configured','queued','sending','sent','failed','unconfirmed','cancelled')),
    relay_after INTEGER NOT NULL DEFAULT 0,
    relay_attempts INTEGER NOT NULL DEFAULT 0,
    relay_tag TEXT,
    UNIQUE(author,request_id)
);
CREATE INDEX IF NOT EXISTS feedback_latest ON feedback(created DESC,id DESC);
CREATE INDEX IF NOT EXISTS feedback_by_author ON feedback(author,created DESC,id DESC);
CREATE INDEX IF NOT EXISTS feedback_notice_queue ON feedback(relay_after,created,id) WHERE relay_state='queued';

CREATE TABLE IF NOT EXISTS note_characters (
    note TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    PRIMARY KEY(note,character)
);

CREATE TABLE IF NOT EXISTS note_reminders (
    note TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('time','level','gold','death','offline','bot_stop')),
    character INTEGER REFERENCES sroster_character(id) ON DELETE CASCADE,
    threshold INTEGER,
    armed INTEGER NOT NULL DEFAULT 0,
    fired INTEGER,
    read_at INTEGER,
    armed_after INTEGER,
    cause TEXT CHECK(cause IS NULL OR (kind='offline' AND cause IN ('game_disconnect','report_timeout'))),
    PRIMARY KEY(note,id)
);
CREATE INDEX IF NOT EXISTS reminders_by_character ON note_reminders(character,kind) WHERE fired IS NULL;
CREATE INDEX IF NOT EXISTS reminders_by_time ON note_reminders(kind,threshold) WHERE fired IS NULL;

CREATE TABLE IF NOT EXISTS character_events (
    id INTEGER PRIMARY KEY,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    event_key TEXT NOT NULL,
    at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    label TEXT,
    amount INTEGER,
    previous INTEGER,
    private_owner INTEGER REFERENCES sroster_player(id) ON DELETE CASCADE,
    wallet_since INTEGER,
    game_locale INTEGER CHECK(game_locale BETWEEN 1 AND 255),
    UNIQUE(character,event_key)
);
CREATE INDEX IF NOT EXISTS events_by_time ON character_events(at DESC,id DESC);
CREATE INDEX IF NOT EXISTS events_by_character ON character_events(character,at DESC,id DESC);
CREATE INDEX IF NOT EXISTS events_by_character_id ON character_events(character,id DESC);

CREATE TABLE IF NOT EXISTS premium_periods (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    model INTEGER NOT NULL CHECK(model BETWEEN 1 AND 4294967295),
    cycle INTEGER NOT NULL CHECK(cycle>0),
    expires_at INTEGER NOT NULL CHECK(expires_at>=0),
    stage INTEGER NOT NULL CHECK(stage BETWEEN 0 AND 2),
    PRIMARY KEY(character,account)
);

CREATE TABLE IF NOT EXISTS vip_periods (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL CHECK(expires_at>=0),
    stage INTEGER NOT NULL CHECK(stage BETWEEN 0 AND 2),
    PRIMARY KEY(character,account)
);

CREATE TABLE IF NOT EXISTS stall_sales (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    slot INTEGER NOT NULL CHECK(slot BETWEEN 0 AND 9),
    buyer TEXT NOT NULL CHECK(length(buyer) BETWEEN 1 AND 120),
    model INTEGER CHECK(model BETWEEN 1 AND 4294967295),
    name TEXT CHECK(length(name) BETWEEN 1 AND 120),
    quantity INTEGER CHECK(quantity BETWEEN 1 AND 65535),
    total_gold INTEGER CHECK(total_gold >= 0),
    sale_installation INTEGER REFERENCES sroster_installation(id),
    sale_session TEXT,
    balance_from_at INTEGER CHECK(balance_from_at>0),
    CHECK((model IS NULL AND name IS NULL AND quantity IS NULL AND total_gold IS NULL)
       OR (model IS NOT NULL AND quantity IS NOT NULL AND total_gold IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS party_loot_receipts (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    recipient TEXT NOT NULL CHECK(length(recipient) BETWEEN 1 AND 120),
    quantity INTEGER CHECK(quantity BETWEEN 1 AND 65535),
    plus INTEGER CHECK(plus BETWEEN 0 AND 255),
    category TEXT,
    CHECK(quantity IS NULL OR plus IS NULL)
);

CREATE TABLE IF NOT EXISTS map_event_positions (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    region INTEGER NOT NULL CHECK(region BETWEEN 0 AND 65535),
    x REAL NOT NULL CHECK(x BETWEEN -1000000 AND 1000000),
    y REAL NOT NULL CHECK(y BETWEEN -1000000 AND 1000000),
    zone TEXT CHECK(zone IS NULL OR length(zone) BETWEEN 1 AND 120),
    z REAL CHECK(z IS NULL OR z BETWEEN -1000000 AND 1000000)
);
CREATE INDEX IF NOT EXISTS map_event_positions_by_region ON map_event_positions(region,event);

CREATE TABLE IF NOT EXISTS native_console_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    owner INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    category TEXT NOT NULL,
    kind TEXT NOT NULL,
    amount INTEGER,
    x INTEGER,
    y INTEGER,
    label TEXT,
    sp INTEGER,
    version TEXT,
    python_version TEXT
);
CREATE INDEX IF NOT EXISTS console_log_by_character ON native_console_log(character, id DESC);
CREATE INDEX IF NOT EXISTS console_log_by_time ON native_console_log(at);
CREATE INDEX IF NOT EXISTS summary_drop_events ON character_events(character,at)
    WHERE kind IN ('drop','rare_drop','item_pickup');
CREATE TABLE IF NOT EXISTS character_last_return (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    owner INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    reason TEXT NOT NULL,
    detail TEXT
);
CREATE TABLE IF NOT EXISTS native_console_batches (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    batch_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY(character,batch_id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS console_batches_by_time ON native_console_batches(at);

CREATE TABLE IF NOT EXISTS console_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    settings TEXT NOT NULL CHECK(json_type(settings)='object')
);

CREATE TABLE IF NOT EXISTS chat_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    categories TEXT NOT NULL CHECK(json_type(categories)='array')
);

CREATE TABLE IF NOT EXISTS chat_pairings (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    revision INTEGER NOT NULL,
    key_id TEXT,
    binding TEXT UNIQUE,
    CHECK((key_id IS NULL)=(binding IS NULL))
);

CREATE TABLE IF NOT EXISTS chat_messages (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    character INTEGER NOT NULL REFERENCES chat_pairings(character) ON DELETE CASCADE,
    id TEXT NOT NULL,
    at INTEGER NOT NULL,
    received INTEGER NOT NULL,
    nonce BLOB NOT NULL CHECK(length(nonce)=12),
    ciphertext BLOB NOT NULL CHECK(length(ciphertext) BETWEEN 17 AND 3072),
    UNIQUE(character,id),
    UNIQUE(character,nonce)
);
CREATE INDEX IF NOT EXISTS chat_messages_by_character ON chat_messages(character,sequence DESC);
CREATE INDEX IF NOT EXISTS chat_messages_by_receipt ON chat_messages(received);

CREATE TABLE IF NOT EXISTS chat_publishers (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    report_at INTEGER NOT NULL,
    game_session TEXT NOT NULL,
    binding TEXT NOT NULL,
    channels TEXT NOT NULL CHECK(json_valid(channels))
);

CREATE TABLE IF NOT EXISTS chat_outbox (
    id TEXT PRIMARY KEY,
    character INTEGER NOT NULL REFERENCES chat_pairings(character) ON DELETE CASCADE,
    binding TEXT NOT NULL,
    game_session TEXT NOT NULL,
    browser_session TEXT REFERENCES web_sessions(digest) ON DELETE SET NULL,
    nonce BLOB NOT NULL CHECK(length(nonce)=12),
    digest TEXT NOT NULL,
    ciphertext BLOB CHECK(length(ciphertext) BETWEEN 17 AND 1024),
    status TEXT NOT NULL CHECK(status IN ('queued','dispatched','sent','failed','cancelled')),
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    finished INTEGER,
    UNIQUE(character,binding,nonce)
);
CREATE INDEX IF NOT EXISTS chat_outbox_by_character ON chat_outbox(character,created DESC,id DESC);
CREATE INDEX IF NOT EXISTS chat_outbox_by_created ON chat_outbox(created);

CREATE TABLE IF NOT EXISTS chat_dispatch (
    message TEXT PRIMARY KEY REFERENCES chat_outbox(id) ON DELETE CASCADE,
    channels TEXT NOT NULL CHECK(json_valid(channels)),
    authorized INTEGER NOT NULL DEFAULT 0 CHECK(authorized IN (0,1))
);

CREATE TRIGGER IF NOT EXISTS cancel_outbox_on_browser_revocation
AFTER UPDATE OF browser_session ON chat_outbox
WHEN NEW.browser_session IS NULL AND OLD.browser_session IS NOT NULL AND NEW.status='queued'
BEGIN
    UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=unixepoch() WHERE id=NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS cancel_claimed_chat_on_browser_revocation
AFTER UPDATE OF browser_session ON chat_outbox
WHEN NEW.browser_session IS NULL AND OLD.browser_session IS NOT NULL AND NEW.status='dispatched'
    AND EXISTS (SELECT 1 FROM chat_dispatch WHERE message=NEW.id AND authorized=0)
BEGIN
    UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=unixepoch() WHERE id=NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS clear_outbox_on_chat_pairing_change
AFTER UPDATE OF binding ON chat_pairings WHEN OLD.binding IS NOT NEW.binding
BEGIN
    DELETE FROM chat_publishers WHERE character=NEW.character;
    UPDATE chat_outbox SET status='cancelled', ciphertext=NULL, finished=unixepoch()
        WHERE character=NEW.character AND status='queued';
    UPDATE chat_outbox SET ciphertext=NULL WHERE character=NEW.character AND ciphertext IS NOT NULL;
END;

CREATE TRIGGER IF NOT EXISTS invalidate_chat_on_character_change
AFTER UPDATE OF owner_id,installation_id,account_id ON sroster_character
WHEN OLD.owner_id IS NOT NEW.owner_id OR OLD.installation_id IS NOT NEW.installation_id
  OR OLD.account_id IS NOT NEW.account_id
BEGIN
    DELETE FROM chat_messages WHERE character=NEW.id;
    UPDATE chat_pairings SET key_id=NULL,binding=NULL,revision=revision+1
        WHERE character=NEW.id AND key_id IS NOT NULL;
END;

CREATE TRIGGER IF NOT EXISTS invalidate_chat_on_installation_revocation
AFTER UPDATE OF revoked_at ON sroster_installation
WHEN OLD.revoked_at IS NULL AND NEW.revoked_at IS NOT NULL
BEGIN
    DELETE FROM chat_messages WHERE character IN (
        SELECT character FROM chat_pairings WHERE installation=NEW.id);
    UPDATE chat_pairings SET key_id=NULL,binding=NULL,revision=revision+1
        WHERE installation=NEW.id AND key_id IS NOT NULL;
END;

CREATE TABLE IF NOT EXISTS map_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    layers TEXT NOT NULL CHECK(json_valid(layers))
);

CREATE TABLE IF NOT EXISTS map_radar_demands (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    actor INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    focus INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    group_id TEXT,
    requested INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    claimed_at INTEGER,
    claimed_report_at INTEGER,
    claimed_installation INTEGER REFERENCES sroster_installation(id) ON DELETE CASCADE,
    claimed_account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS map_radar_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    report_at INTEGER NOT NULL,
    claim INTEGER NOT NULL,
    at INTEGER NOT NULL,
    layers TEXT NOT NULL CHECK(json_valid(layers)),
    observer_region INTEGER CHECK(observer_region BETWEEN 1 AND 65535),
    observer_z REAL CHECK(observer_z BETWEEN -1000000 AND 1000000),
    location_epoch INTEGER CHECK(location_epoch BETWEEN 0 AND 4294967295)
);

CREATE TABLE IF NOT EXISTS monster_area_sightings (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    model INTEGER NOT NULL,
    name TEXT NOT NULL,
    level INTEGER NOT NULL,
    region INTEGER NOT NULL,
    cell_x INTEGER NOT NULL,
    cell_y INTEGER NOT NULL,
    x REAL NOT NULL,
    y REAL NOT NULL,
    z REAL,
    zone TEXT,
    seen_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS monster_area_sightings_cell_height
    ON monster_area_sightings(character,model,region,cell_x,cell_y,
        CASE WHEN region>=32768 THEN coalesce(z,-1000001) ELSE -1000001 END);
CREATE INDEX IF NOT EXISTS monster_area_sightings_level ON monster_area_sightings(character,level,model);
CREATE INDEX IF NOT EXISTS monster_area_sightings_time ON monster_area_sightings(seen_at);
CREATE INDEX IF NOT EXISTS monster_area_sightings_recent ON monster_area_sightings(character,seen_at DESC);

CREATE TRIGGER IF NOT EXISTS reset_monster_area_scope AFTER UPDATE OF account_id,installation_id,owner_id,server ON sroster_character
WHEN OLD.account_id IS NOT NEW.account_id OR OLD.installation_id!=NEW.installation_id
    OR OLD.owner_id!=NEW.owner_id OR OLD.server!=NEW.server
BEGIN
    DELETE FROM monster_area_sightings WHERE character=NEW.id;
END;

CREATE TABLE IF NOT EXISTS schedules (
    id TEXT PRIMARY KEY,
    actor INTEGER NOT NULL REFERENCES sroster_player(id),
    character INTEGER REFERENCES sroster_character(id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK(action IN ('start_bot','stop_bot','return_to_town','disconnect')),
    minute INTEGER NOT NULL CHECK(minute BETWEEN 0 AND 1439),
    weekdays INTEGER NOT NULL CHECK(weekdays BETWEEN 1 AND 127),
    timezone TEXT NOT NULL,
    enabled INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    next_at INTEGER NOT NULL,
    last_at INTEGER,
    last_count INTEGER
);
CREATE INDEX IF NOT EXISTS due_schedules ON schedules(next_at) WHERE enabled=1;
CREATE INDEX IF NOT EXISTS schedules_by_actor ON schedules(actor);
CREATE INDEX IF NOT EXISTS schedules_by_character ON schedules(character) WHERE character IS NOT NULL;
CREATE TABLE IF NOT EXISTS schedule_accounts (
    schedule TEXT PRIMARY KEY REFERENCES schedules(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id)
);
CREATE TABLE IF NOT EXISTS schedule_commands (
    schedule TEXT NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    command TEXT PRIMARY KEY REFERENCES gameplay_commands(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS commands_by_schedule ON schedule_commands(schedule);

CREATE TABLE IF NOT EXISTS admission_preferences (
    owner INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    ask_first INTEGER NOT NULL CHECK (ask_first IN (0,1))
);
CREATE TABLE IF NOT EXISTS player_nicknames (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    nickname TEXT NOT NULL CHECK(length(nickname) BETWEEN 2 AND 24)
);
CREATE TABLE IF NOT EXISTS character_admissions (
    id TEXT PRIMARY KEY,
    owner INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    server TEXT NOT NULL,
    name TEXT NOT NULL,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    game_account INTEGER,
    state TEXT NOT NULL CHECK (state IN ('pending','approved','ignored','reconsidered','admitted')),
    first_seen INTEGER NOT NULL,
    admitted_at INTEGER,
    report_after INTEGER,
    deleted_game_session TEXT,
    UNIQUE(owner,server,name)
);

CREATE TABLE IF NOT EXISTS stream_overlays (
    owner INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    settings TEXT NOT NULL CHECK(json_valid(settings)),
    panel_digest TEXT UNIQUE,
    drops_digest TEXT UNIQUE,
    session_at INTEGER NOT NULL,
    session_event INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS overlay_session_reports (
    owner INTEGER NOT NULL REFERENCES stream_overlays(owner) ON DELETE CASCADE,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    report_at INTEGER NOT NULL,
    PRIMARY KEY(owner, character)
);

CREATE TABLE IF NOT EXISTS installation_rotations (
    installation INTEGER PRIMARY KEY REFERENCES sroster_installation(id) ON DELETE CASCADE,
    pending_digest TEXT UNIQUE,
    expires INTEGER NOT NULL,
    completed INTEGER
);

CREATE TABLE IF NOT EXISTS character_level_times (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    elapsed INTEGER NOT NULL CHECK(elapsed>0)
);

CREATE TABLE IF NOT EXISTS pending_character_levels (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    event INTEGER NOT NULL REFERENCES character_events(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS pending_job_progress (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    session TEXT NOT NULL,
    report_at INTEGER NOT NULL,
    at INTEGER NOT NULL CHECK(at>report_at),
    sequence INTEGER NOT NULL CHECK(sequence>0),
    job_type TEXT,
    level INTEGER CHECK(level BETWEEN 1 AND 255)
);

CREATE TABLE IF NOT EXISTS progress_intervals (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    since INTEGER,
    from_level INTEGER,
    level INTEGER NOT NULL,
    xp_gain REAL,
    levels_gain REAL,
    sp_change REAL,
    gold_change INTEGER,
    kills INTEGER,
    bot_seconds INTEGER,
    job_xp_gain INTEGER,
    job_levels_gain REAL,
    botting_spans TEXT CHECK(botting_spans IS NULL OR json_valid(botting_spans)),
    PRIMARY KEY(character, at)
);

CREATE TABLE IF NOT EXISTS roster_organization (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    organization TEXT NOT NULL CHECK(json_valid(organization))
);

CREATE TABLE IF NOT EXISTS roster_summary_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    settings TEXT NOT NULL CHECK(json_type(settings)='object')
);

CREATE TABLE IF NOT EXISTS roster_columns (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    visible TEXT NOT NULL CHECK(json_valid(visible)),
    widths TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(widths))
);

CREATE TABLE IF NOT EXISTS gold_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    aggregation TEXT NOT NULL CHECK(aggregation IN ('summed','by_group')),
    excluded TEXT NOT NULL CHECK(json_valid(excluded)),
    components TEXT NOT NULL DEFAULT '{"picked_up":true,"other":true}' CHECK(json_valid(components))
);

CREATE TABLE IF NOT EXISTS appearance_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    character_page TEXT NOT NULL CHECK(character_page IN ('full','simple')),
    icon_style TEXT NOT NULL DEFAULT 'standard' CHECK(icon_style IN ('standard','soft_color','color_badge')),
    theme TEXT NOT NULL DEFAULT 'system' CHECK(theme IN ('light','dark','system')),
    locale TEXT CHECK(locale IN ('en','tr','de','es','pt-BR')),
    alchemy_show_all_items INTEGER NOT NULL DEFAULT 0 CHECK(alchemy_show_all_items IN (0,1))
);

CREATE TABLE IF NOT EXISTS expiry_warning_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK(revision > 0),
    days INTEGER NOT NULL CHECK(days IN (1,3,7)),
    style TEXT NOT NULL CHECK(style IN ('color','pulsing'))
);

CREATE TABLE IF NOT EXISTS roster_next_steps_dismissals (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    dismissed_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS overview_layouts (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    settings TEXT NOT NULL CHECK(json_valid(settings))
);

CREATE TABLE IF NOT EXISTS social_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    session TEXT NOT NULL,
    guild TEXT,
    at INTEGER,
    received INTEGER,
    observations TEXT CHECK(observations IS NULL OR json_valid(observations)),
    game_disconnected_at INTEGER CHECK(game_disconnected_at>0)
);

CREATE TABLE IF NOT EXISTS activity_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    observations TEXT NOT NULL CHECK(json_valid(observations))
);

CREATE TABLE IF NOT EXISTS quest_rule_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    revision TEXT NOT NULL,
    rules TEXT NOT NULL CHECK(json_type(rules)='array'),
    script_catalog TEXT CHECK(script_catalog IS NULL OR json_type(script_catalog)='object')
);

CREATE TABLE IF NOT EXISTS quest_catalog_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    revision TEXT NOT NULL,
    quests TEXT NOT NULL CHECK(json_type(quests)='array')
);

CREATE TABLE IF NOT EXISTS pick_rule_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    revision TEXT NOT NULL,
    rules TEXT NOT NULL CHECK(json_type(rules)='array'),
    source TEXT NOT NULL DEFAULT 'personal' CHECK(source IN ('personal','locale_shared'))
);

CREATE TABLE IF NOT EXISTS pick_rule_pickups (
    character INTEGER NOT NULL REFERENCES pick_rule_frames(character) ON DELETE CASCADE,
    model INTEGER NOT NULL,
    enabled INTEGER CHECK(enabled IS NULL OR enabled=1),
    PRIMARY KEY(character,model)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS pick_rule_sound_catalogs (
    character INTEGER PRIMARY KEY REFERENCES pick_rule_frames(character) ON DELETE CASCADE,
    profile TEXT NOT NULL,
    choices TEXT NOT NULL CHECK(json_valid(choices))
);

CREATE TABLE IF NOT EXISTS town_buy_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    revision TEXT NOT NULL,
    items TEXT NOT NULL CHECK(json_type(items)='array')
);

CREATE TABLE IF NOT EXISTS alchemy_attempts (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    slot INTEGER NOT NULL CHECK(slot BETWEEN 13 AND 255),
    success INTEGER NOT NULL CHECK(success IN (0,1)),
    model INTEGER CHECK(model BETWEEN 1 AND 4294967295),
    stone TEXT CHECK(json_type(stone)='object')
);

CREATE TABLE IF NOT EXISTS alert_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    in_app INTEGER NOT NULL,
    shared INTEGER NOT NULL,
    kinds TEXT NOT NULL CHECK(json_valid(kinds)),
    no_progress_minutes INTEGER NOT NULL DEFAULT 15 CHECK(no_progress_minutes IN (1,5,10,15,20,30,60)),
    watch_terms TEXT NOT NULL DEFAULT '[]' CHECK(json_type(watch_terms)='array'),
    watch_term_labels TEXT CHECK(json_type(watch_term_labels)='array')
);

CREATE TABLE IF NOT EXISTS alert_group_mutes (
    player INTEGER NOT NULL REFERENCES roster_organization(player) ON DELETE CASCADE,
    group_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    PRIMARY KEY(player,group_id,kind)
);
CREATE VIEW IF NOT EXISTS muted_group_alerts AS
    SELECT m.player,m.kind,c.value AS character FROM alert_group_mutes m
    JOIN roster_organization o ON o.player=m.player
    JOIN json_each(o.organization,'$.groups') g ON g.value->>'id'=m.group_id
    JOIN json_each(g.value,'$.members') c ON c.type='integer';

CREATE TABLE IF NOT EXISTS alert_no_progress_episodes (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    session TEXT NOT NULL,
    started INTEGER NOT NULL,
    received INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS alert_no_progress_notices (
    character INTEGER NOT NULL REFERENCES alert_no_progress_episodes(character) ON DELETE CASCADE,
    recipient INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    event INTEGER NOT NULL REFERENCES character_events(id) ON DELETE CASCADE,
    PRIMARY KEY(character,recipient)
);
CREATE INDEX IF NOT EXISTS no_progress_notice_event ON alert_no_progress_notices(event,recipient);

CREATE TABLE IF NOT EXISTS alert_quiet_hours (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
    timezone TEXT NOT NULL,
    starts INTEGER NOT NULL CHECK(starts BETWEEN 0 AND 1439),
    ends INTEGER NOT NULL CHECK(ends BETWEEN 0 AND 1439),
    exceptions TEXT NOT NULL CHECK(json_valid(exceptions)),
    CHECK(enabled=0 OR starts!=ends)
);

CREATE TABLE IF NOT EXISTS gameplay_alerts (
    id INTEGER PRIMARY KEY,
    recipient INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    event INTEGER REFERENCES character_events(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    at INTEGER NOT NULL,
    read_at INTEGER,
    UNIQUE(recipient,event,kind)
);
CREATE INDEX IF NOT EXISTS alerts_by_recipient ON gameplay_alerts(recipient,at DESC,id DESC);

CREATE TABLE IF NOT EXISTS alert_disconnect_events (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    batch INTEGER NOT NULL,
    opened INTEGER NOT NULL,
    anchor_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS alert_disconnects_by_opened ON alert_disconnect_events(opened);
CREATE INDEX IF NOT EXISTS alert_disconnects_by_batch ON alert_disconnect_events(batch);

CREATE TABLE IF NOT EXISTS discord_alert_settings (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
    webhook BLOB,
    paused_until INTEGER NOT NULL DEFAULT 0,
    CHECK(enabled=0 OR webhook IS NOT NULL)
);

CREATE TABLE IF NOT EXISTS discord_alert_deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    recipient INTEGER NOT NULL REFERENCES discord_alert_settings(player) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    event INTEGER REFERENCES character_events(id) ON DELETE CASCADE,
    note TEXT,
    reminder TEXT,
    kind TEXT NOT NULL,
    occurred_at INTEGER NOT NULL,
    created INTEGER NOT NULL,
    due INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued'
        CHECK(state IN ('queued','sending','sent','muted','cancelled','failed','expired','unconfirmed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    attempted_at INTEGER,
    retry_cancelled INTEGER NOT NULL DEFAULT 0 CHECK(retry_cancelled IN (0,1)),
    FOREIGN KEY(note,reminder) REFERENCES note_reminders(note,id) ON DELETE CASCADE,
    CHECK((kind='test' AND event IS NULL AND note IS NULL AND reminder IS NULL)
        OR (kind='reminder' AND event IS NULL AND note IS NOT NULL AND reminder IS NOT NULL)
        OR (kind NOT IN ('test','reminder') AND event IS NOT NULL AND note IS NULL AND reminder IS NULL)),
    UNIQUE(recipient,revision,event,kind),
    UNIQUE(recipient,revision,note,reminder,occurred_at)
);
CREATE INDEX IF NOT EXISTS discord_deliveries_due ON discord_alert_deliveries(due,id) WHERE state='queued';
CREATE INDEX IF NOT EXISTS discord_deliveries_recipient ON discord_alert_deliveries(recipient,created DESC,id DESC);

CREATE TRIGGER IF NOT EXISTS enqueue_discord_reminder AFTER UPDATE OF fired ON note_reminders
WHEN OLD.fired IS NULL AND NEW.fired IS NOT NULL
BEGIN
    INSERT INTO discord_alert_deliveries(recipient,revision,note,reminder,kind,occurred_at,created,due)
        SELECT n.owner,d.revision,NEW.note,NEW.id,'reminder',NEW.fired,NEW.fired,NEW.fired
        FROM notes n JOIN discord_alert_settings d ON d.player=n.owner
        WHERE n.id=NEW.note AND d.enabled=1
        ON CONFLICT DO NOTHING;
END;

CREATE TABLE IF NOT EXISTS push_devices (
    id TEXT PRIMARY KEY,
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    endpoint_digest TEXT NOT NULL UNIQUE,
    browser_digest TEXT NOT NULL UNIQUE,
    session TEXT NOT NULL,
    subscription BLOB NOT NULL,
    vapid_public TEXT NOT NULL,
    name TEXT NOT NULL,
    created INTEGER NOT NULL,
    expires INTEGER,
    paused_until INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS push_devices_by_player ON push_devices(player);
CREATE INDEX IF NOT EXISTS push_devices_by_session ON push_devices(session);

CREATE TABLE IF NOT EXISTS push_alert_deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device TEXT NOT NULL REFERENCES push_devices(id) ON DELETE CASCADE,
    event INTEGER REFERENCES character_events(id) ON DELETE CASCADE,
    note TEXT,
    reminder TEXT,
    kind TEXT NOT NULL,
    occurred_at INTEGER NOT NULL,
    created INTEGER NOT NULL,
    due INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued'
        CHECK(state IN ('queued','sending','sent','muted','cancelled','failed','expired','unconfirmed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    attempted_at INTEGER,
    retry_cancelled INTEGER NOT NULL DEFAULT 0 CHECK(retry_cancelled IN (0,1)),
    FOREIGN KEY(note,reminder) REFERENCES note_reminders(note,id) ON DELETE CASCADE,
    CHECK((kind='test' AND event IS NULL AND note IS NULL AND reminder IS NULL)
        OR (kind='reminder' AND event IS NULL AND note IS NOT NULL AND reminder IS NOT NULL)
        OR (kind NOT IN ('test','reminder') AND event IS NOT NULL AND note IS NULL AND reminder IS NULL)),
    UNIQUE(device,event,kind),
    UNIQUE(device,note,reminder,occurred_at)
);
CREATE INDEX IF NOT EXISTS push_deliveries_due ON push_alert_deliveries(due,id) WHERE state='queued';
CREATE INDEX IF NOT EXISTS push_deliveries_device ON push_alert_deliveries(device,created DESC,id DESC);

CREATE TRIGGER IF NOT EXISTS enqueue_push_reminder AFTER UPDATE OF fired ON note_reminders
WHEN OLD.fired IS NULL AND NEW.fired IS NOT NULL
BEGIN
    INSERT INTO push_alert_deliveries(device,note,reminder,kind,occurred_at,created,due)
        SELECT d.id,NEW.note,NEW.id,'reminder',NEW.fired,NEW.fired,NEW.fired
        FROM notes n JOIN push_devices d ON d.player=n.owner
        WHERE n.id=NEW.note AND (d.expires IS NULL OR d.expires>NEW.fired)
        ON CONFLICT DO NOTHING;
END;

CREATE TABLE IF NOT EXISTS telegram_alert_settings (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL DEFAULT 0,
    bot_id INTEGER,
    destination_key BLOB UNIQUE,
    destination BLOB,
    kinds TEXT NOT NULL DEFAULT '[]' CHECK(json_type(kinds)='array'),
    CHECK((bot_id IS NULL AND destination_key IS NULL AND destination IS NULL)
        OR (bot_id IS NOT NULL AND bot_id>0 AND destination_key IS NOT NULL AND destination IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS telegram_link_codes (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    session TEXT NOT NULL REFERENCES web_sessions(digest) ON DELETE CASCADE,
    digest TEXT NOT NULL UNIQUE,
    bot_id INTEGER NOT NULL,
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS telegram_links_expiring ON telegram_link_codes(expires);
CREATE INDEX IF NOT EXISTS telegram_links_by_session ON telegram_link_codes(session);

CREATE TABLE IF NOT EXISTS telegram_alert_deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    recipient INTEGER NOT NULL REFERENCES telegram_alert_settings(player) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    event INTEGER REFERENCES character_events(id) ON DELETE CASCADE,
    note TEXT,
    reminder TEXT,
    kind TEXT NOT NULL,
    occurred_at INTEGER NOT NULL,
    created INTEGER NOT NULL,
    due INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued'
        CHECK(state IN ('queued','sending','sent','muted','cancelled','failed','expired','unconfirmed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    attempted_at INTEGER,
    retry_cancelled INTEGER NOT NULL DEFAULT 0 CHECK(retry_cancelled IN (0,1)),
    FOREIGN KEY(note,reminder) REFERENCES note_reminders(note,id) ON DELETE CASCADE,
    CHECK((kind='test' AND event IS NULL AND note IS NULL AND reminder IS NULL)
        OR (kind='reminder' AND event IS NULL AND note IS NOT NULL AND reminder IS NOT NULL)
        OR (kind NOT IN ('test','reminder') AND event IS NOT NULL AND note IS NULL AND reminder IS NULL)),
    UNIQUE(recipient,revision,event,kind),
    UNIQUE(recipient,revision,note,reminder,occurred_at)
);
CREATE INDEX IF NOT EXISTS telegram_deliveries_due ON telegram_alert_deliveries(due,id) WHERE state='queued';
CREATE INDEX IF NOT EXISTS telegram_deliveries_recipient ON telegram_alert_deliveries(recipient,created DESC,id DESC);

CREATE TRIGGER IF NOT EXISTS enqueue_telegram_reminder AFTER UPDATE OF fired ON note_reminders
WHEN OLD.fired IS NULL AND NEW.fired IS NOT NULL
BEGIN
    INSERT INTO telegram_alert_deliveries(recipient,revision,note,reminder,kind,occurred_at,created,due)
        SELECT n.owner,t.revision,NEW.note,NEW.id,'reminder',NEW.fired,NEW.fired,NEW.fired
        FROM notes n JOIN telegram_alert_settings t ON t.player=n.owner
        WHERE n.id=NEW.note AND t.destination IS NOT NULL
            AND EXISTS(SELECT 1 FROM json_each(t.kinds) WHERE value='reminder')
        ON CONFLICT DO NOTHING;
END;

CREATE TABLE IF NOT EXISTS alert_presence (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    due INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS alert_presence_by_due ON alert_presence(due);

CREATE TABLE IF NOT EXISTS protection_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS attack_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS lure_script_frames (
    character INTEGER PRIMARY KEY REFERENCES attack_frames(character) ON DELETE CASCADE,
    assigned INTEGER NOT NULL CHECK(assigned IN (0,1)),
    revision TEXT,
    choices TEXT CHECK(choices IS NULL OR json_valid(choices))
);

CREATE TABLE IF NOT EXISTS town_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS party_settings_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS training_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT,
    areas TEXT CHECK(areas IS NULL OR json_valid(areas)),
    area_revision TEXT,
    conditions TEXT CHECK(conditions IS NULL OR json_type(conditions)='array'),
    condition_revision TEXT,
    standalone TEXT CHECK(standalone IS NULL OR json_type(standalone)='object'),
    flowers TEXT CHECK(flowers IS NULL OR json_type(flowers)='object'),
    flower_revision TEXT
);

CREATE TABLE IF NOT EXISTS training_script_catalogs (
    character INTEGER PRIMARY KEY REFERENCES training_frames(character) ON DELETE CASCADE,
    choices TEXT NOT NULL CHECK(json_type(choices)='array'),
    saved_area_choices TEXT CHECK(saved_area_choices IS NULL OR json_type(saved_area_choices)='array')
);

CREATE TABLE IF NOT EXISTS trace_settings_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS auto_configure_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS bot_notification_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS pet_settings_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS quest_option_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS trade_option_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS trade_item_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    revision TEXT NOT NULL,
    items TEXT NOT NULL CHECK(json_type(items)='array')
);

CREATE TABLE IF NOT EXISTS stall_option_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS stall_rule_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    revision TEXT NOT NULL,
    rules TEXT NOT NULL CHECK(json_type(rules)='array')
);

CREATE TABLE IF NOT EXISTS exchange_settings_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS academy_settings_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS guild_settings_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS pick_filter_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    profile TEXT NOT NULL,
    at INTEGER NOT NULL,
    settings TEXT CHECK(settings IS NULL OR json_valid(settings)),
    revision TEXT
);

CREATE TABLE IF NOT EXISTS overlay_preview_samples (
    owner INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('characters','rare_drop','blue_drop')),
    started INTEGER NOT NULL,
    PRIMARY KEY(owner,kind)
);

CREATE TABLE IF NOT EXISTS dashboard_pins (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    encoded TEXT NOT NULL,
    failures INTEGER NOT NULL DEFAULT 0,
    next_try INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS dashboard_unlocks (
    session TEXT PRIMARY KEY REFERENCES web_sessions(digest) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS friend_grant_expirations (
    grant_id INTEGER PRIMARY KEY REFERENCES sroster_friendgrant(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
CREATE VIEW IF NOT EXISTS active_friend_grants AS
    SELECT g.* FROM sroster_friendgrant g
    LEFT JOIN friend_grant_expirations e ON e.grant_id=g.id
    WHERE e.expires_at IS NULL OR e.expires_at>unixepoch();

CREATE VIEW IF NOT EXISTS active_character_grants AS
    SELECT g.id AS grant_id,g.grantee_id,g.access,g.character_id FROM active_friend_grants g
    WHERE g.character_id IS NOT NULL
    UNION ALL
    SELECT g.id,g.grantee_id,g.access,c.id FROM active_friend_grants g
    JOIN sroster_gameaccount a ON a.id=g.account_id
    JOIN sroster_character c ON c.account_id=a.id AND c.owner_id=a.owner_id
    UNION ALL
    SELECT g.id,g.grantee_id,g.access,c.id FROM active_friend_grants g
    JOIN sroster_gameaccount a ON a.owner_id=g.all_accounts_owner
    JOIN sroster_character c ON c.account_id=a.id AND c.owner_id=a.owner_id;

CREATE TABLE IF NOT EXISTS native_route_requests (
    id TEXT PRIMARY KEY,
    actor INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    destination TEXT NOT NULL CHECK (json_valid(destination)),
    mode TEXT NOT NULL CHECK (mode IN ('walking','allow_teleports','job_ferries')),
    status TEXT NOT NULL CHECK (status IN ('queued','running','ready','no_path','unavailable','cancelled')),
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    dispatched INTEGER,
    script TEXT,
    teleport_fares TEXT CHECK(teleport_fares IS NULL OR json_type(teleport_fares)='array'),
    itinerary TEXT CHECK(itinerary IS NULL OR json_type(itinerary)='object'),
    walk_on_preview TEXT CHECK(walk_on_preview IS NULL OR (script IS NULL AND json_type(walk_on_preview)='object')),
    walk_on_steps TEXT CHECK(walk_on_steps IS NULL OR (script IS NOT NULL AND json_type(walk_on_steps)='array'))
);
CREATE INDEX IF NOT EXISTS native_routes_by_target ON native_route_requests(character,created);
CREATE INDEX IF NOT EXISTS native_routes_by_expiry ON native_route_requests(expires);
CREATE INDEX IF NOT EXISTS native_routes_job_queue ON native_route_requests(created,id)
    WHERE mode='job_ferries' AND status='queued';

CREATE TABLE IF NOT EXISTS gold_samples (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    balance INTEGER NOT NULL CHECK(balance >= 0),
    PRIMARY KEY(character, at)
);
CREATE UNIQUE INDEX IF NOT EXISTS gold_sample_bucket ON gold_samples(character,ifnull(account,0),at/300);
CREATE INDEX IF NOT EXISTS gold_samples_by_time ON gold_samples(at);

CREATE TABLE IF NOT EXISTS game_ping_samples (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    ms INTEGER NOT NULL CHECK(ms BETWEEN 0 AND 1000),
    source TEXT NOT NULL CHECK(source='game_host_icmp'),
    PRIMARY KEY(character,at)
);
CREATE INDEX IF NOT EXISTS game_ping_samples_by_time ON game_ping_samples(at);

CREATE INDEX IF NOT EXISTS gold_deposits_by_character ON character_events(character,account,at)
    WHERE kind='storage_deposit';
CREATE INDEX IF NOT EXISTS gold_exchanges_by_character ON character_events(character,account,at)
    WHERE kind='exchange_gold';

CREATE TABLE IF NOT EXISTS gold_pickups (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    amount INTEGER NOT NULL CHECK(amount BETWEEN 1 AND 10000000000000000),
    balance INTEGER NOT NULL CHECK(balance >= 0),
    PRIMARY KEY(character, at)
);
CREATE INDEX IF NOT EXISTS gold_pickups_by_time ON gold_pickups(at);

CREATE TABLE IF NOT EXISTS gold_stall_credits (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    from_at INTEGER NOT NULL,
    opening INTEGER NOT NULL CHECK(opening >= 0),
    at INTEGER NOT NULL CHECK(at-from_at BETWEEN 1 AND 90),
    balance INTEGER NOT NULL CHECK(balance >= 0),
    amount TEXT NOT NULL CHECK(length(amount) BETWEEN 1 AND 22 AND amount NOT GLOB '*[^0-9]*'),
    PRIMARY KEY(character,at)
);
CREATE INDEX IF NOT EXISTS gold_stall_credits_by_time ON gold_stall_credits(at);

CREATE TABLE IF NOT EXISTS gold_stall_windows (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    session TEXT NOT NULL,
    from_at INTEGER NOT NULL,
    opening INTEGER NOT NULL CHECK(opening >= 0),
    at INTEGER NOT NULL CHECK(at-from_at BETWEEN 1 AND 90),
    balance INTEGER NOT NULL CHECK(balance >= 0),
    attached_valid INTEGER NOT NULL CHECK(attached_valid IN (0,1)),
    town_residual TEXT,
    PRIMARY KEY(character,at)
);
CREATE INDEX IF NOT EXISTS gold_stall_windows_by_time ON gold_stall_windows(at);

CREATE TABLE IF NOT EXISTS gold_storage_windows (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    session TEXT NOT NULL,
    from_at INTEGER NOT NULL,
    opening INTEGER NOT NULL CHECK(opening >= 0),
    at INTEGER NOT NULL CHECK(at-from_at BETWEEN 1 AND 90),
    balance INTEGER NOT NULL CHECK(balance >= 0),
    bank_change INTEGER,
    same_guild INTEGER NOT NULL CHECK(same_guild IN (0,1)),
    PRIMARY KEY(character,at)
);
CREATE INDEX IF NOT EXISTS gold_storage_windows_by_time ON gold_storage_windows(at);

CREATE TABLE IF NOT EXISTS gold_pending_personal_transfers (
    character INTEGER NOT NULL,
    window_at INTEGER NOT NULL,
    event_key TEXT NOT NULL,
    signed_gold INTEGER NOT NULL CHECK(signed_gold BETWEEN -9007199254740991 AND 9007199254740991 AND signed_gold!=0),
    PRIMARY KEY(character,event_key),
    FOREIGN KEY(character,window_at) REFERENCES gold_storage_windows(character,at) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS gold_pending_personal_transfers_by_window ON gold_pending_personal_transfers(character,window_at);

CREATE TABLE IF NOT EXISTS gold_wallet_observations (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    balance INTEGER NOT NULL CHECK(balance >= 0),
    PRIMARY KEY(character,at)
);
CREATE INDEX IF NOT EXISTS gold_wallet_observations_by_time ON gold_wallet_observations(at);

CREATE TABLE IF NOT EXISTS gold_merchant_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    tag TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS gold_town_estimates (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    change INTEGER NOT NULL,
    balance INTEGER NOT NULL CHECK(balance >= 0),
    from_at INTEGER CHECK(from_at IS NULL OR at-from_at BETWEEN 1 AND 90),
    PRIMARY KEY(character, at)
);
CREATE INDEX IF NOT EXISTS gold_town_estimates_by_time ON gold_town_estimates(at);

CREATE TABLE IF NOT EXISTS command_accounts (
    command TEXT PRIMARY KEY REFERENCES gameplay_commands(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    game_session TEXT
);
CREATE TRIGGER IF NOT EXISTS capture_command_account AFTER INSERT ON gameplay_commands
BEGIN
    INSERT INTO command_accounts(command,account,game_session)
    SELECT NEW.id,c.account_id,f.session FROM sroster_character c
    LEFT JOIN social_frames f ON f.character=c.id AND f.installation=NEW.installation
        AND f.account IS c.account_id AND f.game_disconnected_at IS NULL
    WHERE c.id=NEW.target;
END;

CREATE TABLE IF NOT EXISTS dashboard_layouts (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    settings TEXT NOT NULL CHECK(json_valid(settings))
);

CREATE TABLE IF NOT EXISTS layout_gallery (
    id TEXT PRIMARY KEY,
    owner INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    surface TEXT NOT NULL CHECK(surface IN ('overview','roster')),
    device TEXT NOT NULL CHECK(device IN ('computer','phone')),
    source TEXT NOT NULL,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    visibility TEXT NOT NULL CHECK(visibility IN ('public','link')),
    board TEXT NOT NULL CHECK(json_valid(board)),
    revision INTEGER NOT NULL DEFAULT 1,
    created INTEGER NOT NULL,
    UNIQUE(owner,surface,device,source)
);
CREATE INDEX IF NOT EXISTS layout_gallery_browse ON layout_gallery(surface,visibility,created DESC,id);

CREATE TABLE IF NOT EXISTS layout_gallery_likes (
    publication TEXT NOT NULL REFERENCES layout_gallery(id) ON DELETE CASCADE,
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    PRIMARY KEY(publication,player)
);
CREATE INDEX IF NOT EXISTS layout_gallery_likes_by_player ON layout_gallery_likes(player);

CREATE TABLE IF NOT EXISTS layout_gallery_uses (
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    surface TEXT NOT NULL CHECK(surface IN ('overview','roster')),
    device TEXT NOT NULL CHECK(device IN ('computer','phone')),
    publication TEXT NOT NULL REFERENCES layout_gallery(id) ON DELETE CASCADE,
    PRIMARY KEY(player,surface,device)
);
CREATE INDEX IF NOT EXISTS layout_gallery_uses_by_publication ON layout_gallery_uses(publication,player);

CREATE TABLE IF NOT EXISTS history_marks (
    id TEXT PRIMARY KEY,
    author INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS history_marks_by_author ON history_marks(author,at DESC);
CREATE TABLE IF NOT EXISTS history_mark_targets (
    mark TEXT NOT NULL REFERENCES history_marks(id) ON DELETE CASCADE,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id),
    last_report INTEGER,
    PRIMARY KEY(mark,character)
);
-- Some publishers report a few seconds ahead of the server. Remember already
-- received events at the time boundary so marking never surfaces an older event.
CREATE TABLE IF NOT EXISTS history_mark_existing (
    mark TEXT NOT NULL REFERENCES history_marks(id) ON DELETE CASCADE,
    event INTEGER NOT NULL REFERENCES character_events(id) ON DELETE CASCADE,
    PRIMARY KEY(mark,event)
);

CREATE TABLE IF NOT EXISTS character_stalls (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    at INTEGER NOT NULL,
    received INTEGER NOT NULL,
    open INTEGER NOT NULL CHECK(open IN (0,1)),
    native INTEGER NOT NULL DEFAULT 0 CHECK(native IN (0,1))
);
CREATE TABLE IF NOT EXISTS stall_items (
    character INTEGER NOT NULL REFERENCES character_stalls(character) ON DELETE CASCADE,
    slot INTEGER NOT NULL,
    name TEXT NOT NULL,
    search_name TEXT NOT NULL,
    category TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    unit_gold INTEGER CHECK(unit_gold BETWEEN 0 AND 9007199254740991),
    total_gold INTEGER CHECK(total_gold >= 0),
    model INTEGER CHECK(model BETWEEN 1 AND 4294967295),
    details TEXT CHECK(details IS NULL OR json_type(details)='object'),
    PRIMARY KEY(character,slot),
    CHECK((unit_gold IS NULL) <> (total_gold IS NULL))
);
CREATE TABLE IF NOT EXISTS stall_publication (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1))
);
CREATE TABLE IF NOT EXISTS stall_native_revisions (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id),
    session TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision>0)
);
CREATE TRIGGER IF NOT EXISTS reset_stall_native_revision AFTER UPDATE OF account_id,installation_id,owner_id ON sroster_character
WHEN OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id OR OLD.owner_id != NEW.owner_id
BEGIN
    DELETE FROM stall_native_revisions WHERE character=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS reset_stall_scope AFTER UPDATE OF account_id,installation_id,owner_id ON sroster_character
WHEN OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id OR OLD.owner_id != NEW.owner_id
BEGIN
    DELETE FROM character_stalls WHERE character=NEW.id;
    UPDATE stall_publication SET enabled=0,revision=revision+1 WHERE character=NEW.id;
END;
CREATE VIEW IF NOT EXISTS public_stalls AS
SELECT c.id AS character,c.name AS seller,c.server,s.at
FROM character_stalls s JOIN sroster_character c ON c.id=s.character AND c.account_id IS s.account AND c.installation_id=s.installation
JOIN sroster_installation i ON i.id=s.installation AND i.revoked_at IS NULL
JOIN stall_publication p ON p.character=s.character AND p.enabled=1
WHERE s.open=1 AND s.received>=unixepoch()-90 AND s.at>=unixepoch()-90 AND unixepoch(c.received_at)>=unixepoch()-90;

CREATE TABLE IF NOT EXISTS consignment_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER NOT NULL REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    session TEXT NOT NULL,
    observed_at INTEGER NOT NULL CHECK(observed_at > 0),
    report_at INTEGER NOT NULL CHECK(report_at > 0),
    items TEXT NOT NULL CHECK(json_type(items)='array'),
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    has_list INTEGER NOT NULL DEFAULT 1 CHECK(has_list IN (0,1))
);

CREATE TABLE IF NOT EXISTS consignment_sales (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    model INTEGER NOT NULL CHECK(model BETWEEN 1 AND 4294967295),
    quantity INTEGER CHECK(quantity BETWEEN 1 AND 4294967295),
    listed_price TEXT CHECK(length(listed_price) BETWEEN 1 AND 20 AND listed_price NOT GLOB '*[^0-9]*')
);

CREATE TABLE IF NOT EXISTS death_recaps (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    context TEXT NOT NULL CHECK(json_type(context)='object')
);

-- Retain the last confirmed guild storage even when phBot cannot currently read it.
CREATE TABLE IF NOT EXISTS guild_store_observations (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id),
    account INTEGER REFERENCES sroster_gameaccount(id),
    guild TEXT NOT NULL,
    at INTEGER NOT NULL,
    changed_at INTEGER NOT NULL,
    contents TEXT NOT NULL CHECK(json_valid(contents))
);
CREATE TRIGGER IF NOT EXISTS reset_guild_store_scope AFTER UPDATE OF owner_id,account_id,installation_id,latest ON sroster_character
WHEN OLD.owner_id != NEW.owner_id OR OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id
     OR json_extract(OLD.latest,'$.guild') IS NOT json_extract(NEW.latest,'$.guild')
BEGIN
    DELETE FROM guild_store_observations WHERE character=NEW.id;
    DELETE FROM inventory_containers WHERE character=NEW.id AND kind='guild';
END;

CREATE TABLE IF NOT EXISTS drop_items (
    event INTEGER PRIMARY KEY REFERENCES character_events(id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    category TEXT,
    facts TEXT CHECK(facts IS NULL OR json_valid(facts))
);

CREATE TABLE IF NOT EXISTS hidden_map_layers (
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    layer TEXT NOT NULL,
    PRIMARY KEY(player,layer)
);

CREATE TABLE IF NOT EXISTS map_idle_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    minutes INTEGER NOT NULL CHECK(minutes IN (5,15,30,60))
);

CREATE TABLE IF NOT EXISTS map_event_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    visible INTEGER NOT NULL CHECK(visible IN (0,1)),
    hours INTEGER NOT NULL CHECK(hours IN (1,6,12,24)),
    deaths INTEGER NOT NULL CHECK(deaths IN (0,1)),
    rares INTEGER NOT NULL CHECK(rares IN (0,1)),
    equipment INTEGER NOT NULL CHECK(equipment IN (0,1))
);

CREATE TABLE IF NOT EXISTS saved_route_scripts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    server TEXT NOT NULL,
    name TEXT NOT NULL,
    script TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    fare_quote TEXT CHECK(fare_quote IS NULL OR json_type(fare_quote)='object'),
    UNIQUE(player,server,name)
);

CREATE TABLE IF NOT EXISTS item_picture_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    digest TEXT NOT NULL UNIQUE,
    owner INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    request_id TEXT NOT NULL,
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    item TEXT NOT NULL CHECK(json_valid(item)),
    theme TEXT NOT NULL CHECK(theme IN ('dark','light')),
    show_name INTEGER NOT NULL,
    png BLOB,
    revision INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    locale TEXT NOT NULL DEFAULT 'en' CHECK(locale IN ('en','tr','de','es','pt-BR')),
    icon_png BLOB CHECK(icon_png IS NULL OR length(icon_png) <= 65536),
    UNIQUE(owner, request_id)
);
CREATE INDEX IF NOT EXISTS picture_links_by_owner ON item_picture_links(owner,character,expires_at);
CREATE INDEX IF NOT EXISTS picture_links_by_expiry ON item_picture_links(expires_at);
CREATE TABLE IF NOT EXISTS live_inventory_frames (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('carried','equipment','job_equipment','pickup_pet','job_pouch','transport')),
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE CASCADE,
    game_session TEXT NOT NULL,
    report_at INTEGER NOT NULL,
    observed_at INTEGER,
    sequence INTEGER NOT NULL,
    at INTEGER NOT NULL,
    changed_at INTEGER NOT NULL,
    contents TEXT CHECK(contents IS NULL OR json_valid(contents)),
    job_units TEXT CHECK(job_units IS NULL OR job_units='null' OR
        (json_type(job_units)='integer' AND CAST(job_units AS INTEGER) BETWEEN 0 AND 9007199254740991)),
    PRIMARY KEY(character,kind)
);

-- A small receipt extends its original live rows without rewriting their item blobs.
CREATE TABLE IF NOT EXISTS live_inventory_leases (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    report_at INTEGER NOT NULL,
    frame_sequence INTEGER NOT NULL,
    credential_digest TEXT NOT NULL,
    parts INTEGER NOT NULL,
    sequence INTEGER NOT NULL,
    renewed_from INTEGER,
    renewed_at INTEGER,
    observed_at INTEGER NOT NULL,
    avatar_at INTEGER,
    PRIMARY KEY(character, report_at, frame_sequence)
);

CREATE TRIGGER IF NOT EXISTS reset_picture_links AFTER UPDATE OF owner_id,account_id,installation_id ON sroster_character
WHEN OLD.owner_id != NEW.owner_id OR OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id
BEGIN
    DELETE FROM item_picture_links WHERE character=NEW.id;
END;

CREATE TABLE IF NOT EXISTS combat_encounters (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    run TEXT NOT NULL,
    sequence INTEGER NOT NULL CHECK(sequence > 0),
    encounter INTEGER NOT NULL CHECK(encounter > 0),
    observation TEXT NOT NULL CHECK(json_valid(observation) AND json_type(observation)='object'),
    PRIMARY KEY(character,run,sequence),
    UNIQUE(character,run,encounter)
);
CREATE TRIGGER IF NOT EXISTS reset_combat_encounters AFTER UPDATE OF latest,owner_id,account_id,installation_id ON sroster_character
WHEN OLD.owner_id != NEW.owner_id OR OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id
    OR json_extract(OLD.latest,'$.combat_run') IS NOT json_extract(NEW.latest,'$.combat_run')
BEGIN
    DELETE FROM combat_encounters WHERE character=NEW.id;
END;

CREATE TABLE IF NOT EXISTS combat_monster_totals (
    character INTEGER NOT NULL REFERENCES sroster_character(id) ON DELETE CASCADE,
    run TEXT NOT NULL,
    model INTEGER NOT NULL CHECK(model BETWEEN 1 AND 4294967295),
    name TEXT,
    name_sequence INTEGER NOT NULL,
    encounters INTEGER NOT NULL CHECK(encounters >= 1),
    hits INTEGER NOT NULL CHECK(hits BETWEEN encounters AND 9007199254740991),
    damage INTEGER NOT NULL CHECK(damage BETWEEN hits AND 9007199254740991),
    PRIMARY KEY(character,run,model)
);
CREATE TRIGGER IF NOT EXISTS reset_combat_monster_totals AFTER UPDATE OF latest,owner_id,account_id,installation_id ON sroster_character
WHEN OLD.owner_id != NEW.owner_id OR OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id
    OR json_extract(OLD.latest,'$.combat_run') IS NOT json_extract(NEW.latest,'$.combat_run')
BEGIN
    DELETE FROM combat_monster_totals WHERE character=NEW.id;
END;

CREATE TABLE IF NOT EXISTS viewer3d_preferences (
    player INTEGER PRIMARY KEY REFERENCES sroster_player(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL DEFAULT 1,
    settings TEXT NOT NULL CHECK(json_valid(settings) AND json_type(settings)='object')
);

CREATE TABLE IF NOT EXISTS viewer3d_scene_consents (
    player INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    server TEXT NOT NULL,
    region INTEGER NOT NULL CHECK(region BETWEEN 0 AND 65535),
    granted_at INTEGER NOT NULL,
    PRIMARY KEY(player,server,region)
);

CREATE TABLE IF NOT EXISTS world3d_frames (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    installation INTEGER NOT NULL REFERENCES sroster_installation(id) ON DELETE CASCADE,
    account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE SET NULL,
    report_at INTEGER NOT NULL,
    claim INTEGER NOT NULL,
    at INTEGER NOT NULL,
    scene TEXT NOT NULL CHECK(json_valid(scene) AND json_type(scene)='object')
);
CREATE TRIGGER IF NOT EXISTS reset_world3d_scope AFTER UPDATE OF owner_id,account_id,installation_id ON sroster_character
WHEN OLD.owner_id != NEW.owner_id OR OLD.account_id IS NOT NEW.account_id OR OLD.installation_id != NEW.installation_id
BEGIN
    DELETE FROM world3d_frames WHERE character=NEW.id;
END;

CREATE TABLE IF NOT EXISTS world3d_live_demands (
    character INTEGER PRIMARY KEY REFERENCES sroster_character(id) ON DELETE CASCADE,
    actor INTEGER NOT NULL REFERENCES sroster_player(id) ON DELETE CASCADE,
    requested INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    claimed_at INTEGER,
    claimed_report_at INTEGER,
    claimed_installation INTEGER REFERENCES sroster_installation(id) ON DELETE CASCADE,
    claimed_account INTEGER REFERENCES sroster_gameaccount(id) ON DELETE SET NULL
);
