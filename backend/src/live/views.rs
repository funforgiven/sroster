use crate::{
    activity, admissions, alerts, appearance, auth, chat, combat, commands, consignment, console, containers, guild_storage,
    db::{ApiError, App, Result}, expiry_warnings,
    gold, history::{self, AlchemyRange}, installations, item_cards,
    map, market, notes, overlays, profile_settings::{self, area_map}, progress, reminders, roster, saved_item_rules::Catalog,
    organization::{self, gallery::{Device, Surface}},
    schedules, sharing, social, stall_rules,
};
use axum::http::StatusCode;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

pub(super) const MAX_VIEWS: usize = 12;
pub(super) const TOPICS: &[&str] = &[
    "containers", "overview", "social", "nearby", "radar", "commands", "command_receipts", "chat_outgoing",
    "alchemy_summary", "alchemy_history", "character", "console_uniques", "alert_inbox", "reminder_inbox", "map_events",
    "history_head", "death_history_head", "history_marks", "note_list", "note_detail", "note_characters", "character_choices", "gold_history", "gold_today", "gold_preferences", "schedule_list", "schedule_run", "consignment", "stall_stock", "stall_sales", "guild_storage", "stall_inventory",
    "pets", "party_roster", "taxi", "guild_roster", "academy", "active_quests", "quest_catalog", "masteries", "town_shops", "nearby_players",
    "admissions", "admission_review_count", "installations",
    "statistics_today", "statistics_history", "combat",
    "grants_given", "grants_received",
    "training_area_map", "training_summary", "town_returns", "recent_events", "profile_settings", "saved_item_rules", "pick_rule_catalog",
    "layout_settings", "layout_publication_preview", "item_card", "route_library", "route_calculation", "picture_links", "public_links", "chat_preferences", "browser_sessions",
    "overlay_preview", "overlay_settings", "alert_settings", "alert_groups", "alert_quiet_hours", "roster_organization", "roster_columns", "roster_summary_preferences", "appearance",
    "map_preferences", "expiry_warning_preferences", "schedule_preview",
];

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "topic", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum View {
    Admissions {},
    AdmissionReviewCount {},
    Installations {},
    GrantsGiven {},
    GrantsReceived {},
    LayoutSettings { surface: Surface },
    LayoutPublicationPreview { surface: Surface, source: Uuid, device: Device },
    GoldToday { character: Option<i64>, timezone: String },
    GoldPreferences {},
    ChatPreferences {},
    BrowserSessions {},
    TrainingSummary {},
    TownReturns {},
    OverlayPreview {},
    OverlaySettings {},
    ScheduleList {},
    SchedulePreview { draft: schedules::Draft },
    ScheduleRun {
        schedule: Uuid,
    },
    AlertInbox {},
    AlertSettings {},
    AlertGroups {},
    AlertQuietHours {},
    RosterOrganization {},
    RosterColumns {},
    RosterSummaryPreferences {},
    Appearance {},
    MapPreferences {},
    ExpiryWarningPreferences {},
    ReminderInbox {},
    NoteList { filter: notes::Filter },
    NoteDetail { note: Uuid },
    NoteCharacters {},
    CharacterChoices {},
    RouteLibrary { character: i64 },
    RouteCalculation { character: i64, request: Uuid },
    PictureLinks { character: i64 },
    PublicLinks { character: i64 },
    Character {
        character: i64,
    },
    Pets {
        character: i64,
    },
    ActiveQuests {
        character: i64,
    },
    QuestCatalog {
        character: i64,
    },
    Masteries {
        character: i64,
    },
    TownShops {
        character: i64,
    },
    PartyRoster {
        character: i64,
    },
    Taxi {
        character: i64,
    },
    GuildRoster {
        character: i64,
    },
    Academy {
        character: i64,
    },
    NearbyPlayers {
        character: i64,
    },
    Consignment {
        character: i64,
    },
    StallStock {
        character: i64,
    },
    StallSales {
        character: i64,
    },
    StallInventory {
        character: i64,
        filter: stall_rules::inventory::Filter,
    },
    GuildStorage {
        character: Option<i64>,
        same_guild: bool,
    },
    ConsoleUniques {
        character: Option<i64>,
    },
    HistoryHead {
        character: Option<i64>,
    },
    DeathHistoryHead {
        character: Option<i64>,
    },
    HistoryMarks {},
    RecentEvents {
        character: i64,
    },
    GoldHistory {
        filter: gold::Filter,
    },
    StatisticsToday {
        character: i64,
        timezone: String,
    },
    StatisticsHistory {
        character: i64,
        selection: history::statistics::HistorySelection,
    },
    Combat { character: i64 },
    Containers {
        character: i64,
        carried_and_worn: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_counts: bool,
    },
    ItemCard { character: i64, source: String, index: i64 },
    Overview {
        character: i64,
        live: bool,
    },
    Social {
        character: i64,
    },
    Nearby {
        character: i64,
    },
    MapEvents {
        character: i64,
        filter: map::events::Filter,
    },
    TrainingAreaMap {
        character: i64,
        selection: area_map::Selection,
    },
    ProfileSettings {
        character: i64,
        panel: profile_settings::Panel,
    },
    SavedItemRules {
        character: i64,
        catalog: Catalog,
    },
    PickRuleCatalog {
        character: i64,
    },
    Radar {
        character: i64,
        group: Uuid,
    },
    Commands {
        character: i64,
        receipt: Option<Uuid>,
    },
    CommandReceipts { ids: Vec<Uuid> },
    ChatOutgoing {
        character: i64,
    },
    AlchemySummary {
        character: i64,
    },
    AlchemyHistory {
        character: i64,
        range: AlchemyRange,
    },
}

