mod account;
mod activity;
mod quest_catalog;
mod pick_rules;
mod town_buy;
mod trade_items;
mod stall_rules;
mod saved_item_rules;
mod appearance;
mod admissions;
mod alerts;
mod auth;
mod chat;
mod combat;
mod commands;
mod console;
mod consignment;
mod containers;
mod db;
mod entitlements;
mod expiry_warnings;
mod feedback;
mod gold;
mod guild_storage;
mod history;
mod installations;
mod item_cards;
mod items;
mod live;
mod live_measurements;
mod locale;
mod map;
mod native_assets;
mod native_labels;
mod market;
mod notes;
mod onboarding;
mod organization;
mod overlays;
mod premium;
mod progress;
mod profile_settings;
mod reminders;
mod roster;
mod schedules;
mod sharing;
mod social;
mod telemetry;
mod world3d;
use axum::{
    Json, Router,
    body::Body,
    http::{HeaderValue, Request, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use serde_json::json;

async fn response_headers(req: Request<Body>, next: Next) -> Response {
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    response
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let bind = std::env::var("SROSTER_BIND").unwrap_or_else(|_| "127.0.0.1:8001".into());
    let origin = std::env::var("SROSTER_ORIGIN").unwrap_or_else(|_| "http://localhost:8000".into());
    let url = url::Url::parse(&origin)?;
    anyhow::ensure!(
        url.origin().ascii_serialization() == origin
            && (url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))),
        "Invalid public origin"
    );
    let db = std::env::var("SROSTER_DB").unwrap_or_else(|_| "sroster.sqlite3".into());
    let mut state = db::App::new(db.into(), origin)
        .await
        .map_err(|_| anyhow::anyhow!("Database initialization failed"))?;
    state.public_market_servers = market::configured_servers()?;
    state.discord = alerts::discord::configured()?;
    if state.discord.is_some() {
        tokio::spawn(alerts::discord::run(state.clone()));
    }
    state.push = alerts::push::configured()?;
    if state.push.is_some() {
        tokio::spawn(alerts::push::run(state.clone()));
    }
    state.telegram = alerts::telegram::configured()?;
    if state.telegram.is_some() {
        tokio::spawn(alerts::telegram::run(state.clone()));
    }
    state.feedback = feedback::Config::configured()?;
    state.terrain = map::terrain::Terrain::configured()?;
    state.monster_spawns = map::spawn_catalog::Catalog::configured()?;
    state.job_routes = map::native::job::Planner::configured()?;
    state.item_art = item_cards::art::Art::configured()?;
    state.native_assets = native_assets::Assets::configured()?;
    state.world3d = world3d::World3d::configured()?;
    if state.feedback.notices_enabled() {
        tokio::spawn(feedback::run(state.clone()));
    }
    tokio::spawn(clock(state.clone()));
    if state.job_routes.is_some() {
        tokio::spawn(map::native::job::run(state.clone()));
    }
    let app = router(state.clone());
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    if let Ok(address) = std::env::var("SROSTER_PUBLISHER_BIND") {
        let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(
            std::env::var("SROSTER_TLS_CERT")?,
            std::env::var("SROSTER_TLS_KEY")?,
        )
        .await?;
        let peer: std::net::IpAddr = std::env::var("SROSTER_PUBLISHER_PEER")?.parse()?;
        let publisher = publisher_routes()
            .with_state(state)
            .layer(middleware::from_fn(
                move |axum::extract::ConnectInfo(remote): axum::extract::ConnectInfo<
                    std::net::SocketAddr,
                >,
                      req: Request<Body>,
                      next: Next| async move {
                    if remote.ip() != peer {
                        return axum::response::IntoResponse::into_response(
                            axum::http::StatusCode::FORBIDDEN,
                        );
                    }
                    next.run(req).await
                },
            ));
        let tls_server = axum_server::bind_rustls(address.parse::<std::net::SocketAddr>()?, tls)
            .serve(publisher.into_make_service_with_connect_info::<std::net::SocketAddr>());
        tokio::try_join!(async move { axum::serve(listener, app).await }, tls_server)?;
    } else {
        axum::serve(listener, app).await?;
    }
    Ok(())
}

