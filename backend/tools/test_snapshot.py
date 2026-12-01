from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

from snapshot import snapshot


class SnapshotTest(unittest.TestCase):
    def test_restore_invalidates_sessions_and_pending_dispatch(self):
        schema = Path(__file__).resolve().parents[1] / "src/schema.sql"
        with tempfile.TemporaryDirectory() as tmp:
            source, backup, restored = (Path(tmp) / name for name in ("live", "backup", "restored"))
            with closing(sqlite3.connect(source)) as live:
                live.executescript(schema.read_text())
                live.executescript("""
                    PRAGMA foreign_keys=ON;
                    INSERT INTO sroster_player VALUES(1,'issuer','user','name','friend');
                    INSERT INTO sroster_installation VALUES(1,'pc','digest',CURRENT_TIMESTAMP,NULL,1);
                    INSERT INTO sroster_character VALUES(1,'test','char',0,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);
                    INSERT INTO alert_presence VALUES(1,unixepoch()+91);
                    INSERT INTO alert_no_progress_episodes VALUES(1,'session',unixepoch()-600,unixepoch()-600);
                    INSERT INTO character_events(id,character,event_key,at,kind,amount)
                        VALUES(1,1,'stall',unixepoch(),'no_progress',10);
                    INSERT INTO alert_no_progress_notices VALUES(1,1,1);
                    INSERT INTO gameplay_alerts(recipient,event,kind,at) VALUES(1,1,'no_progress',unixepoch());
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
                        ('3','c',1,1,1,'start_bot','done',unixepoch(),unixepoch()+60,unixepoch());
                """)
                snapshot(source, backup, restore=False)
                self.assertEqual(live.execute("SELECT count(*) FROM web_sessions").fetchone(), (1,))
                self.assertEqual(live.execute("SELECT count(*) FROM telegram_alert_settings").fetchone(), (1,))
            snapshot(backup, restored, restore=True)
            for path in (backup, restored):
                self.assertEqual(path.stat().st_mode & 0o777, 0o600)
                with closing(sqlite3.connect(path)) as db:
                    for table in (
                        "web_sessions", "browser_session_details", "oidc_attempts",
                        "oidc_deletion_attempts", "account_deletion_proofs",
                        "discord_alert_deliveries", "dashboard_unlocks",
                        "push_devices", "push_alert_deliveries",
                        "telegram_link_codes", "telegram_alert_settings", "telegram_alert_deliveries",
                    ):
                        self.assertEqual(db.execute("SELECT count(*) FROM " + table).fetchone(), (0,))
                    self.assertEqual(db.execute("SELECT count(*) FROM dashboard_pins").fetchone(), (1,))
                    self.assertEqual(db.execute("SELECT revision,enabled,webhook FROM discord_alert_settings").fetchone(), (2,0,None))
                    self.assertEqual(db.execute("SELECT message,relay_state,relay_tag FROM feedback ORDER BY id").fetchall(),
                                     [("Feedback to keep.", "cancelled", None), ("Feedback already claimed.", "unconfirmed", None)])
            with closing(sqlite3.connect(restored)) as db:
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
                                 [("cancelled",), ("dispatched",), ("done",)])
                self.assertEqual(db.execute("SELECT expires<=unixepoch() FROM gameplay_commands WHERE id='2'").fetchone(), (1,))
            with self.assertRaises(ValueError):
                snapshot(backup, restored, restore=True)
            with self.assertRaises(FileNotFoundError):
                snapshot(Path(tmp) / "absent", Path(tmp) / "new", restore=False)