#[derive(Clone, Copy)]
pub(crate) enum Change {
    Admissions(i64),
    Installations(i64),
    Containers(i64),
    PersonalStorage(i64),
    Pets(i64),
    ActiveQuests(i64),
    TownShops(i64),
    QuestCatalog(i64),
    PartyRoster(i64),
    CharacterLevel(i64),
    Taxi(i64),
    GuildRoster(i64),
    Academy(i64),
    NearbyPlayers(i64),
    TrainingSighting(i64),
    GuildStorage(i64),
    Consignment(i64),
    StallStock(i64),
    SavedItemRules(i64, Catalog),
    PickRuleCatalog(i64),
    BottingRun(i64),
    Overview(i64),
    Combat(i64),
    ProfileSettings(i64, profile_settings::Panel),
    Social(i64),
    Map(i64),
    MapFocus(i64),
    MapHeight(i64, f64),
    TrainingAreas(i64),
    Position(i64),
    NewMapEvent,
    HistoryEvents(i64),
    HistoryMarks(i64),
    GoldWallet(i64),
    GoldHistorySettings(i64),
    Radar(i64),
    Commands(i64),
    Schedules(i64),
    ChatOutgoing(i64),
    ChatPreferences(i64),
    BrowserSessions(i64),
    Alchemy(i64),
    ConsoleLog(i64),
    ConsoleUniques(i64),
    OverlayEvent(i64),
    OverlayMeasurements(i64),
    OverlaySettings(i64),
    OverlayPreviewSamples(i64),
    PublicProfileLink(i64, i64),
    SharingNames,
    LayoutSettings(i64, Surface),
    LayoutPublication(Uuid),
    LayoutGallery,
    AlertInbox(Option<i64>),
    AlertSettings(i64),
    AlertGroups(i64),
    AlertQuietHours(i64),
    RosterOrganization(i64),
    RosterColumns(i64),
    RosterSummaryPreferences(i64),
    Appearance(i64),
    MapPreferences(i64),
    ExpiryWarningPreferences(i64),
    ReminderInbox(Option<i64>),
    Notes(i64, Uuid),
    RouteLibrary(i64),
    RouteCalculation { actor: i64, character: i64 },
    PictureLinks(i64),
}

fn outside_height_range(range: &Value, height: f64) -> bool {
    let bounds = range.get(0).and_then(Value::as_f64).zip(range.get(1).and_then(Value::as_f64));
    !bounds.is_some_and(|(low, high)| (low..high).contains(&height))
}

impl View {
    pub(super) fn valid(&self) -> bool {
        match *self {
            Self::TrainingAreaMap { character, ref selection } => character > 0 && selection.validate().is_ok(),
            Self::Admissions {} | Self::AdmissionReviewCount {} | Self::Installations {} | Self::AlertInbox {} | Self::ReminderInbox {}
            | Self::AlertSettings {} | Self::AlertGroups {} | Self::AlertQuietHours {} | Self::RosterOrganization {}
            | Self::ScheduleList {} | Self::SchedulePreview { .. } | Self::ScheduleRun { .. } | Self::GrantsGiven {} | Self::GrantsReceived {}
            | Self::HistoryMarks {} | Self::NoteDetail { .. } | Self::NoteCharacters {} | Self::CharacterChoices {}
            | Self::LayoutSettings { .. } | Self::LayoutPublicationPreview { .. }
            | Self::GoldPreferences {} | Self::ChatPreferences {} | Self::BrowserSessions {} | Self::Appearance {}
            | Self::RosterSummaryPreferences {} | Self::RosterColumns {} | Self::MapPreferences {} | Self::ExpiryWarningPreferences {}
            | Self::TrainingSummary {} | Self::TownReturns {} | Self::OverlayPreview {} | Self::OverlaySettings {} => true,
            Self::CommandReceipts { ref ids } => (1..=commands::batch::MAX_TARGETS).contains(&ids.len()),
            Self::NoteList { ref filter } => filter.valid(),
            Self::ConsoleUniques { character } | Self::HistoryHead { character }
            | Self::DeathHistoryHead { character } => character.is_none_or(|id| id > 0),
            Self::GoldHistory { ref filter } => filter.valid(),
            Self::GoldToday { character, ref timezone } => {
                character.is_none_or(|id| id > 0) && crate::telemetry::label(timezone, 120)
            }
            Self::StatisticsToday { character, ref timezone } => {
                character > 0 && crate::telemetry::label(timezone, 120)
            }
            Self::StatisticsHistory { character, ref selection } => character > 0 && selection.valid(),
            Self::GuildStorage { character, same_guild } => {
                character.map_or(!same_guild, |id| id > 0)
            }
            Self::MapEvents { character, filter } => character > 0 && filter.valid(),
            Self::StallInventory { character, ref filter } => character > 0 && filter.valid(),
            Self::ItemCard { character, ref source, index } => character > 0 && item_cards::valid_slot(source, index),
            Self::Character { character }
            | Self::Pets { character }
            | Self::ActiveQuests { character }
            | Self::QuestCatalog { character }
            | Self::Masteries { character }
            | Self::TownShops { character }
            | Self::PartyRoster { character }
            | Self::Taxi { character }
            | Self::GuildRoster { character }
            | Self::Academy { character }
            | Self::NearbyPlayers { character }
            | Self::Consignment { character }
            | Self::StallStock { character }
            | Self::StallSales { character }
            | Self::RecentEvents { character }
            | Self::Containers { character, .. }
            | Self::Overview { character, .. }
            | Self::Combat { character }
            | Self::ProfileSettings { character, .. }
            | Self::SavedItemRules { character, .. }
            | Self::PickRuleCatalog { character }
            | Self::RouteLibrary { character }
            | Self::RouteCalculation { character, .. }
            | Self::PictureLinks { character }
            | Self::PublicLinks { character }
            | Self::Social { character }
            | Self::Nearby { character }
            | Self::Radar { character, .. }
            | Self::Commands { character, .. }
            | Self::ChatOutgoing { character }
            | Self::AlchemySummary { character }
            | Self::AlchemyHistory { character, .. } => character > 0,
        }
    }