async fn clock(app: db::App) {
    let mut timer = tokio::time::interval(std::time::Duration::from_secs(5));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut next_prune = 0;
    loop {
        timer.tick().await;
        let now = chrono::Utc::now().timestamp();
        if now >= next_prune {
            if app
                .db(move |db| {
                    gold::prune(db, now)?;
                    history::ping::prune(db, now)?;
                    map::events::prune(db, now)?;
                    map::monsters::prune(db, now)?;
                    db.execute("DELETE FROM item_picture_links WHERE expires_at<=?1", [now])?;
                    db.execute("DELETE FROM live_inventory_leases WHERE report_at<?1", [now - telemetry::REPORT_CLOCK_SKEW])?;
                    db.execute("DELETE FROM live_inventory_frames WHERE report_at<?1", [now - telemetry::REPORT_CLOCK_SKEW])?;
                    db.execute("DELETE FROM oidc_deletion_attempts WHERE expires<=?1", [now])?;
                    db.execute("DELETE FROM account_deletion_proofs WHERE expires<=?1", [now])?;
                    alerts::discord::prune(db, now)?;
                    alerts::push::prune(db, now)?;
                    alerts::telegram::prune(db, now)?;
                    chat::prune(db, now)?;
                    chat::outgoing::prune(db, now)?;
                    console::native_log::prune(db, now)?;
                    world3d::scene::prune(db, now)?;
                    Ok(())
                })
                .await
                .is_ok()
            {
                next_prune = now + 300;
            } else {
                eprintln!("Retention check unavailable.");
            }
        }
        match app.db(move |db| alerts::presence::tick(db, now)).await {
            Ok(true) => app.notify(),
            Ok(false) => (),
            Err(_) => eprintln!("Character availability check unavailable."),
        }
        match app.db(move |db| reminders::tick(db, now)).await {
            Ok(changed) if changed > 0 => {
                let _ = app.view_changes.send(live::Change::ReminderInbox(None));
            }
            Ok(_) => (),
            Err(_) => eprintln!("Reminder check unavailable."),
        }
        match app.db(move |db| schedules::tick(db, now)).await {
            Ok(changes) => changes.notify(&app),
            Err(_) => eprintln!("Schedule check unavailable."),
        }
    }
}

