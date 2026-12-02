use super::Result;
use rusqlite::Transaction;

// Work under the initialization transaction with foreign keys disabled. Child
// tables keep their original IDs while the two action constraints are rebuilt.
pub(super) fn stage(tx: &Transaction, version: i64) -> Result<(bool, bool)> {
    if version >= 116 {
        return Ok((false, false));
    }
    let commands = tx
        .prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='gameplay_commands'")?
        .exists([])?;
    let schedules = version < 2
        && tx
            .prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='schedules'")?
            .exists([])?;
    if commands {
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS cancel_commands_on_browser_withdrawal;
            CREATE TEMP TABLE prior_commands AS SELECT rowid AS position,* FROM gameplay_commands;
            DROP TABLE gameplay_commands;",
        )?;
        if !tx
            .prepare("SELECT 1 FROM pragma_table_info('prior_commands') WHERE name='parameters'")?
            .exists([])?
        {
            tx.execute_batch(
                "ALTER TABLE prior_commands ADD COLUMN parameters TEXT NOT NULL DEFAULT '{}';",
            )?;
        }
        if !tx
            .prepare("SELECT 1 FROM pragma_table_info('prior_commands') WHERE name='arrival_observed'")?
            .exists([])?
        {
            tx.execute_batch(
                "ALTER TABLE prior_commands ADD COLUMN arrival_observed INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
    }
    if schedules {
        tx.execute_batch(
            "CREATE TEMP TABLE prior_schedules AS SELECT * FROM schedules; DROP TABLE schedules;",
        )?;
    }
    Ok((commands, schedules))
}

pub(super) fn restore(tx: &Transaction, staged: (bool, bool)) -> Result<()> {
    if staged.0 {
        // Only new commands capture the character's current account. Historical
        // account associations and owner-only receipts must survive unchanged.
        let trigger: String = tx.query_row(
            "SELECT sql FROM sqlite_schema WHERE type='trigger' AND name='capture_command_account'",
            [],
            |r| r.get(0),
        )?;
        tx.execute_batch("DROP TRIGGER capture_command_account;
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,parameters,status,created,expires,completed,arrival_observed)
            SELECT position,id,request_id,actor,target,installation,action,parameters,status,created,expires,completed,arrival_observed FROM prior_commands;
            DROP TABLE prior_commands;")?;
        tx.execute_batch(&trigger)?;
    }
    if staged.1 {
        tx.execute_batch("INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at,last_at,last_count)
            SELECT id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at,last_at,last_count FROM prior_schedules;
            DROP TABLE prior_schedules;")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::db::initialize;
    use rusqlite::Connection;

    #[test]
    fn pre_parameter_rows_upgrade_without_inventing_account_attribution() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../schema.sql")).unwrap();
        db.execute_batch("DROP TRIGGER capture_command_account; DROP TABLE command_accounts;
            ALTER TABLE gameplay_commands DROP COLUMN parameters;
            INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,1,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
            VALUES(87,'old','req',1,1,1,'start_bot','done',0,60); PRAGMA user_version=0;").unwrap();
        initialize(&mut db).unwrap();
        let old: (i64, String) = db
            .query_row(
                "SELECT rowid,parameters FROM gameplay_commands WHERE id='old'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(old, (87, "{}".to_string()));
        assert!(
            !db.prepare("SELECT 1 FROM command_accounts")
                .unwrap()
                .exists([])
                .unwrap()
        );
    }

    #[test]
    fn version_101_preserves_dispatched_receipts_and_allows_guild_donations() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("../schema.sql").replace(",'donate_guild_gp'", "").replace(",'invite_guild_member'", "")).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,1,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
            VALUES(105,'previous','req',1,1,1,'set_guild','dispatched',0,60);
            PRAGMA user_version=101;").unwrap();
        initialize(&mut db).unwrap();
        let previous = db.query_row("SELECT g.rowid,g.status,a.account FROM gameplay_commands g
            JOIN command_accounts a ON a.command=g.id WHERE g.id='previous'", [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).unwrap();
        assert_eq!(previous, (105, "dispatched".into(), 1));
        db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('donation','req-donation',1,1,1,'donate_guild_gp','queued',0,60);").unwrap();
        assert_eq!(db.query_row("SELECT account FROM command_accounts WHERE command='donation'",
            [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn version_102_keeps_a_guild_donation_receipt_and_admits_invites() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(&include_str!("../schema.sql").replace(",'invite_guild_member'", "")).unwrap();
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,1,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
            VALUES(118,'donation','req',1,1,1,'donate_guild_gp','done',0,60);
            PRAGMA user_version=102;").unwrap();
        initialize(&mut db).unwrap();
        let stored = db.query_row("SELECT g.rowid,g.status,a.account FROM gameplay_commands g
            JOIN command_accounts a ON a.command=g.id WHERE g.id='donation'", [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).unwrap();
        assert_eq!(stored, (118, "done".into(), 1));
        db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('invite','req-invite',1,1,1,'invite_guild_member','queued',0,60);").unwrap();
    }

    #[test]
    fn upgrading_keeps_queue_order_schedule_links_and_original_accounts() {
        for version in [1, 2, 3, 4, 5, 6, 19, 20, 21, 23, 24, 25, 31, 32, 33, 34, 35, 36, 37, 44, 46, 54, 55, 57, 58, 59, 60, 61] {
            check_command_upgrade(version);
        }
    }

    fn check_command_upgrade(version: i64) {
        let mut db = Connection::open_in_memory().unwrap();
        let schema = include_str!("../schema.sql")
            .replace(",'set_trade_options'", "")
            .replace(",'edit_trade_items'", "")
            .replace(",'set_stall_options'", "")
            .replace(",'edit_stall_rules'", "")
            .replace(",'set_exchange'", "")
            .replace(",'edit_quest_rules'", "")
            .replace(",'set_quest_options'", "")
            .replace(",'set_pet'", "")
            .replace(",'edit_training_flowers'", "");
        let schema = if version < 61 { schema.replace(",'edit_town_buy'", "") } else { schema };
        let schema = if version < 60 { schema.replace(",'restore_profile_backup'", "") } else { schema };
        let schema = if version < 59 { schema.replace(",'edit_pick_rules'", "") } else { schema };
        let schema = if version < 58 { schema.replace(",'edit_training_condition'", "") } else { schema };
        let schema = if version < 56 { schema.replace(",'set_pick_filter'", "") } else { schema };
        let schema = if version < 55 { schema.replace(",'set_bot_notifications'", "") } else { schema };
        let schema = if version < 47 { schema.replace(",'set_auto_configure'", "") } else { schema };
        let schema = if version < 45 { schema.replace(",'set_trace'", "") } else { schema };
        let schema = if version < 37 { schema.replace(",'assign_training_script'", "") } else { schema };
        let schema = if version < 36 { schema.replace(",'edit_training_area'", "") } else { schema };
        let schema = if version < 35 { schema.replace(",'set_training'", "") } else { schema };
        let schema = if version < 34 { schema.replace(",'set_party'", "") } else { schema };
        let schema = if version < 33 { schema.replace(",'set_town'", "") } else { schema };
        let schema = if version < 32 { schema.replace(",'set_attack'", "") } else { schema };
        let schema = if version < 26 { schema.replace(",'set_protection'", "") } else { schema };
        let schema = if version < 25 { schema.replace(",'set_auto_mastery'", "") } else { schema };
        let schema = if version < 24 { schema.replace(",'add_alchemy_plus','start_alchemy','stop_alchemy','clear_alchemy_queue'", "") } else { schema };
        let schema = if version < 22 { schema.replace(",'start_trade','stop_trade'", "") } else { schema };
        let schema = if version < 21 { schema.replace(",'leave_party','job_suit_on','job_suit_off'", "") } else { schema };
        let schema = if version < 20 { schema.replace(",'reverse_return'", "") } else { schema };
        let schema = if version < 7 { schema.replace(",'start_trace','stop_trace'", "") } else { schema };
        let schema = if version < 6 { schema.replace(",'set_training_area'", "") } else { schema };
        let schema = if version < 5 { schema.replace(",'set_profile'", "") } else { schema };
        let schema = if version < 3 { schema.replace(",'sort_inventory'", "") } else { schema };
        db.execute_batch(&schema).unwrap();
        db.execute_batch("ALTER TABLE training_frames DROP COLUMN flowers;
            ALTER TABLE training_frames DROP COLUMN flower_revision;").unwrap();
        if version < 61 {
            db.execute_batch("DROP TABLE town_buy_frames;").unwrap();
        }
        if version < 55 {
            db.execute_batch("DROP TABLE bot_notification_frames;").unwrap();
        }
        if version < 56 {
            db.execute_batch("DROP TABLE pick_filter_frames;").unwrap();
        }
        if version < 58 {
            db.execute_batch("ALTER TABLE training_frames DROP COLUMN conditions;
                ALTER TABLE training_frames DROP COLUMN condition_revision;").unwrap();
        }
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','code');
            INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',13,1),(2,'Legion',14,1);
            INSERT INTO sroster_character(id,name,server,owner_id,account_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,1,CURRENT_TIMESTAMP,1,'{}','[]');
            INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,parameters,status,created,expires)
            VALUES(73,'scoped','req-1',1,1,1,'set_training_radius','{\"radius\":40}','done',0,60),
            (92,'historical','req-2',1,1,1,'start_bot','{}','done',0,60);
            DELETE FROM command_accounts WHERE command='historical';
            UPDATE sroster_character SET account_id=2;
            INSERT INTO schedules VALUES('daily',1,1,'start_bot',600,127,'UTC',1,4,36000,10,1);
            INSERT INTO schedule_commands VALUES('daily','scoped');").unwrap();
        db.pragma_update(None, "user_version", version).unwrap();
        if version >= 19 {
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-trace','req-4',1,1,1,'stop_trace','queued',0,60);").unwrap();
        }
        if version >= 20 {
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-reverse','req-6',1,1,1,'reverse_return','done',0,60);").unwrap();
        }
        if version == 21 {
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-leave','req-10',1,1,1,'leave_party','done',0,60),
                      ('previous-suit','req-11',1,1,1,'job_suit_on','dispatched',0,60);").unwrap();
        }
        if version >= 23 {
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-trade','req-14',1,1,1,'start_trade','done',0,60);").unwrap();
        }
        if version == 24 {
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-alchemy','req-16',1,1,1,'add_alchemy_plus','dispatched',0,60);").unwrap();
        }
        if version == 25 {
            db.execute_batch("ALTER TABLE protection_frames DROP COLUMN revision;
                INSERT INTO protection_frames VALUES(1,1,2,'Hunt',1,'{\"UseHP\":true}');
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-mastery','req-18',1,1,1,'set_auto_mastery','dispatched',0,60);").unwrap();
        }
        if version == 32 {
            db.execute_batch("DROP TABLE town_frames;
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-attack','req-21',1,1,1,'set_attack','done',0,60);
                INSERT INTO attack_frames VALUES(1,1,2,'Hunt',1,'{}',NULL);").unwrap();
        }
        if version == 33 {
            db.execute_batch("DROP TABLE party_settings_frames;
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-town','req-24',1,1,1,'set_town','done',0,60);
                INSERT INTO town_frames VALUES(1,1,2,'Hunt',1,'{}',NULL);").unwrap();
        }
        if version == 34 {
            db.execute_batch("DROP TABLE training_frames;
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-party','req-26',1,1,1,'set_party','done',0,60);
                INSERT INTO party_settings_frames VALUES(1,1,2,'Hunt',1,'{}',NULL);").unwrap();
        }
        if version == 35 {
            db.execute_batch("ALTER TABLE training_frames DROP COLUMN area_revision;
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-training','req-28',1,1,1,'set_training','done',0,60);
                INSERT INTO training_frames(character,installation,account,profile,at,settings,revision,areas)
                VALUES(1,1,2,'Hunt',1,'{}',NULL,'[]');").unwrap();
        }
        if version == 36 {
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('previous-training-area','req-30',1,1,1,'edit_training_area','done',0,60);
                INSERT INTO training_frames(character,installation,account,profile,at,settings,revision,areas,area_revision)
                VALUES(1,1,2,'Hunt',1,'{}',NULL,'[]','revision');").unwrap();
        }
        if version >= 37 {
            db.execute_batch("INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(150,'prior-script','req-31',1,1,1,'assign_training_script','dispatched',0,60);").unwrap();
        }
        if version == 44 {
            db.execute_batch("DROP TABLE trace_settings_frames;
                INSERT INTO native_console_log(character,owner,installation,account,at,category,kind,x,y)
                VALUES(1,1,1,2,1,'walking','walk',10,11);").unwrap();
        }
        if version == 46 {
            db.execute_batch("DROP TABLE auto_configure_frames;
                INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(160,'previous-trace-settings','req-33',1,1,1,'set_trace','dispatched',0,60);").unwrap();
        }
        if version == 54 {
            db.execute_batch("INSERT INTO auto_configure_frames VALUES(1,1,2,'Hunt',1,'{\"options.Auto Configure\":false}',NULL);
                INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(161,'previous-auto-configure','req-35',1,1,1,'set_auto_configure','dispatched',0,60);").unwrap();
        }
        if version == 55 {
            db.execute_batch("INSERT INTO bot_notification_frames VALUES(1,1,2,'Hunt',1,'{\"notification.Drop\":false}',NULL);
                INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(162,'previous-notifications','req-37',1,1,1,'set_bot_notifications','dispatched',0,60);").unwrap();
        }
        if version == 57 {
            db.execute_batch("INSERT INTO training_frames(character,installation,account,profile,at,settings,revision,areas,area_revision)
                VALUES(1,1,2,'Hunt',1,'{}',NULL,'[]','area-revision');
                INSERT INTO pick_rule_frames(character,installation,account,at,revision,rules) VALUES(1,1,2,1,'pick-revision','[]');
                INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(163,'previous-pick-filter','req-39',1,1,1,'set_pick_filter','dispatched',0,60);").unwrap();
        }
        if version == 58 {
            db.execute_batch("INSERT INTO training_frames(character,installation,account,profile,at,settings,conditions,condition_revision)
                VALUES(1,1,2,'Hunt',1,'{}','[]','condition-revision');
                INSERT INTO pick_rule_frames(character,installation,account,at,revision,rules) VALUES(1,1,2,1,'pick-revision','[]');
                INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(164,'previous-training-condition','req-41',1,1,1,'edit_training_condition','dispatched',0,60);").unwrap();
        }
        if version == 59 {
            db.execute_batch("INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(165,'previous-edit-pick-rules','req-43',1,1,1,'edit_pick_rules','queued',0,60);").unwrap();
        }
        if version == 60 {
            db.execute_batch("INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(166,'previous-profile-restore','req-45',1,1,1,'restore_profile_backup','dispatched',0,60);").unwrap();
        }
        if version == 61 {
            db.execute_batch("INSERT INTO town_buy_frames VALUES(1,1,2,1,'buy-revision','[]');
                INSERT INTO training_frames(character,installation,account,profile,at,settings)
                VALUES(1,1,2,'Hunt',1,'{}');
                INSERT INTO gameplay_commands(rowid,id,request_id,actor,target,installation,action,status,created,expires)
                VALUES(167,'previous-town-buy','req-47',1,1,1,'edit_town_buy','dispatched',0,60);").unwrap();
        }
        initialize(&mut db).unwrap();
        if version == 32 {
            let (status, account): (String, i64) = db.query_row(
                "SELECT g.status,f.account FROM gameplay_commands g JOIN attack_frames f ON f.character=g.target
                 WHERE g.id='previous-attack'", [], |r| Ok((r.get(0)?,r.get(1)?)),
            ).unwrap();
            assert_eq!((status, account), (String::from("done"), 2));
            assert!(!db.prepare("SELECT 1 FROM town_frames").unwrap().exists([]).unwrap());
        }
        if version == 33 {
            let (status, account): (String, i64) = db.query_row(
                "SELECT g.status,f.account FROM gameplay_commands g JOIN town_frames f ON f.character=g.target
                 WHERE g.id='previous-town'", [], |r| Ok((r.get(0)?,r.get(1)?)),
            ).unwrap();
            assert_eq!((status, account), (String::from("done"), 2));
            assert!(!db.prepare("SELECT 1 FROM party_settings_frames").unwrap().exists([]).unwrap());
        }
        if version == 34 {
            let (status, account): (String, i64) = db.query_row(
                "SELECT g.status,f.account FROM gameplay_commands g JOIN party_settings_frames f ON f.character=g.target
                 WHERE g.id='previous-party'", [], |r| Ok((r.get(0)?,r.get(1)?)),
            ).unwrap();
            assert_eq!((status, account), (String::from("done"), 2));
            assert!(!db.prepare("SELECT 1 FROM training_frames").unwrap().exists([]).unwrap());
        }
        if version == 35 {
            let previous: (String, i64, String, Option<String>) = db.query_row(
                "SELECT g.status,f.account,f.areas,f.area_revision FROM gameplay_commands g
                 JOIN training_frames f ON f.character=g.target WHERE g.id='previous-training'",
                [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)),
            ).unwrap();
            assert_eq!(previous, (String::from("done"), 2, String::from("[]"), None));
        }
        if version == 36 {
            let prior: (String, i64, String) = db.query_row(
                "SELECT g.status,f.account,f.area_revision FROM gameplay_commands g
                 JOIN training_frames f ON f.character=g.target WHERE g.id='previous-training-area'",
                [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
            ).unwrap();
            assert_eq!(prior, (String::from("done"), 2, String::from("revision")));
            assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), crate::db::SCHEMA_VERSION);
        }
        if version >= 37 {
            let prior = db.query_row("SELECT rowid,action,status FROM gameplay_commands WHERE id='prior-script'",
                [], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).unwrap();
            assert_eq!(prior, (150, "assign_training_script".into(), "dispatched".into()));
        }
        if version == 44 {
            assert_eq!(db.query_row("SELECT x FROM native_console_log WHERE character=1", [],
                |r| r.get::<_, i64>(0)).unwrap(), 10);
            assert!(!db.prepare("SELECT 1 FROM trace_settings_frames").unwrap().exists([]).unwrap());
        }
        if version == 46 {
            let previous = db.query_row("SELECT g.rowid,g.status,c.account FROM gameplay_commands g
                JOIN command_accounts c ON c.command=g.id WHERE g.id='previous-trace-settings'", [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))).unwrap();
            assert_eq!(previous, (160, "dispatched".into(), 2));
            assert!(!db.prepare("SELECT 1 FROM auto_configure_frames").unwrap().exists([]).unwrap());
        }
        if version == 54 {
            let previous = db.query_row("SELECT g.rowid,g.status,c.account,p.settings FROM gameplay_commands g
                JOIN command_accounts c ON c.command=g.id JOIN auto_configure_frames p ON p.character=g.target
                WHERE g.id='previous-auto-configure'", [], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, String>(3)?))
            }).unwrap();
            assert_eq!(previous, (161, "dispatched".into(), 2, r#"{"options.Auto Configure":false}"#.into()));
            assert!(!db.prepare("SELECT 1 FROM bot_notification_frames").unwrap().exists([]).unwrap());
        }
        if version == 55 {
            let previous = db.query_row("SELECT g.rowid,g.status,c.account,p.settings FROM gameplay_commands g
                JOIN command_accounts c ON c.command=g.id JOIN bot_notification_frames p ON p.character=g.target
                WHERE g.id='previous-notifications'", [], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, String>(3)?))
            }).unwrap();
            assert_eq!(previous, (162, "dispatched".into(), 2, r#"{"notification.Drop":false}"#.into()));
            assert!(!db.prepare("SELECT 1 FROM pick_filter_frames").unwrap().exists([]).unwrap());
        }
        if version == 57 {
            let frame = db.query_row("SELECT area_revision,conditions,condition_revision FROM training_frames WHERE character=1",
                [], |row| Ok((row.get::<_, String>(0)?,row.get::<_, Option<String>>(1)?,row.get::<_, Option<String>>(2)?))).unwrap();
            assert_eq!(frame, ("area-revision".into(), None, None));
            let prior = db.query_row("SELECT g.rowid,g.status,a.account FROM gameplay_commands g
                JOIN command_accounts a ON a.command=g.id WHERE g.id='previous-pick-filter'",
                [], |row| Ok((row.get::<_, i64>(0)?,row.get::<_, String>(1)?,row.get::<_, i64>(2)?))).unwrap();
            assert_eq!(prior, (163, "dispatched".into(), 2));
            assert_eq!(db.query_row("SELECT revision FROM pick_rule_frames WHERE character=1", [], |row| row.get::<_, String>(0)).unwrap(), "pick-revision");
        }
        assert_eq!(
            db.query_row(
                "SELECT rowid FROM gameplay_commands WHERE id='scoped'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            73
        );
        assert_eq!(db.query_row("SELECT json_extract(parameters,'$.radius') FROM gameplay_commands WHERE id='scoped'",[],|r|r.get::<_,i64>(0)).unwrap(),40);
        assert_eq!(
            db.query_row(
                "SELECT account FROM command_accounts WHERE command='scoped'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM command_accounts WHERE command='historical'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(db.query_row("SELECT s.revision FROM schedules s JOIN schedule_commands x ON x.schedule=s.id WHERE x.command='scoped'",[],|r|r.get::<_,i64>(0)).unwrap(),4);
        db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('next','req-3',1,1,1,'start_trace','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('reverse','req-5',1,1,1,'reverse_return','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('leave','req-7',1,1,1,'leave_party','queued',0,60),
                  ('job-on','req-8',1,1,1,'job_suit_on','queued',0,60),
                  ('job-off','req-9',1,1,1,'job_suit_off','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('trade-start','req-12',1,1,1,'start_trade','queued',0,60),
                  ('trade-stop','req-13',1,1,1,'stop_trade','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('alchemy','req-15',1,1,1,'add_alchemy_plus','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('auto-mastery','req-17',1,1,1,'set_auto_mastery','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('protection','req-19',1,1,1,'set_protection','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('attack','req-20',1,1,1,'set_attack','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('town','req-22',1,1,1,'set_town','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('party','req-23',1,1,1,'set_party','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('training','req-25',1,1,1,'set_training','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('training-area-edit','req-27',1,1,1,'edit_training_area','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('script-assignment','req-29',1,1,1,'assign_training_script','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('trace-options','req-32',1,1,1,'set_trace','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('auto-configure','req-34',1,1,1,'set_auto_configure','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('notifications','req-36',1,1,1,'set_bot_notifications','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('pick-filter','req-38',1,1,1,'set_pick_filter','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('training-condition','req-40',1,1,1,'edit_training_condition','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('edit-pick-rules','req-42',1,1,1,'edit_pick_rules','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('restore-profile','req-44',1,1,1,'restore_profile_backup','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('edit-town-buy','req-46',1,1,1,'edit_town_buy','queued',0,60);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('edit-training-flowers','req-48',1,1,1,'edit_training_flowers','queued',0,60);
            UPDATE schedules SET action='disconnect';").unwrap();
        if version == 61 {
            assert_eq!(db.query_row("SELECT revision FROM town_buy_frames WHERE character=1", [], |r| r.get::<_, String>(0)).unwrap(), "buy-revision");
            assert!(db.prepare("SELECT 1 FROM training_frames WHERE character=1 AND flowers IS NULL AND flower_revision IS NULL")
                .unwrap().exists([]).unwrap());
            let receipt = db.query_row("SELECT g.rowid,g.status,c.account FROM gameplay_commands g
                JOIN command_accounts c ON c.command=g.id WHERE g.id='previous-town-buy'", [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).unwrap();
            assert_eq!(receipt, (167, "dispatched".to_owned(), 2));
        }
        if version == 60 {
            assert!(!db.prepare("SELECT 1 FROM town_buy_frames").unwrap().exists([]).unwrap());
            let receipt = db.query_row("SELECT g.rowid,g.status,c.account FROM gameplay_commands g
                JOIN command_accounts c ON c.command=g.id WHERE g.id='previous-profile-restore'", [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).unwrap();
            assert_eq!(receipt, (166, "dispatched".to_owned(), 2));
        }
        if version == 59 {
            let receipt = db.query_row("SELECT g.rowid,g.status,c.account FROM gameplay_commands g
                JOIN command_accounts c ON c.command=g.id WHERE g.id='previous-edit-pick-rules'", [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).unwrap();
            assert_eq!(receipt, (165, "queued".to_owned(), 2));
        }
        if version == 58 {
            assert_eq!(db.query_row("SELECT condition_revision FROM training_frames WHERE character=1", [], |r| r.get::<_, String>(0)).unwrap(), "condition-revision");
            assert_eq!(db.query_row("SELECT revision FROM pick_rule_frames WHERE character=1", [], |r| r.get::<_, String>(0)).unwrap(), "pick-revision");
            let receipt = db.query_row("SELECT g.rowid,g.status,a.account FROM gameplay_commands g
                JOIN command_accounts a ON a.command=g.id WHERE g.id='previous-training-condition'", [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).unwrap();
            assert_eq!(receipt, (164, "dispatched".to_owned(), 2));
        }
        if version >= 19 {
            assert_eq!(db.query_row("SELECT action FROM gameplay_commands WHERE id='previous-trace'", [], |r| r.get::<_, String>(0)).unwrap(), "stop_trace");
        }
        if version >= 20 {
            assert_eq!(db.query_row("SELECT a.account FROM command_accounts a JOIN gameplay_commands g ON g.id=a.command WHERE g.id='previous-reverse' AND g.status='done'", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        }
        if version == 21 {
            assert_eq!(db.query_row("SELECT status FROM gameplay_commands WHERE id='previous-suit'", [], |r| r.get::<_, String>(0)).unwrap(), "dispatched");
            assert_eq!(db.query_row("SELECT count(*) FROM command_accounts WHERE command IN ('previous-leave','previous-suit') AND account=2", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        }
        if version >= 23 {
            assert_eq!(db.query_row("SELECT a.account FROM command_accounts a JOIN gameplay_commands g ON g.id=a.command WHERE g.id='previous-trade' AND g.status='done'", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        }
        if version == 24 {
            assert_eq!(db.query_row("SELECT status FROM gameplay_commands WHERE id='previous-alchemy'", [], |r| r.get::<_,String>(0)).unwrap(), "dispatched");
        }
        if version == 25 {
            let old: (String, Option<String>) = db.query_row(
                "SELECT settings,revision FROM protection_frames WHERE character=1",
                [], |r| Ok((r.get(0)?, r.get(1)?)),
            ).unwrap();
            assert_eq!(old, (r#"{"UseHP":true}"#.to_owned(), None));
            assert_eq!(db.query_row("SELECT status FROM gameplay_commands WHERE id='previous-mastery'", [], |r| r.get::<_,String>(0)).unwrap(), "dispatched");
        }
        assert_eq!(
            db.query_row(
                "SELECT account FROM command_accounts WHERE command='next'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            2
        );
        assert!(
            !db.prepare("PRAGMA foreign_key_check")
                .unwrap()
                .exists([])
                .unwrap()
        );
        initialize(&mut db).unwrap();
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            crate::db::SCHEMA_VERSION
        );
    }
}