    pub(super) fn affected(&self, change: Change, viewer: i64, previous: Option<&Value>) -> bool {
        match (self, change) {
            (Self::TrainingSummary {}, Change::TrainingSighting(_)) => true,
            (Self::TownReturns {}, Change::PickRuleCatalog(id)) => previous.is_none_or(|data|
                matches!(data["drop_mode"].as_str(), Some("pick_filter" | "pick_filter_rare")) && data["returns"].get(id.to_string()).is_some()),
            (Self::TownReturns {}, Change::BottingRun(id) | Change::Social(id)) => previous.is_none_or(|data|
                data["drop_period"] == "run" && data["returns"].get(id.to_string()).is_some()),
            (Self::TownReturns {}, Change::ConsoleLog(id) | Change::Commands(id) | Change::HistoryEvents(id)) => previous
                .is_none_or(|data| data["returns"].get(id.to_string()).is_some()),
            (Self::OverlayPreview {}, Change::OverlaySettings(owner) | Change::OverlayPreviewSamples(owner)) => owner == viewer,
            (Self::OverlaySettings {}, Change::OverlaySettings(owner)) => owner == viewer,
            (Self::OverlayPreview {}, Change::OverlayEvent(id) | Change::OverlayMeasurements(id)) => {
                previous.and_then(|data| data["selected_characters"].as_array())
                    .is_some_and(|characters| characters.iter().any(|character| character.as_i64() == Some(id)))
            }
            (Self::ChatPreferences {}, Change::ChatPreferences(player)) => player == viewer,
            (Self::AlertSettings {}, Change::AlertSettings(player))
            | (Self::AlertGroups {}, Change::AlertGroups(player))
            | (Self::AlertQuietHours {}, Change::AlertQuietHours(player)) => player == viewer,
            (Self::RosterOrganization {} | Self::AlertGroups {} | Self::GoldToday { .. }
                | Self::GoldHistory { .. } | Self::GoldPreferences {} | Self::Radar { .. },
                Change::RosterOrganization(player)) => player == viewer,
            (Self::BrowserSessions {}, Change::BrowserSessions(player)) => player == viewer,
            (Self::Appearance {}, Change::Appearance(player))
            | (Self::RosterSummaryPreferences {} | Self::TownReturns {}, Change::RosterSummaryPreferences(player))
            | (Self::RosterColumns {}, Change::RosterColumns(player))
            | (Self::ExpiryWarningPreferences {}, Change::ExpiryWarningPreferences(player))
            | (Self::MapPreferences {}, Change::MapPreferences(player)) => player == viewer,
            (Self::AlertInbox {}, Change::AlertInbox(recipient))
            | (Self::ReminderInbox {} | Self::NoteList { .. } | Self::NoteDetail { .. }, Change::ReminderInbox(recipient)) => {
                recipient.is_none_or(|recipient| recipient == viewer)
            }
            (Self::NoteList { .. }, Change::Notes(author, _)) => author == viewer,
            (Self::NoteDetail { note }, Change::Notes(author, id)) => author == viewer && *note == id,
            (Self::RouteLibrary { .. }, Change::RouteLibrary(author)) => author == viewer,
            (Self::RouteCalculation { character, .. }, Change::RouteCalculation { actor, character: target }) => {
                viewer == actor && *character == target
            }
            (Self::PictureLinks { character }, Change::PictureLinks(id)) => *character == id,
            (Self::PublicLinks { character }, Change::PublicProfileLink(_, id)) => *character == id,
            (Self::Admissions {} | Self::AdmissionReviewCount {}, Change::Admissions(owner)) => owner == viewer,
            (Self::Installations {}, Change::Installations(owner)) => owner == viewer,
            (Self::GrantsGiven {} | Self::GrantsReceived {}, Change::SharingNames) => true,
            (Self::LayoutSettings { surface } | Self::LayoutPublicationPreview { surface, .. }, Change::LayoutSettings(player, changed)) => {
                player == viewer && *surface == changed
            }
            (Self::LayoutSettings { .. }, Change::LayoutPublication(id)) => previous.is_none_or(|snapshot| {
                let id = id.to_string();
                ["computer", "phone"].iter().any(|device| {
                    snapshot["adoptions"][*device]["id"].as_str() == Some(id.as_str())
                })
            }),
            (Self::ScheduleList {} | Self::ScheduleRun { .. }, Change::Schedules(actor)) => actor == viewer,
            (Self::GoldToday { .. } | Self::GoldHistory { .. } | Self::GoldPreferences {}, Change::GoldHistorySettings(actor)) => {
                actor == viewer
            }
            (Self::HistoryMarks {}, Change::HistoryMarks(author)) => author == viewer,
            (Self::StatisticsHistory { selection: history::statistics::HistorySelection::Mark { .. }, .. },
                Change::HistoryMarks(author)) => author == viewer,
            (Self::GoldHistory { filter }, Change::GoldWallet(id)) => filter.includes_reporter(id),
            (Self::GoldToday { character, .. }, Change::GoldWallet(id)) => character.is_none_or(|target| target == id),
            (Self::GuildStorage { character, same_guild }, Change::GuildStorage(id)) => {
                *same_guild || character.is_none_or(|target| target == id)
            }
            (Self::ProfileSettings { character, panel }, Change::ProfileSettings(id, source)) => {
                *character == id && *panel == source
            }
            (Self::SavedItemRules { character, catalog }, Change::SavedItemRules(id, source)) => {
                *character == id && *catalog == source
            }
            (Self::PickRuleCatalog { character }, Change::PickRuleCatalog(id)) => *character == id,
            (Self::ItemCard { character, source, .. }, Change::Containers(id)) => {
                *character == id && !matches!(source.as_str(), "drop" | "stall" | "consignment")
            }
            (Self::ItemCard { character, source, .. }, Change::StallStock(id)) => *character == id && source == "stall",
            (Self::ItemCard { character, source, .. }, Change::Consignment(id)) => *character == id && source == "consignment",
            (Self::ItemCard { character, source, .. }, Change::HistoryEvents(id)) => *character == id && source == "drop",
            (Self::ScheduleRun { .. } | Self::CommandReceipts { .. }, Change::Commands(id)) => previous.is_none_or(|data| {
                data["commands"].as_array().is_some_and(|commands| {
                    commands.iter().any(|command| command["character"].as_i64() == Some(id))
                })
            }),
            (Self::Containers { character, .. }, Change::Containers(id))
            | (Self::Character { character }, Change::PersonalStorage(id))
            | (Self::Pets { character }, Change::Pets(id))
            | (Self::ActiveQuests { character }, Change::ActiveQuests(id))
            | (Self::TownShops { character }, Change::TownShops(id))
            | (Self::QuestCatalog { character }, Change::QuestCatalog(id))
            | (Self::PartyRoster { character }, Change::PartyRoster(id) | Change::Social(id))
            | (Self::Taxi { character }, Change::Taxi(id) | Change::Social(id))
            | (Self::GuildRoster { character }, Change::GuildRoster(id) | Change::Social(id))
            | (Self::Academy { character }, Change::Academy(id) | Change::Social(id))
            | (Self::NearbyPlayers { character }, Change::NearbyPlayers(id) | Change::Social(id))
            | (Self::Consignment { character }, Change::Consignment(id))
            | (Self::StallStock { character }, Change::StallStock(id))
            | (Self::StallInventory { character, .. }, Change::Containers(id) | Change::SavedItemRules(id, Catalog::StallRules))
            | (Self::StallSales { character }, Change::HistoryEvents(id))
            | (Self::RecentEvents { character }, Change::HistoryEvents(id))
            | (Self::Overview { character, .. }, Change::Overview(id))
            | (Self::Combat { character }, Change::Combat(id))
            | (Self::StatisticsToday { character, .. }, Change::Overview(id) | Change::HistoryEvents(id))
            | (Self::StatisticsHistory { character, .. }, Change::HistoryEvents(id))
            | (Self::Social { character }, Change::Social(id))
            | (Self::Commands { character, .. }, Change::Commands(id))
            | (Self::ChatOutgoing { character }, Change::ChatOutgoing(id))
            | (Self::AlchemySummary { character }, Change::Alchemy(id) | Change::Containers(id))
            | (Self::AlchemyHistory { character, .. }, Change::Alchemy(id))
            | (Self::MapEvents { character, .. } | Self::Radar { character, .. } | Self::Nearby { character }, Change::MapFocus(id))
            | (Self::TrainingAreaMap { character, .. }, Change::Overview(id) | Change::Map(id) | Change::TrainingAreas(id))
            | (Self::Nearby { character }, Change::Map(id) | Change::Radar(id)) => *character == id,
            (Self::MapEvents { .. }, Change::NewMapEvent) => true,
            (Self::MapEvents { character, .. } | Self::Radar { character, .. }, Change::MapHeight(id, height)) => {
                *character == id && previous.is_none_or(|data| {
                    data["floor_calibrated"] == true && outside_height_range(&data["height_range"], height)
                })
            }
            (Self::Nearby { character }, Change::MapHeight(id, height)) => {
                *character == id && previous.is_none_or(|data| {
                    let floor = &data["cave"]["floor"];
                    floor.is_object() && outside_height_range(&floor["reusable_heights"], height)
                })
            }
            (Self::ConsoleUniques { character }, Change::ConsoleUniques(id)) => character.is_none_or(|target| target == id),
            (Self::HistoryHead { character }, Change::HistoryEvents(id) | Change::Commands(id)) => {
                character.is_none_or(|target| target == id)
            }
            (Self::DeathHistoryHead { character }, Change::HistoryEvents(id)) => {
                character.is_none_or(|target| target == id)
            }
            // Any member of an open group can supply a radar frame.
            (Self::Radar { .. }, Change::Map(_) | Change::Radar(_)) => true,
            _ => false,
        }
    }