fn router(state: db::App) -> Router {
    Router::new()
        .route("/healthz", get(|| async { Json(json!({"status":"ok"})) }))
        .route("/auth/login", get(auth::login))
        .route("/auth/callback", get(auth::callback))
        .route("/auth/logout", post(auth::logout))
        .route("/api/session", get(auth::session))
        .route("/api/feedback", post(feedback::submit).layer(axum::extract::DefaultBodyLimit::max(32768)))
        .route("/api/feedback/info", get(feedback::info))
        .route("/api/feedback/review", get(feedback::inbox))
        .route("/api/feedback/review/{id}", get(feedback::detail))
        .route("/api/session/lock/setup", post(auth::dashboard_lock::setup))
        .route("/api/session/lock", post(auth::dashboard_lock::lock))
        .route("/api/session/unlock", post(auth::dashboard_lock::unlock))
        .route(
            "/api/session/lock/remove",
            post(auth::dashboard_lock::remove),
        )
        .route(
            "/api/installations",
            get(installations::list).post(installations::create),
        )
        .route(
            "/api/installations/{id}/revoke",
            post(installations::revoke),
        )
        .route(
            "/api/installations/{id}/rotation",
            post(installations::rotate).delete(installations::cancel_rotation),
        )
        .route(
            "/api/grants",
            get(sharing::list_grants).post(sharing::grant),
        )
        .route("/api/grants/{id}/revoke", post(sharing::revoke_grant))
        .route("/api/grants/recipient", post(sharing::recipients::review))
        .route(
            "/api/characters/{id}/links",
            get(sharing::list_links).post(sharing::issue_link),
        )
        .route("/api/characters/{id}/chat", get(chat::inbox))
        .route("/api/characters/{id}/chat/pairing", axum::routing::put(chat::save_pairing))
        .route("/api/characters/{id}/chat/outgoing", get(chat::outgoing::status).post(chat::outgoing::queue))
        .route("/api/links/{id}/revoke", post(sharing::revoke_link))
        .route(
            "/api/characters/{id}/picture-links",
            get(item_cards::links::list),
        )
        .route(
            "/api/characters/{id}/cards/{source}/{item}/links",
            post(item_cards::links::issue),
        )
        .route(
            "/api/picture-links/{id}",
            axum::routing::put(item_cards::links::update).delete(item_cards::links::revoke),
        )
        .route(
            "/api/public/item-pictures/{file}",
            get(item_cards::links::public),
        )
        .route(
            "/api/links/{id}/sections/{section}",
            axum::routing::put(sharing::set_link_section),
        )
        .route("/api/public/profile", get(sharing::public_profile))
        .route("/api/public/profile/live", get(sharing::public_live::upgrade))
        .route("/api/public/profile/icons/{key}", get(sharing::public_profile_icon))
        .merge(publisher_routes())
        .route(
            "/api/alerts/settings",
            get(alerts::settings).put(alerts::save),
        )
        .route("/api/alerts", get(alerts::inbox))
        .route("/api/alerts/groups", get(alerts::groups::list))
        .route("/api/alerts/groups/{id}/{kind}", axum::routing::put(alerts::groups::set))
        .route("/api/alerts/quiet-hours", get(alerts::quiet::get).put(alerts::quiet::save))
        .route(
            "/api/alerts/discord",
            get(alerts::discord::settings).put(alerts::discord::save).delete(alerts::discord::remove),
        )
        .route("/api/alerts/discord/test", post(alerts::discord::test_delivery))
        .route("/api/alerts/push", get(alerts::push::devices).post(alerts::push::register))
        .route("/api/alerts/push/reset", post(alerts::push::reset_browser))
        .route("/api/alerts/push/{id}", axum::routing::delete(alerts::push::remove))
        .route("/api/alerts/push/{id}/test", post(alerts::push::test_delivery))
        .route("/api/alerts/telegram", get(alerts::telegram::settings).put(alerts::telegram::save).delete(alerts::telegram::disconnect))
        .route("/api/alerts/telegram/link", post(alerts::telegram::link))
        .route("/api/alerts/telegram/test", post(alerts::telegram::test_delivery))
        .route("/api/alerts/telegram/webhook", post(alerts::telegram::webhook)
            .layer(axum::extract::DefaultBodyLimit::max(32 * 1024)))
        .route("/api/alerts/{id}/read", post(alerts::read))
        .route("/api/alerts/read-all", post(alerts::read_all))
        .route("/api/alerts/test", post(alerts::test_delivery))
        .route("/api/notifications", get(reminders::notifications))
        .route("/api/notifications/read", post(reminders::mark_read))
        .route("/api/notes/characters", get(roster::character_choices))
        .route("/api/notes", get(notes::list))
        .route(
            "/api/notes/{id}",
            get(notes::detail).put(notes::save).patch(notes::complete).delete(notes::remove),
        )
        .route("/api/overlay", get(overlays::manage).put(overlays::save))
        .route("/api/overlay/links", post(overlays::issue))
        .route("/api/overlay/revoke", post(overlays::revoke))
        .route("/api/overlay/session", post(overlays::reset))
        .route("/api/overlay/preview", get(overlays::preview))
        .route("/api/overlay/preview/icons/{key}", get(overlays::preview_icon))
        .route(
            "/api/overlay/preview/samples",
            post(overlays::samples::start),
        )
        .route("/api/public/stream", get(overlays::public))
        .route("/api/public/stream/live", get(overlays::live::upgrade))
        .route("/api/public/stream/icons/{key}", get(overlays::public_icon))
        .route("/api/schedules", get(schedules::list))
        .route("/api/schedules/preview", post(schedules::preview))
        .route("/api/grants/received", get(sharing::received::list))
        .route("/api/account/sessions", get(auth::sessions::list))
        .route(
            "/api/account/friend-code",
            post(account::replace_friend_code),
        )
        .route(
            "/api/account/sessions/others",
            axum::routing::delete(auth::sessions::end_others),
        )
        .route(
            "/api/account/sessions/{id}",
            axum::routing::delete(auth::sessions::end_one),
        )
        .route("/api/account/export", get(account::export::download))
        .route(
            "/api/account/delete/verify",
            get(auth::deletion::status).post(auth::deletion::start),
        )
        .route("/api/account/delete", post(account::deletion::remove))
        .route("/api/account/characters", get(account::characters::list))
        .route("/api/account/characters/delete", post(account::characters::remove))
        .route(
            "/api/account/profile",
            get(account::profile).put(account::rename),
        )
        .route(
            "/api/admissions",
            get(admissions::list).put(admissions::policy),
        )
        .route("/api/admissions/review-count", get(admissions::review_count))
        .route(
            "/api/admissions/{id}",
            axum::routing::put(admissions::decide),
        )
        .route("/api/schedules/{id}/receipts", get(schedules::receipts))
        .route(
            "/api/schedules/{id}",
            axum::routing::put(schedules::save).patch(schedules::set_enabled).delete(schedules::remove),
        )
        .route(
            "/api/roster/layouts",
            get(organization::layouts::get).put(organization::layouts::save),
        )
        .route("/api/roster/layouts/placement-preview", post(organization::layouts::preview))
        .route("/api/history/gold", get(gold::history))
        .route("/api/history/gold/today", get(gold::today))
        .route("/api/preferences/overview-layouts", get(organization::overviews::get).put(organization::overviews::save))
        .route("/api/preferences/overview-layouts/placement-preview", post(organization::overviews::preview))
        .route("/api/preferences/chat", get(chat::preferences::get).put(chat::preferences::save))
        .route("/api/layout-gallery", get(organization::gallery::browse).post(organization::gallery::publish))
        .route("/api/layout-gallery/live", get(organization::gallery::live::browse))
        .route("/api/layout-gallery/publication/live", get(organization::gallery::live::publication))
        .route("/api/layout-gallery/mine", get(organization::gallery::mine))
        .route("/api/layout-gallery/preview", get(organization::gallery::preview))
        .route("/api/layout-gallery/{id}", get(organization::gallery::detail)
            .put(organization::gallery::edit).delete(organization::gallery::withdraw))
        .route("/api/layout-gallery/{id}/like", axum::routing::put(organization::gallery::like))
        .route("/api/layout-gallery/{id}/use", axum::routing::put(organization::gallery::adopt)
            .delete(organization::gallery::stop_using))
        .route(
            "/api/preferences/appearance",
            get(appearance::get).put(appearance::save),
        )
        .route("/api/preferences/expiry-warnings", get(expiry_warnings::get).put(expiry_warnings::save))
        .route("/api/preferences/viewer3d", get(world3d::preferences::get).put(world3d::preferences::save))
        .route("/api/preferences/viewer3d/reset", post(world3d::preferences::reset))
        .route("/api/preferences/next-steps", get(onboarding::get))
        .route("/api/preferences/next-steps/dismiss", post(onboarding::dismiss))
        .route(
            "/api/preferences/gold",
            get(gold::preferences::get).put(gold::preferences::save),
        )
        .route("/api/history/guild-storage", get(guild_storage::list))
        .route("/api/history/summary", get(progress::daily))
        .route("/api/history/summary/live", get(progress::live::upgrade))
        .route("/api/preferences/console", get(console::preferences::get).put(console::preferences::save))
        .route("/api/console", get(console::list))
        .route("/api/console/live", get(console::upgrade))
        .route("/api/console/chat", get(chat::console::inbox))
        .route("/api/console/uniques", get(console::uniques))
        .route("/api/history", get(history::list))
        .route("/api/history/deaths/{event}/recap", get(history::death_recap::detail))
        .route(
            "/api/history/marks",
            get(history::marks::list).post(history::marks::create),
        )
        .route(
            "/api/history/marks/{id}",
            axum::routing::delete(history::marks::remove),
        )
        .route("/api/items", get(items::search))
        .route("/api/items/live", get(items::live::upgrade))
        .route("/api/public/market", get(market::browse))
        .route("/api/public/market/live", get(market::live::upgrade))
        .route("/api/public/market/icons/{key}", get(market::public_icon))
        .route(
            "/api/characters/{id}/stall",
            get(market::detail).put(market::publish),
        )
        .route("/api/party", get(roster::party))
        .route("/api/character-choices", get(roster::character_choices))
        .route("/api/party/training", get(roster::training))
        .route("/api/party/town-returns", get(roster::town_returns))
        .route("/api/commands/batch", post(commands::batch::queue))
        .route("/api/commands/receipts", get(commands::batch::receipts))
        .route("/api/roster/summary-preferences", get(organization::summary::get).put(organization::summary::save))
        .route(
            "/api/roster/columns",
            get(organization::columns::get).put(organization::columns::save),
        )
        .route(
            "/api/roster/organization",
            get(organization::get).put(organization::save),
        )
        .route("/api/characters/{id}", get(roster::detail))
        .route("/api/characters/{id}/overview-metrics", get(progress::overview))
        .route("/api/characters/{id}/recent-events", get(history::recent::get))
        .route(
            "/api/characters/{id}/statistics",
            get(history::statistics::series),
        )
        .route("/api/characters/{id}/protection", get(profile_settings::protection))
        .route("/api/characters/{id}/attack", get(profile_settings::attack))
        .route("/api/characters/{id}/town", get(profile_settings::town))
        .route("/api/characters/{id}/town-buy", get(town_buy::get))
        .route("/api/characters/{id}/pick_filter", get(profile_settings::pick_filter))
        .route("/api/characters/{id}/pick-rules", get(pick_rules::get))
        .route("/api/characters/{id}/pick-rules/ez", get(pick_rules::ez::get).post(pick_rules::ez::preview))
        .route("/api/characters/{id}/party", get(profile_settings::party))
        .route("/api/characters/{id}/training", get(profile_settings::training_settings))
        .route("/api/characters/{id}/training/area-map", get(profile_settings::area_map::get))
        .route("/api/characters/{id}/training/area-map/terrain", get(map::terrain::training_list))
        .route("/api/characters/{id}/training/area-map/terrain/{tile}", get(map::terrain::training_image))
        .route("/api/characters/{id}/training/flowers/{slot}/terrain", get(map::terrain::flower_list))
        .route("/api/characters/{id}/training/flowers/{slot}/terrain/{tile}", get(map::terrain::flower_image))
        .route("/api/characters/{id}/training/monster-areas", get(map::monsters::get))
        .route("/api/characters/{id}/training/monster-areas/terrain", get(map::terrain::monster_list))
        .route("/api/characters/{id}/training/monster-areas/terrain/{tile}", get(map::terrain::monster_image))
        .route("/api/characters/{id}/training/coordinates", post(profile_settings::training::coordinate_preview))
        .route("/api/characters/{id}/trace", get(profile_settings::trace))
        .route("/api/characters/{id}/auto_configure", get(profile_settings::auto_configure))
        .route("/api/characters/{id}/bot_notifications", get(profile_settings::bot_notifications))
        .route("/api/characters/{id}/pet", get(profile_settings::pet))
        .route("/api/characters/{id}/quest_options", get(profile_settings::quest_options))
        .route("/api/characters/{id}/trade_options", get(profile_settings::trade_options))
        .route("/api/characters/{id}/stall_options", get(profile_settings::stall_options))
        .route("/api/characters/{id}/exchange", get(profile_settings::exchange))
        .route("/api/characters/{id}/academy", get(profile_settings::academy))
        .route("/api/characters/{id}/guild", get(profile_settings::guild))
        .route("/api/characters/{id}/stall-rules", get(stall_rules::get))
        .route("/api/characters/{id}/stall-inventory", get(stall_rules::inventory::get))
        .route("/api/characters/{id}/consignment", get(consignment::get))
        .route("/api/characters/{id}/trade-items", get(trade_items::get))
        .route("/api/characters/{id}/containers", get(containers::list))
        .route("/api/map/preferences", get(map::preferences::get))
        .route("/api/map/preferences/events", axum::routing::put(map::events::set_preferences))
        .route("/api/map/preferences/idle", axum::routing::put(map::preferences::set_idle))
        .route("/api/characters/{id}/map/events", get(map::events::list))
        .route("/api/characters/{id}/map/terrain", get(map::terrain::list))
        .route("/api/characters/{id}/map/terrain/{tile}", get(map::terrain::image))
        .route("/api/characters/{id}/map/radar/{group}", get(map::radar::group))
        .route("/api/telemetry", get(live_measurements::get))
        .route("/api/telemetry/live", get(live_measurements::upgrade))
        .route("/api/characters/{id}/combat", get(combat::get))
        .route("/api/characters/{id}/combat/encounters", get(combat::archive))
        .route("/api/characters/{id}/combat/monsters", get(combat::monsters))
        .route("/api/characters/{id}/map/radar/request", post(map::radar::sampling::request))
        .route(
            "/api/map/preferences/{layer}",
            axum::routing::put(map::preferences::set),
        )
        .route("/api/characters/{id}/nearby", get(map::nearby))
        .route("/api/characters/{id}/3d/consent", get(world3d::consent::status).post(world3d::consent::grant))
        .route("/api/characters/{id}/3d/scene", get(world3d::scene::get))
        .route("/api/characters/{id}/3d/live", post(world3d::scene::heartbeat))
        .route("/api/characters/{id}/3d/assets/status", get(world3d::assets::status))
        .route("/api/characters/{id}/3d/assets/want", post(world3d::assets::want))
        .route("/api/characters/{id}/3d/assets/region/{region}", get(world3d::assets::region))
        .route("/api/characters/{id}/3d/assets/blob/{kind}/{*key}", get(world3d::assets::blob))
        .route("/api/characters/{id}/social", get(social::get))
        .route("/api/characters/{id}/activity", get(activity::get))
        .route("/api/characters/{id}/quest-catalog", get(quest_catalog::get))
        .route("/api/characters/{id}/alchemy", get(commands::alchemy::summary))
        .route(
            "/api/characters/{id}/cards/{source}/{item}",
            get(item_cards::get),
        )    .route(
            "/api/characters/{id}/cards/{source}/{item}/picture",
            get(item_cards::picture),
        )
        .route("/api/characters/{id}/item-icons/{model}", get(item_cards::art::image))
        .route(
            "/api/characters/{id}/routes",
            get(map::scripts::list)
                .post(map::scripts::save)
                .layer(axum::extract::DefaultBodyLimit::max(96 * 1024)),
        )
        .route(
            "/api/characters/{id}/routes/{script_id}",
            get(map::scripts::load).delete(map::scripts::remove),
        )
        .route(
            "/api/characters/{id}/routes/preview",
            post(map::routes::preview).layer(axum::extract::DefaultBodyLimit::max(96 * 1024)),
        )
        .route(
            "/api/characters/{id}/routes/reverse",
            post(map::scripts::reverse).layer(axum::extract::DefaultBodyLimit::max(96 * 1024)),
        )
        .route("/api/characters/{id}/routes/draft", post(map::routes::draft))
        .route("/api/live", get(live::upgrade))
        .route(
            "/api/characters/{id}/routes/calculate",
            post(map::native::queue),
        )
        .route("/api/characters/{id}/routes/capabilities", get(map::native::capabilities))
        .route(
            "/api/characters/{id}/routes/calculations/{request}",
            get(map::native::status),
        )
        .route(
            "/api/characters/{id}/routes/calculations/{request}/terrain/{leg}/{waypoint}",
            get(map::terrain::route_list),
        )
        .route(
            "/api/characters/{id}/routes/calculations/{request}/terrain/{leg}/{waypoint}/{tile}",
            get(map::terrain::route_image),
        )
        .route(
            "/api/characters/{id}/commands",
            get(commands::list).post(commands::queue),
        )
        .route("/api/characters/{id}/matching-password", post(commands::matching_password::queue)
            .layer(axum::extract::DefaultBodyLimit::max(4096)))
        .with_state(state)
        .layer(middleware::from_fn(response_headers))
}

