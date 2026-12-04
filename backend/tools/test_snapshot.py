from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

from snapshot import check_access, snapshot


SCHEMA = Path(__file__).resolve().parents[1] / "src/schema.sql"


class SnapshotTest(unittest.TestCase):
    def test_restore_invalidates_sessions_and_pending_dispatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, backup, restored = (Path(tmp) / name for name in ("live", "backup", "restored"))
            with closing(sqlite3.connect(source)) as live:
                live.executescript(SCHEMA.read_text())
                live.executescript("""
                    PRAGMA foreign_keys=ON;
                    INSERT INTO sroster_player VALUES(1,'issuer','user','name','friend');
                    INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
                    INSERT INTO sroster_character VALUES(1,'test','char',0,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
                    INSERT INTO live_inventory_leases(character,report_at,frame_sequence,credential_digest,parts,sequence,observed_at)
                        VALUES(1,unixepoch(),1,'digest',3,1,unixepoch());
                    INSERT INTO alert_presence VALUES(1,unixepoch()+91);
                    INSERT INTO alert_no_progress_episodes VALUES(1,'session',unixepoch()-600,unixepoch()-600);
                    INSERT INTO character_events(id,character,event_key,at,kind,amount)
                        VALUES(1,1,'stall',unixepoch(),'no_progress',10);
                    INSERT INTO alert_no_progress_notices VALUES(1,1,1);
                    INSERT INTO gameplay_alerts(recipient,event,kind,at) VALUES(1,1,'no_progress',unixepoch());
                    INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(17,'test',17,1);
                    INSERT INTO consignment_frames(character,installation,account,session,observed_at,report_at,items)
                        VALUES(1,1,17,'native-login',unixepoch(),unixepoch(),'[]');
                    INSERT INTO character_events(id,character,account,event_key,at,kind,amount)
                        VALUES(2,1,17,'sale',unixepoch(),'consignment_sale',731);
                    INSERT INTO consignment_sales VALUES(2,731,3,'18446744073709551615');
                    INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                        VALUES('wake',1,1,'start_bot',60,3,'UTC',1,1,unixepoch()+120);
                    INSERT INTO installation_rotations VALUES(1,'pending-replacement',unixepoch()+600,NULL);
                    INSERT INTO stream_overlays VALUES(1,1,'{}','panel','drops',unixepoch(),0);
                    INSERT INTO stall_publication VALUES(1,1,1);
                    INSERT INTO item_picture_links(digest,owner,request_id,character,item,theme,show_name,png,revision,expires_at)
                    VALUES('picture',1,'request',1,'{"name":"Bow"}','light',0,X'706e67',1,unixepoch()+600);
                    INSERT INTO web_sessions VALUES('private',1,'csrf',unixepoch()+60);
                    INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture-digest');
                    INSERT INTO dashboard_unlocks(session) VALUES('private');
                    INSERT INTO oidc_attempts(digest,state,nonce,verifier,expires)
                        VALUES('private','state','nonce','secret',unixepoch()+60);
                    INSERT INTO oidc_deletion_attempts
                        VALUES('delete','state','nonce','verifier','private',unixepoch(),unixepoch()+60);
                    INSERT INTO account_deletion_proofs VALUES('private','proof-digest',unixepoch()+60);
                    INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(1,1,1,X'1234');
                    INSERT INTO discord_alert_deliveries(recipient,revision,kind,occurred_at,created,due)
                        VALUES(1,1,'test',unixepoch(),unixepoch(),unixepoch());
                    INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                        VALUES(1,1,123456,X'1122',X'3344','["death"]');
                    INSERT INTO telegram_alert_deliveries(recipient,revision,kind,occurred_at,created,due)
                        VALUES(1,1,'test',unixepoch(),unixepoch(),unixepoch());
                    INSERT INTO telegram_link_codes(player,session,digest,bot_id,created,expires)
                        VALUES(1,'private','pending',123456,unixepoch(),unixepoch()+300);
                    INSERT INTO feedback(id,author,request_id,category,message,created,relay_state,relay_tag) VALUES
                        ('queued',1,'q','idea','Feedback to keep.',unixepoch(),'queued','tag'),
                        ('sending',1,'s','idea','Feedback already claimed.',unixepoch(),'sending','tag');
                    INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                        VALUES('phone',1,'endpoint-hash','browser-hash','private',X'0102','public-key','Phone',unixepoch());
                    INSERT INTO push_alert_deliveries(device,kind,occurred_at,created,due)
                        VALUES('phone','test',unixepoch(),unixepoch(),unixepoch());
                    INSERT INTO native_route_requests(id,actor,character,installation,destination,mode,status,created,expires)
                        VALUES('path',1,1,1,'{}','walking','queued',unixepoch(),unixepoch()+60);
                    INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires,completed) VALUES
                        ('1','a',1,1,1,'start_bot','queued',unixepoch(),unixepoch()+60,NULL),
                        ('2','b',1,1,1,'stop_bot','dispatched',unixepoch(),unixepoch()+60,NULL),
                        ('3','c',1,1,1,'start_bot','done',unixepoch(),unixepoch()+60,unixepoch()),
                        ('4','d',1,1,1,'start_bot','dispatched',unixepoch(),unixepoch()+60,NULL),
                        ('5','e',1,1,1,'start_bot','dispatched',unixepoch(),unixepoch()+60,NULL),
                        ('6','f',1,1,1,'stop_bot','dispatched',unixepoch(),unixepoch()+60,NULL);
                    INSERT INTO command_dispatch VALUES('4','login',1),('5','login',0),('6','login',0);
                    INSERT INTO schedule_commands VALUES('wake','4'),('wake','5');
                    INSERT INTO command_browser_sessions VALUES('6','private');
                """)
                snapshot(source, backup, restore=False)
                self.assertEqual(live.execute("SELECT count(*) FROM web_sessions").fetchone(), (1,))
                self.assertEqual(live.execute("SELECT count(*) FROM telegram_alert_settings").fetchone(), (1,))
                self.assertEqual(live.execute("SELECT status FROM gameplay_commands WHERE id='6'").fetchone(), ("dispatched",))
            with closing(sqlite3.connect(backup)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM consignment_frames").fetchone(), (1,))
                self.assertEqual(db.execute("SELECT id,status FROM gameplay_commands WHERE id IN ('5','6') ORDER BY id").fetchall(),
                                 [("5", "dispatched"), ("6", "cancelled")])
            snapshot(backup, restored, restore=True)
            for path in (backup, restored):
                self.assertEqual(path.stat().st_mode & 0o777, 0o600)
                with closing(sqlite3.connect(path)) as db:
                    for table in (
                        "web_sessions", "browser_session_details", "oidc_attempts",
                        "oidc_deletion_attempts", "account_deletion_proofs",
                        "discord_alert_deliveries", "dashboard_unlocks", "live_inventory_leases",
                        "push_devices", "push_alert_deliveries",
                        "telegram_link_codes", "telegram_alert_settings", "telegram_alert_deliveries",
                    ):
                        self.assertEqual(db.execute("SELECT count(*) FROM " + table).fetchone(), (0,))
                    self.assertEqual(db.execute("SELECT count(*) FROM dashboard_pins").fetchone(), (1,))
                    self.assertEqual(db.execute("SELECT revision,enabled,webhook FROM discord_alert_settings").fetchone(), (2,0,None))
                    self.assertEqual(db.execute("SELECT message,relay_state,relay_tag FROM feedback ORDER BY id").fetchall(),
                                     [("Feedback to keep.", "cancelled", None), ("Feedback already claimed.", "unconfirmed", None)])
            with closing(sqlite3.connect(restored)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM consignment_frames").fetchone(), (0,))
                self.assertEqual(db.execute("SELECT listed_price FROM consignment_sales").fetchone(),
                                 ("18446744073709551615",))
                self.assertEqual(db.execute("SELECT count(*) FROM alert_presence").fetchone(),(0,))
                self.assertEqual(db.execute("SELECT count(*) FROM alert_no_progress_episodes").fetchone(), (0,))
                self.assertEqual(db.execute("SELECT count(*) FROM alert_no_progress_notices").fetchone(), (0,))
                self.assertEqual(db.execute(
                    "SELECT a.kind,e.amount FROM gameplay_alerts a JOIN character_events e ON e.id=a.event "
                    "WHERE a.kind='no_progress'"
                ).fetchone(), ("no_progress", 10))
                self.assertEqual(db.execute("SELECT count(*) FROM native_route_requests").fetchone(),(0,))
                self.assertEqual(db.execute("SELECT count(*) FROM item_picture_links").fetchone(),(0,))
                self.assertEqual(db.execute("SELECT pending_digest FROM installation_rotations").fetchone(),(None,))
                self.assertEqual(db.execute("SELECT panel_digest,drops_digest,revision FROM stream_overlays").fetchone(),(None,None,2))
                self.assertEqual(db.execute("SELECT enabled,revision FROM schedules").fetchone(), (0,2))
                self.assertEqual(db.execute("SELECT enabled,revision FROM stall_publication").fetchone(), (0,2))
                self.assertEqual(db.execute("SELECT status FROM gameplay_commands ORDER BY id").fetchall(),
                                 [("cancelled",), ("dispatched",), ("done",), ("dispatched",), ("cancelled",), ("cancelled",)])
                self.assertEqual(db.execute("SELECT id,expires<=unixepoch(),completed IS NULL FROM gameplay_commands\n"
                                            "WHERE status='dispatched' ORDER BY id").fetchall(),
                                 [("2", 1, 1), ("4", 1, 1)])
                self.assertEqual(db.execute("SELECT schedule,command FROM schedule_commands ORDER BY command").fetchall(),
                                 [("wake", "4"), ("wake", "5")])
            with self.assertRaises(ValueError):
                snapshot(backup, restored, restore=True)
            with self.assertRaises(FileNotFoundError):
                snapshot(Path(tmp) / "absent", Path(tmp) / "new", restore=False)

    def test_access_check_compares_active_scopes_without_republishing_them(self):
        with tempfile.TemporaryDirectory() as tmp:
            current, candidate = (Path(tmp) / name for name in ("current", "candidate"))
            with closing(sqlite3.connect(current)) as db:
                db.executescript(SCHEMA.read_text())
                db.executescript("""
                    PRAGMA foreign_keys=ON;
                    INSERT INTO sroster_player VALUES(1,'fixture-issuer','owner-subject','Owner','owner-code'),
                        (2,'fixture-issuer','friend-subject','Friend','friend-code'),
                        (3,'fixture-issuer','removed-subject','Removed','removed-code'),
                        (4,'fixture-issuer','expired-subject','Earlier friend','earlier-code');
                    INSERT INTO sroster_installation VALUES(1,'pc','old-credential',CURRENT_TIMESTAMP,NULL,1),
                        (2,'second pc','revoked-credential',CURRENT_TIMESTAMP,NULL,1);
                    INSERT INTO sroster_gameaccount VALUES(11,'Test server',91,1),(12,'Test server',92,1);
                    INSERT INTO sroster_character VALUES(10,'Test server','Fixture Blade',0,CURRENT_TIMESTAMP,'{}','[]',1,1,11);
                    INSERT INTO sroster_friendgrant(id,access,character_id,grantee_id,account_id,all_accounts_owner,permissions) VALUES
                        (11,'play',10,2,NULL,NULL,'["run_bot","training_area"]'),
                        (12,'read',NULL,2,11,NULL,'[]'),
                        (13,'read',NULL,2,NULL,1,'[]'),
                        (14,'read',10,4,NULL,NULL,'[]');
                    INSERT INTO friend_grant_expirations VALUES(13,unixepoch()+3600),(14,unixepoch()-30);
                    INSERT INTO sroster_publiclink VALUES(16,'revoked-link','Fixture','["equipment"]',CURRENT_TIMESTAMP,NULL,10),
                        (17,'narrowed-link','Fixture','["equipment","location"]',CURRENT_TIMESTAMP,NULL,10),
                        (18,'basic-link','Fixture','[]',CURRENT_TIMESTAMP,NULL,10);
                    INSERT INTO layout_gallery(id,owner,surface,device,source,title,author,visibility,board,created)
                        VALUES('board',1,'roster','computer','source-layout','Published Fixture','Owner','public','{}',unixepoch());
                """)
            snapshot(current, candidate, restore=True)

            with closing(sqlite3.connect(current)) as db:
                db.executescript("""
                    UPDATE sroster_friendgrant SET permissions='["training_area","run_bot"]' WHERE id=11;
                    DELETE FROM sroster_friendgrant WHERE id=14;
                    DELETE FROM friend_grant_expirations WHERE grant_id=14;
                    UPDATE sroster_publiclink SET sections='["location","equipment"]' WHERE id=17;
                    INSERT INTO sroster_player VALUES(5,'fixture-issuer','new-subject','New','new-code');
                    INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',10,5);
                """)
            check_access(candidate, current)

            with closing(sqlite3.connect(current)) as db:
                db.executescript("""
                    PRAGMA foreign_keys=ON;
                    INSERT INTO dashboard_pins(player,encoded) VALUES(1,'replacement-pin');
                    DELETE FROM sroster_player WHERE id=3;
                    DELETE FROM sroster_gameaccount WHERE id=12;
                    UPDATE sroster_character SET account_id=NULL WHERE id=10;
                    UPDATE sroster_installation SET credential_digest='new-credential' WHERE id=1;
                    UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=2;
                    UPDATE sroster_friendgrant SET permissions='["training_area"]' WHERE id=11;
                    DELETE FROM sroster_friendgrant WHERE id=12;
                    UPDATE friend_grant_expirations SET expires_at=expires_at-60 WHERE grant_id=13;
                    UPDATE sroster_publiclink SET revoked_at=CURRENT_TIMESTAMP WHERE id=16;
                    UPDATE sroster_publiclink SET sections='["equipment"]' WHERE id=17;
                    UPDATE sroster_publiclink SET digest='rotated-basic-link' WHERE id=18;
                    UPDATE layout_gallery SET visibility='link' WHERE id='board';
                """)

            with self.assertRaises(ValueError) as discrepancy:
                check_access(candidate, current)
            self.assertEqual(str(discrepancy.exception), "Restored access needs review for sign-in profiles (2), "
                "Silkroad accounts (1), character bindings (1), installation credentials (2), friend grants (3), "
                "public character links (3), published layouts (1).")
            with closing(sqlite3.connect(candidate)) as db:
                self.assertEqual(db.execute("SELECT account_id FROM sroster_character WHERE id=10").fetchone(), (11,))
                self.assertEqual(db.execute("SELECT count(*) FROM sroster_publiclink WHERE revoked_at IS NULL").fetchone(), (3,))
                self.assertEqual(db.execute("SELECT permissions FROM sroster_friendgrant WHERE id=11").fetchone(),
                    ('["run_bot","training_area"]',))
            with closing(sqlite3.connect(current)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM sroster_publiclink WHERE revoked_at IS NULL").fetchone(), (2,))
            with self.assertRaisesRegex(ValueError, "separate current access source"):
                check_access(current, current)

    def test_access_check_reports_admissions_that_would_reopen_after_restore(self):
        with tempfile.TemporaryDirectory() as tmp:
            current, candidate = (Path(tmp) / name for name in ("current", "candidate"))
            with closing(sqlite3.connect(current)) as db:
                db.executescript(SCHEMA.read_text())
                db.executescript("""
                    PRAGMA foreign_keys=ON;
                    INSERT INTO sroster_player VALUES(1,'fixture-issuer','owner','Owner','code');
                    INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
                    INSERT INTO character_admissions(id,owner,server,name,installation,game_account,state,first_seen,report_after,deleted_game_session)
                    VALUES ('approved',1,'Test server','Previously approved',1,42,'approved',90,NULL,NULL),
                           ('deleted',1,'Test server','Deleted',1,42,'reconsidered',90,100,'retired-login'),
                           ('stricter',1,'Test server','Retained block',1,42,'ignored',90,NULL,NULL),
                           ('unchanged',1,'Test server','Same boundary',1,42,'reconsidered',90,120,'same-login'),
                           ('later',1,'Test server','Later cutoff',1,42,'reconsidered',90,140,'protected-login');
                """)
            snapshot(current, candidate, restore=True)
            check_access(candidate, current)
            with closing(sqlite3.connect(current)) as db:
                db.executescript("""
                    INSERT INTO admission_preferences VALUES(1,1);
                    UPDATE character_admissions SET state='pending' WHERE id='approved';
                    UPDATE character_admissions SET deleted_game_session='just-deleted-login' WHERE id='deleted';
                    UPDATE character_admissions SET state='reconsidered',report_after=130 WHERE id='stricter';
                    UPDATE character_admissions SET report_after=135 WHERE id='later';
                    INSERT INTO character_admissions(id,owner,server,name,installation,state,first_seen,report_after) VALUES
                        ('ignored',1,'Test server','Newly ignored',1,'ignored',130,NULL),
                        ('cutoff',1,'Test server','Newly deleted',1,'reconsidered',150,150);
                """)
            with self.assertRaises(ValueError) as error:
                check_access(candidate, current)
            self.assertEqual(str(error.exception), "Restored access needs review for character admission approvals (1), "
                             "character admission review (1), ignored characters (1), deleted character report boundaries (2).")
            with closing(sqlite3.connect(candidate)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM admission_preferences").fetchone(), (0,))
                self.assertEqual(db.execute("SELECT state FROM character_admissions WHERE id='approved'").fetchone(), ("approved",))
            with closing(sqlite3.connect(current)) as db:
                self.assertEqual(db.execute("SELECT state FROM character_admissions WHERE id='ignored'").fetchone(), ("ignored",))