    pub(super) fn expires_between_reports(&self, previous: Option<&Value>) -> bool {
        if matches!(self, Self::Installations {}) {
            return previous.is_some_and(|data| installations::snapshot_due(data, chrono::Utc::now().timestamp()));
        }
        if matches!(self, Self::OverlayPreview {}) {
            let now = chrono::Utc::now().timestamp();
            return previous.is_some_and(|data| {
                data["live_panels"] == true
                    || ["drop_expires_at", "sample_expires_at"].into_iter()
                        .any(|field| data[field].as_i64().is_some_and(|at| at <= now))
            });
        }
        if matches!(self, Self::CommandReceipts { .. }) {
            return previous.and_then(|data| data["commands"].as_array()).is_some_and(|commands| {
                commands.iter().any(|row| matches!(row["status"].as_str(), Some("queued" | "dispatched")))
            });
        }
        if matches!(self, Self::RouteCalculation { .. }) {
            return matches!(previous.and_then(|data| data["status"].as_str()), Some("queued" | "running"));
        }
        if matches!(self, Self::RecentEvents { .. } | Self::AlchemyHistory { .. }) {
            return previous.and_then(|data| data["expires_at"].as_i64())
                .is_some_and(|at| at <= chrono::Utc::now().timestamp());
        }
        if matches!(self, Self::PictureLinks { .. }) {
            return previous.and_then(|data| data["links"].as_array())
                .and_then(|links| links.last())
                .and_then(|entry| entry["expires_at"].as_i64())
                .is_some_and(|at| at <= chrono::Utc::now().timestamp());
        }
        if matches!(self, Self::BrowserSessions {}) {
            let now = chrono::Utc::now().timestamp();
            return previous.and_then(|data| data["sessions"].as_array()).is_some_and(|sessions| {
                sessions.iter().any(|entry| entry["expires"].as_i64().is_some_and(|end| end <= now))
            });
        }
        if matches!(self, Self::TownReturns {}) {
            return previous.and_then(|data| data["expires_at"].as_i64())
                .is_some_and(|at| at <= chrono::Utc::now().timestamp());
        }
        if matches!(self, Self::SchedulePreview { .. }) {
            return previous.and_then(|data| data["next_at"].as_i64())
                .is_some_and(|at| at <= chrono::Utc::now().timestamp());
        }
        if matches!(self, Self::TrainingAreaMap { .. }) {
            return previous.is_some_and(|data| data["live_fast"] == true);
        }
        if matches!(self, Self::Pets { .. }) {
            return previous.is_some_and(|data| data["pets_live"] == true);
        }
        if matches!(self, Self::ActiveQuests { .. }) {
            return previous.is_some_and(|data| data["quests_live"] == true);
        }
        if matches!(self, Self::TownShops { .. }) {
            return previous.is_some_and(|data| data["fresh"] == true);
        }
        if matches!(self, Self::PartyRoster { .. }) {
            return previous.is_some_and(|data| data["party_live"] == true);
        }
        if matches!(self, Self::Taxi { .. }) {
            return previous.is_some_and(|data| data["taxi_live"] == true);
        }
        if matches!(self, Self::GuildRoster { .. }) {
            return previous.is_some_and(|data| data["guild_live"] == true);
        }
        if matches!(self, Self::Academy { .. }) {
            return previous.is_some_and(|data| data["academy_live"] == true);
        }
        if matches!(self, Self::NearbyPlayers { .. }) {
            return previous.is_some_and(|data| data["players_live"] == true);
        }
        if matches!(self, Self::StallInventory { .. }) {
            return previous.is_some_and(|data| data["live"] == true);
        }
        if let Self::ItemCard { source, .. } = self {
            return matches!(source.as_str(), "carried" | "equipment" | "job_equipment")
                || containers::live::AUXILIARY_KINDS.contains(&source.as_str());
        }
        if matches!(self, Self::StatisticsToday { .. }) {
            return previous.and_then(|data| data["buckets"].as_array()).is_some_and(|buckets| {
                buckets.iter().any(|bucket| bucket.get("observed_at").is_some())
            });
        }
        if matches!(self, Self::GrantsGiven {} | Self::GrantsReceived {}) {
            let now = chrono::Utc::now().timestamp();
            return previous.and_then(|data| data["grants"].as_array()).is_some_and(|grants| {
                grants.iter().any(|grant| {
                    grant["expired"] != true && grant["expires_at"].as_i64().is_some_and(|end| end <= now)
                })
            });
        }
        matches!(
            self,
            Self::TrainingSummary {}
                | Self::Containers { .. }
                | Self::Consignment { .. }
                | Self::StallStock { .. }
                | Self::GuildStorage { .. }
                | Self::AlchemySummary { .. }
                | Self::Overview { live: true, .. }
                | Self::Combat { .. }
                | Self::Nearby { .. }
                | Self::MapEvents { .. }
                | Self::Radar { .. }
                | Self::Commands { .. }
                | Self::ScheduleRun { .. }
                | Self::ChatOutgoing { .. }
        )
    }