fn publisher_routes() -> Router<db::App> {
    publisher_posts().route("/v1/telemetry/socket", get(live::publisher::upgrade))
}

fn publisher_posts() -> Router<db::App> {
    Router::new()
        .route(
            "/v1/containers",
            post(containers::ingest).layer(axum::extract::DefaultBodyLimit::max(1_048_576)),
        )
        .route("/v1/map/radar/next", post(map::radar::sampling::next))
        .route("/v1/telemetry/live", post(live_measurements::ingest).layer(axum::extract::DefaultBodyLimit::max(32 * 1024)))
        .route("/v1/telemetry/combat", post(combat::ingest).layer(axum::extract::DefaultBodyLimit::max(combat::PAYLOAD_LIMIT)))
        .route("/v1/telemetry/console", post(console::native_log::ingest).layer(axum::extract::DefaultBodyLimit::max(32 * 1024)))
        .route("/v1/telemetry/inventory", post(containers::live::ingest).layer(axum::extract::DefaultBodyLimit::max(262_144)))
        .route("/v1/telemetry/consignment", post(consignment::ingest).layer(axum::extract::DefaultBodyLimit::max(256 * 1024)))
        .route("/v1/telemetry/stall", post(market::ingest_native).layer(axum::extract::DefaultBodyLimit::max(256 * 1024)))
        .route("/v1/map/radar/result",
            post(map::radar::sampling::result).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)))
        .route(
            "/v1/map",
            post(map::ingest).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)),
        )
        .route(
            "/v1/events",
            post(history::ingest).layer(axum::extract::DefaultBodyLimit::max(128 * 1024)),
        )
        .route("/v1/social", post(social::ingest).layer(axum::extract::DefaultBodyLimit::max(262144)))
        .route(
            "/v1/stall",
            post(market::ingest).layer(axum::extract::DefaultBodyLimit::max(262144)),
        )
        .route("/v1/protection", post(profile_settings::ingest_protection))
        .route("/v1/attack", post(profile_settings::ingest_attack).layer(axum::extract::DefaultBodyLimit::max(1_048_576)))
        .route("/v1/town", post(profile_settings::ingest_town))
        .route("/v1/town-buy", post(town_buy::ingest).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/v1/pick_filter", post(profile_settings::ingest_pick_filter))
        .route("/v1/pick-rules", post(pick_rules::ingest).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/v1/pick-rules/shared", post(pick_rules::ingest_shared).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/v1/party", post(profile_settings::ingest_party))
        .route("/v1/training", post(profile_settings::ingest_training).layer(axum::extract::DefaultBodyLimit::max(256 * 1024)))
        .route("/v1/trace", post(profile_settings::ingest_trace))
        .route("/v1/auto_configure", post(profile_settings::ingest_auto_configure))
        .route("/v1/bot_notifications", post(profile_settings::ingest_bot_notifications))
        .route("/v1/pet", post(profile_settings::ingest_pet))
        .route("/v1/quest_options", post(profile_settings::ingest_quest_options))
        .route("/v1/trade_options", post(profile_settings::ingest_trade_options))
        .route("/v1/stall_options", post(profile_settings::ingest_stall_options))
        .route("/v1/exchange", post(profile_settings::ingest_exchange))
        .route("/v1/academy", post(profile_settings::ingest_academy))
        .route("/v1/guild", post(profile_settings::ingest_guild))
        .route("/v1/stall-rules", post(stall_rules::ingest).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/v1/trade-items", post(trade_items::ingest).layer(axum::extract::DefaultBodyLimit::max(4 * 1024 * 1024)))
        .route("/v1/quest-catalog", post(quest_catalog::ingest).layer(axum::extract::DefaultBodyLimit::max(4 * 1024 * 1024)))
        .route("/v1/quest-rules", post(quest_catalog::rules::ingest).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/v1/report", post(telemetry::ingest))
        .route("/v1/native-assets/next", post(native_assets::next))
        .route("/v1/native-assets/result", post(native_assets::finish)
            .layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)))
        .route("/v1/3d/live/next", post(world3d::scene::publisher_next))
        .route("/v1/3d/frame", post(world3d::scene::publisher_frame)
            .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)))
        .route("/v1/3d/assets/next", post(world3d::assets::publisher_next))
        .route("/v1/3d/assets/result", post(world3d::assets::publisher_result)
            .layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)))
        .route("/v1/chat/binding", post(chat::publisher_binding))
        .route("/v1/chat/messages", post(chat::ingest))
        .route("/v1/chat/send/next", post(chat::outgoing::next))
        .route("/v1/chat/send/{id}/authorize", post(chat::outgoing::authorize))
        .route("/v1/chat/send/{id}/ack", post(chat::outgoing::ack))
        .route("/v1/commands/next", post(commands::next).layer(middleware::from_fn(response_headers)))
        .route("/v1/commands/{id}/authorize", post(commands::authorize).layer(middleware::from_fn(response_headers)))
        .route("/v1/commands/{id}/ack", post(commands::ack))
        .route("/v1/routes/next", post(map::native::next))
        .route(
            "/v1/routes/{id}/result",
            post(map::native::finish).layer(axum::extract::DefaultBodyLimit::max(96 * 1024)),
        )
        .layer(axum::extract::DefaultBodyLimit::max(65536))
}

#[cfg(test)]
mod tests;