    pub(super) fn snapshot(
        &self,
        db: &Connection,
        app: &App,
        player: &auth::User,
    ) -> Result<Option<Value>> {
        let viewer = player.id;
        let live_data = &app.live_measurements;
        let result = match *self {
            Self::Admissions {} => admissions::list_snapshot(db, viewer),
            Self::AdmissionReviewCount {} => admissions::review_count_snapshot(db, viewer),
            Self::Installations {} => installations::snapshot(db, viewer, chrono::Utc::now().timestamp()),
            Self::GrantsGiven {} => sharing::outgoing_snapshot(db, viewer),
            Self::GrantsReceived {} => sharing::received::snapshot(db, viewer),
            Self::LayoutSettings { surface } => surface.snapshot(db, viewer),
            Self::LayoutPublicationPreview { surface, source, device } =>
                organization::gallery::preview_snapshot(db, viewer, surface, source, device),
            Self::AlertInbox {} => alerts::inbox_snapshot(db, viewer),
            Self::AlertSettings {} => alerts::settings_snapshot(db, viewer),
            Self::AlertGroups {} => alerts::groups::snapshot(db, viewer).map(|groups| serde_json::json!(groups)),
            Self::AlertQuietHours {} => alerts::quiet::snapshot(db, viewer, chrono::Utc::now().timestamp()),
            Self::RosterOrganization {} => organization::snapshot(db, viewer).map(|data| serde_json::json!(data)),
            Self::RosterColumns {} => organization::columns::snapshot(db, viewer),
            Self::RosterSummaryPreferences {} => organization::summary::snapshot(db, viewer),
            Self::Appearance {} => appearance::snapshot(db, viewer).map(|data| serde_json::json!(data)),
            Self::MapPreferences {} => map::preferences::snapshot(db, viewer),
            Self::ExpiryWarningPreferences {} => expiry_warnings::snapshot(db, viewer).map(|data| serde_json::json!(data)),
            Self::ReminderInbox {} => reminders::inbox_snapshot(db, viewer),
            Self::OverlayPreview {} => overlays::preview_snapshot(db, app, viewer),
            Self::OverlaySettings {} => overlays::management_snapshot(db, viewer),
            Self::NoteList { ref filter } => notes::list_snapshot(db, viewer, filter),
            Self::NoteDetail { note } => notes::detail_snapshot(db, viewer, note),
            Self::NoteCharacters {} | Self::CharacterChoices {} => roster::character_choices_snapshot(db, viewer),
            Self::RouteLibrary { character } => map::scripts::snapshot(db, viewer, character),
            Self::RouteCalculation { character, request } => map::native::calculation_snapshot(db, viewer, character, request),
            Self::PictureLinks { character } => item_cards::links::snapshot(db, viewer, character),
            Self::PublicLinks { character } => sharing::link_snapshot(db, viewer, character),
            Self::ScheduleList {} => schedules::list_snapshot(db, viewer, &app.schedule_target_signer),
            Self::SchedulePreview { ref draft } => {
                if player.locked {
                    return Ok(None);
                }
                schedules::preview_snapshot(db, viewer, draft, &app.schedule_target_signer, chrono::Utc::now().timestamp())
            }
            Self::ScheduleRun { schedule } => schedules::receipt_snapshot(db, viewer, schedule),
            Self::Character { character } => roster::detail_snapshot(db, viewer, character),
            Self::TrainingSummary {} => roster::training_snapshot(db, live_data, viewer, chrono::Utc::now().timestamp()),
            Self::TownReturns {} => roster::returns::snapshot(db, viewer, &app.live_measurements),
            Self::Pets { character } => activity::snapshot(db, live_data, viewer, character, activity::Focus::Pets),
            Self::ActiveQuests { character } => activity::snapshot(db, live_data, viewer, character, activity::Focus::Quests),
            Self::QuestCatalog { character } => crate::quest_catalog::marker(db, viewer, character),
            Self::Masteries { character } => activity::snapshot(db, live_data, viewer, character, activity::Focus::Mastery),
            Self::TownShops { character } => activity::snapshot(db, live_data, viewer, character, activity::Focus::TownShops),
            Self::PartyRoster { character } => social::party_snapshot(db, live_data, viewer, character),
            Self::Taxi { character } => social::taxi_snapshot(db, live_data, viewer, character),
            Self::GuildRoster { character } => social::guild_snapshot(db, live_data, viewer, character),
            Self::Academy { character } => social::academy_snapshot(db, live_data, viewer, character),
            Self::NearbyPlayers { character } => social::players_snapshot(db, live_data, viewer, character),
            Self::Consignment { character } => consignment::snapshot(db, viewer, character),
            Self::StallStock { character } => market::stall_snapshot(db, viewer, character),
            Self::StallSales { character } => history::stall_sales_version(db, viewer, character),
            Self::StallInventory { character, ref filter } => stall_rules::inventory::snapshot(db, viewer, character, filter),
            Self::GuildStorage { character, same_guild } => guild_storage::snapshot(db, viewer, character, same_guild),
            Self::ConsoleUniques { character } => console::unique_snapshot(db, viewer, character),
            Self::HistoryHead { character } => history::journal_version(db, viewer, character, false),
            Self::DeathHistoryHead { character } => history::journal_version(db, viewer, character, true),
            Self::HistoryMarks {} => history::marks::snapshot(db, viewer),
            Self::RecentEvents { character } => history::recent::snapshot(db, viewer, character, chrono::Utc::now().timestamp()),
            Self::GoldHistory { ref filter } => gold::history_snapshot(db, viewer, filter),
            Self::GoldToday { character, ref timezone } => gold::today_snapshot(db, viewer, timezone, character),
            Self::GoldPreferences {} => gold::preferences::snapshot(db, viewer),
            Self::ChatPreferences {} => chat::preferences::snapshot(db, viewer),
            Self::BrowserSessions {} => auth::sessions::snapshot(db, player),
            Self::StatisticsToday { character, ref timezone } => {
                history::statistics::today_snapshot(db, live_data, viewer, character, timezone)
            }
            Self::StatisticsHistory { character, ref selection } => history::statistics::history_marker(db, viewer, character, selection),
            Self::Combat { character } => combat::snapshot(db, app, viewer, character),
            Self::Containers {
                character,
                carried_and_worn,
                include_counts,
            } => containers::snapshot(db, viewer, character, carried_and_worn, include_counts),
            Self::ItemCard { character, ref source, index } => item_cards::snapshot(db, viewer, character, source, index),
            Self::Overview { character, live } => {
                progress::snapshot(db, live_data, viewer, character, live)
            }
            Self::ProfileSettings { character, panel } => profile_settings::snapshot(db, panel, viewer, character),
            Self::SavedItemRules { character, catalog } => catalog.marker(db, viewer, character),
            Self::PickRuleCatalog { character } => crate::pick_rules::marker(db, viewer, character),
            Self::Social { character } => social::snapshot(db, viewer, character),
            Self::Nearby { character } => map::nearby_snapshot(db, app, viewer, character),
            Self::MapEvents { character, filter } => map::events::snapshot(db, app, viewer, character, filter),
            Self::TrainingAreaMap { character, ref selection } => {
                area_map::snapshot(db, app, viewer, character, selection, false, None)
                    .map(|data| serde_json::json!(data))
            }
            Self::Radar { character, group } => {
                map::radar::group_snapshot(db, app, viewer, character, group)
            }
            Self::Commands { character, receipt } => {
                commands::snapshot(db, viewer, character, receipt)
            }
            Self::CommandReceipts { ref ids } => commands::batch::snapshot(db, viewer, ids),
            Self::ChatOutgoing { character } => chat::outgoing::snapshot(db, viewer, character),
            Self::AlchemySummary { character } => commands::alchemy::summary_snapshot(db, viewer, character),
            Self::AlchemyHistory { character, range } => {
                history::alchemy_history_version(db, viewer, character, range, chrono::Utc::now().timestamp())
            }
        };
        match result {
            Ok(data) => Ok(Some(data)),
            Err(ApiError(StatusCode::NOT_FOUND, _)) => Ok(None),
            // The browser may recognize a newer IANA zone than the receiver.
            Err(ApiError(StatusCode::BAD_REQUEST, _))
                if matches!(self, Self::StatisticsToday { .. } | Self::GoldToday { .. }) => Ok(None),
            Err(ApiError(StatusCode::BAD_REQUEST | StatusCode::CONFLICT, _))
                if matches!(self, Self::SchedulePreview { .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn same_snapshot(&self, prior: &Value, next: &Value) -> bool {
        if matches!(self, Self::Installations {}) {
            return prior.get("installations") == next.get("installations");
        }
        if matches!(self, Self::Masteries { .. }) {
            return ["fresh", "observations", "search_locale"].into_iter().all(|key| prior.get(key) == next.get(key));
        }
        if matches!(self, Self::TownShops { .. }) {
            return ["fresh", "observations", "town_shops_live", "search_locale"]
                .into_iter().all(|key| prior.get(key) == next.get(key));
        }
        if matches!(self, Self::ProfileSettings { .. })
            && let (Some(prior), Some(next)) = (prior.as_object(), next.as_object())
        {
            return prior.iter().filter(|(key, _)| key.as_str() != "at")
                .eq(next.iter().filter(|(key, _)| key.as_str() != "at"));
        }
        if matches!(self, Self::TrainingAreaMap { .. })
            && let (Some(prior), Some(next)) = (prior.as_object(), next.as_object())
            && let (Some(prior_monsters), Some(next_monsters)) = (
                prior.get("monsters").and_then(Value::as_object),
                next.get("monsters").and_then(Value::as_object),
            )
        {
            return prior.len() == next.len() && prior.iter().all(|(key, value)| {
                key == "monsters" || next.get(key) == Some(value)
            }) && prior_monsters.iter().filter(|(key, _)| key.as_str() != "at")
                .eq(next_monsters.iter().filter(|(key, _)| key.as_str() != "at"));
        }
        if matches!(self, Self::StatisticsToday { .. }) {
            return ["start", "bucket_seconds", "buckets"].into_iter()
                .all(|key| prior.get(key) == next.get(key));
        }
        if matches!(self, Self::Pets { .. }) && prior["pets_live"] == true && next["pets_live"] == true {
            return prior["observations"] == next["observations"] && prior["fresh"] == next["fresh"];
        }
        if matches!(self, Self::ActiveQuests { .. }) && prior["quests_live"] == true && next["quests_live"] == true {
            return prior["observations"] == next["observations"] && prior["fresh"] == next["fresh"];
        }
        if matches!(self, Self::Taxi { .. }) && prior["taxi_live"] == true && next["taxi_live"] == true {
            return prior["observations"] == next["observations"] && prior["fresh"] == next["fresh"];
        }
        if matches!(self, Self::PartyRoster { .. }) && prior.is_object() && next.is_object() {
            let stable = ["observations", "fresh", "party_live"].into_iter()
                .all(|key| prior.get(key) == next.get(key));
            return stable && (next["party_live"] == true || prior["at"] == next["at"]);
        }
        if matches!(self, Self::NearbyPlayers { .. }) && prior.is_object() && next.is_object() {
            let stable = ["observations", "fresh", "players_live"].into_iter()
                .all(|key| prior.get(key) == next.get(key));
            return stable && (next["players_live"] == true || prior["at"] == next["at"]);
        }
        if matches!(self, Self::GuildRoster { .. }) && prior.is_object() && next.is_object() {
            let stable = ["guild_name", "observations", "fresh", "guild_live"].into_iter()
                .all(|key| prior.get(key) == next.get(key));
            return stable && (next["guild_live"] == true || prior["at"] == next["at"]);
        }
        if matches!(self, Self::Academy { .. }) && prior.is_object() && next.is_object() {
            let stable = ["observations", "fresh", "academy_live"].into_iter()
                .all(|key| prior.get(key) == next.get(key));
            return stable && (next["academy_live"] == true || prior["at"] == next["at"]);
        }
        if matches!(self, Self::MapEvents { .. }) {
            return ["server", "region", "height_range", "floor_calibrated", "markers", "truncated"].into_iter()
                .all(|key| prior.get(key) == next.get(key));
        }
        if matches!(self, Self::Social { .. } | Self::Taxi { .. }) && prior.is_object() && next.is_object() {
            return ["at", "received_at", "fresh", "observations", "taxi_live"]
                .into_iter()
                .all(|key| prior.get(key) == next.get(key));
        }
        if matches!(self, Self::Containers { .. }) {
            if prior.get("counts") != next.get("counts") {
                return false;
            }
            if let (Some(prior), Some(next)) = (
                prior["containers"].as_object(),
                next["containers"].as_object(),
            ) {
                // A heartbeat only renews observation time. Changed contents, a new
                // source, report anchor and the transition to a durable fallback remain visible.
                return prior.len() == next.len()
                    && next.iter().all(|(kind, frame)| {
                        prior.get(kind).is_some_and(|old| {
                            ["changed_at", "contents", "live", "report_at"]
                                .into_iter()
                                .all(|key| old.get(key) == frame.get(key))
                        })
                    });
            }
        }
        if matches!(self, Self::StallInventory { .. }) && prior["live"] == true && next["live"] == true {
            return prior.as_object().zip(next.as_object()).is_some_and(|(old, new)| {
                old.len() == new.len() && new.iter().all(|(key, value)| key == "at" || old.get(key) == Some(value))
            });
        }
        prior == next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn carried_inventory_stream_checks_the_full_report_anchor() {
        let view = View::Containers { character: 1, carried_and_worn: true, include_counts: false };
        let initial = json!({"containers":{"carried":{
            "at":10,"changed_at":10,"report_at":9,"live":true,"contents":{"size":16,"items":[]}
        }}});
        let mut renewal = initial.clone();
        renewal["containers"]["carried"]["at"] = json!(11);
        assert!(view.same_snapshot(&initial, &renewal));
        renewal["containers"]["carried"]["report_at"] = json!(11);
        assert!(!view.same_snapshot(&initial, &renewal));
    }

    #[test]
    fn container_stream_delivers_legacy_counts_even_without_capacity() {
        let view = View::Containers { character: 1, carried_and_worn: true, include_counts: true };
        let initial = json!({"containers":{},"counts":{"carried":{"report_at":10,"groups":[
            {"slots":[13],"quantity_total":"1","unknown_quantity_places":0}
        ]}}});
        let mut changed = initial.clone();
        changed["counts"]["carried"]["groups"][0]["quantity_total"] = json!("2");
        assert!(view.same_snapshot(&initial, &initial));
        assert!(!view.same_snapshot(&initial, &changed));
    }

    #[test]
    fn town_shops_refresh_native_search_locale_without_stock_changes() {
        let view = View::TownShops { character: 1 };
        let initial = json!({"at":17,"fresh":true,"town_shops_live":true,
            "observations":{"town_shops":{"shops":[],"limited":false}},"search_locale":null});
        let mut next = initial.clone();
        next["at"] = json!(18);
        assert!(view.same_snapshot(&initial, &next));
        next["search_locale"] = json!("tr");
        assert!(!view.same_snapshot(&initial, &next));
    }

    #[test]
    fn attack_settings_streams_availability_and_search_locale_without_saved_changes() {
        let view = View::ProfileSettings { character: 1, panel: profile_settings::Panel::Attack };
        let original = json!({"at":17,"values":{"skills.sNormal":[]},"skill_options":[],
            "skill_options_available":false,"skill_groups_available":false,"search_locale":null});
        let mut current = original.clone();
        current["at"] = json!(18);
        assert!(view.same_snapshot(&original, &current));
        current["skill_options_available"] = json!(true);
        assert!(!view.same_snapshot(&original, &current));
        let observed = current.clone();
        current["skill_groups_available"] = json!(true);
        assert!(!view.same_snapshot(&observed, &current));
        let grouped = current.clone();
        current["search_locale"] = json!("tr");
        assert!(!view.same_snapshot(&grouped, &current));
    }

    #[test]
    fn stall_inventory_suppresses_renewals_and_delivers_source_or_rule_changes() {
        let view: View = serde_json::from_value(json!({"topic":"stall_inventory","character":1,
            "filter":{"q":"tonic","sort":"quantity","descending":true}})).unwrap();
        assert!(view.valid());
        let initial = json!({"live":true,"at":11,"report_at":10,"rules_at":null,"rows":[]});
        let mut renewal = initial.clone();
        renewal["at"] = json!(12);
        assert!(view.same_snapshot(&initial, &renewal));
        renewal["report_at"] = json!(12);
        assert!(!view.same_snapshot(&initial, &renewal));
        renewal["report_at"] = initial["report_at"].clone();
        renewal["rules_at"] = json!(10);
        assert!(!view.same_snapshot(&initial, &renewal));
        renewal["rules_at"] = Value::Null;
        renewal["live"] = json!(false);
        assert!(!view.same_snapshot(&initial, &renewal));
        let invalid: View = serde_json::from_value(json!({"topic":"stall_inventory","character":1,
            "filter":{"q":"x".repeat(121)}})).unwrap();
        assert!(!invalid.valid());
    }

    #[test]
    fn taxi_stream_suppresses_renewals_and_exposes_native_timer_changes() {
        let view = View::Taxi { character: 1 };
        let first = json!({"at":20,"received_at":20,"now":20,"fresh":true,"taxi_live":true,
            "observations":{"taxi":[{"name":"Guest","remaining":60}]}});
        let mut later = first.clone();
        later["received_at"] = json!(21);
        later["now"] = json!(21);
        assert!(view.same_snapshot(&first, &later));
        later["observations"]["taxi"][0]["remaining"] = json!(59);
        assert!(!view.same_snapshot(&first, &later));
        later["observations"] = first["observations"].clone();
        later.as_object_mut().unwrap().remove("taxi_live");
        assert!(!view.same_snapshot(&first, &later));
    }
}
