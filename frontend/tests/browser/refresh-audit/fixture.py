"""Run a synthetic publisher against the disposable refresh-audit database."""
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time
import urllib.request

repository, database, origin = sys.argv[1:]
sys.path.insert(0, str(Path(repository) / "plugin" / "tests"))
from test_publisher import PublisherTests


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


tempfile.tempdir = str(Path(database).resolve().parent)
fixture = PublisherTests()
fixture.setUp()
db = sqlite3.connect(database)
with db:
    db.execute("""INSERT INTO sroster_player VALUES
        (1,'https://auth.cloud.fahrican.com','fixture-owner','Fixture owner','owner')""")
    if "AUDIT_EDITOR_LOCALE" in os.environ:
        db.execute("""INSERT INTO appearance_preferences(player,revision,character_page,locale)
            VALUES (1,1,'full',?)""", (os.environ["AUDIT_EDITOR_LOCALE"],))
    db.execute("INSERT INTO web_sessions VALUES (?,1,'synthetic-csrf',unixepoch()+3600)",
               (digest(os.environ["AUDIT_SESSION"]),))
    db.execute("""INSERT INTO sroster_installation(name,credential_digest,created_at,owner_id)
        VALUES ('Fixture installation',?,CURRENT_TIMESTAMP,1)""", (digest(fixture.token),))
    if "AUDIT_READER" in os.environ:
        db.execute("""INSERT INTO sroster_player VALUES
            (2,'https://auth.cloud.fahrican.com','fixture-friend','Fixture friend','friend')""")
        for player, key in [(1, "AUDIT_READER"), (2, "AUDIT_FRIEND")]:
            db.execute("INSERT INTO web_sessions VALUES (?,?,?,unixepoch()+3600)",
                       (digest(os.environ[key]), player, "synthetic-csrf-" + key))
    board = {"grid": {"mode": "simple", "blocks": []},
             "blocks": [{"kind": "characters", "visible": True, "width": 2}]}
    db.execute("""INSERT INTO layout_gallery
        (id,owner,surface,device,source,title,author,visibility,board,created)
        VALUES ('00000000-0000-4000-a000-000000000001',1,'roster','computer',
        '00000000-0000-4000-a000-000000000004','Fixture layout','Fixture author','public',?,unixepoch())""",
               (json.dumps(board),))
    db.execute("""INSERT INTO feedback(id,author,request_id,category,page,message,created,relay_state)
        VALUES ('00000000-0000-4000-a000-000000000002',1,'fixture-request','idea','/',
        'Synthetic feedback for the refresh audit',unixepoch(),'not_configured')""")
    db.execute("""INSERT INTO notes VALUES
        ('00000000-0000-4000-a000-000000000003',1,'Fixture note','Synthetic note',0,'[]',1,unixepoch())""")

bag = fixture.plugin.get_inventory.return_value
bag["size"] = 109  # Equipment followed by three pages of 32 carried slots.
bag["items"].extend([None] * (bag["size"] - len(bag["items"])))
for slot in (45, 77):
    bag["items"][slot] = dict(name=f"Fixture potion {slot}", model=8,
                              servername="ITEM_ETC_HP_POTION_01", quantity=3)
character = fixture.plugin.get_character_data()


def publish(*, first=False):
    containers = {}
    report = fixture.plugin.collect(character, containers, {})
    if "AUDIT_FRIEND" in os.environ:
        report.update(botting=True, game_locale=22, pick_rules_source="personal", pick_rules_revision="a" * 64)
    contents = {key: report[key] for key in ("server", "name", "at")}
    contents["containers"] = containers
    publications = [("report", report), ("containers", contents)]
    if first and "AUDIT_FRIEND" in os.environ:
        rules = [
            dict(id=8, name="Fixture potion", pick=False, pet_pick=False, rare=False),
            dict(id=9, name="Fixture scroll", pick=True, pet_pick=False, rare=False),
            dict(id=42, name="Fixture rare pickup", pick=False, pet_pick=True, rare=True),
        ]
        publications.append(("pick-rules", dict(server=report["server"], name=report["name"], at=report["at"],
                                                source="personal", revision=report["pick_rules_revision"], rows=rules)))
    for path, body in publications:
        request = urllib.request.Request(f"{origin}/v1/{path}", json.dumps(body).encode(),
                                        {"Content-Type": "application/json",
                                         "Authorization": "Bearer " + fixture.token})
        with urllib.request.urlopen(request, timeout=5) as response:
            assert response.status == 204
        time.sleep(0.15)
    # All browser processes read this marker concurrently. Publish a complete value atomically.
    marker = Path(database).with_suffix(".generation")
    pending = marker.with_suffix(".pending")
    pending.write_text(str(report["at"]))
    pending.replace(marker)


try:
    publish(first=True)
    with db:
        db.execute("""INSERT INTO sroster_publiclink(id,digest,label,sections,created_at,character_id)
            VALUES (1,?,'Browser fixture','["inventory","location"]',CURRENT_TIMESTAMP,1)""",
                   (digest("b" * 43),))
        if "AUDIT_FRIEND" in os.environ:
            db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES ('read',1,2)")
            for kind, label, model, age in [("rare_drop", "Fixture rare pickup", 42, 0),
                                           ("rare_drop", "Before the run", 42, 3600),
                                           ("item_pickup", "Fixture potion", 8, 0),
                                           ("item_pickup", "Fixture scroll", 9, 0),
                                           ("attack", "Fixture ordinary activity", None, 0)]:
                db.execute("""INSERT INTO character_events(character,account,event_key,at,kind,label,amount,game_locale)
                    SELECT id,account_id,?,unixepoch()-?,?,?,?,latest->>'game_locale'
                    FROM sroster_character WHERE id=1""", (label,age,kind,label,model))
            db.execute("""INSERT INTO character_last_return(character,owner,installation,account,at,reason)
                SELECT id,owner_id,installation_id,account_id,unixepoch()-4*86400,'party_repair'
                FROM sroster_character WHERE id=1""")
        settings = dict(characters=[1], corner="top_left", hide_names=False, split=False, panels=True,
                        level_xp=True, hp_mp=True, session_totals=True, drops=True)
        db.execute("INSERT INTO stream_overlays VALUES (1,1,?,?,?,unixepoch(),0)",
                   (json.dumps(settings), digest("c" * 43), digest("d" * 43)))
    print("Fixture ready", flush=True)
    while True:
        time.sleep(0.9)
        character["hp"] = 85 if character["hp"] == 100 else 100
        if os.environ.get("AUDIT_STABLE_INVENTORY") != "1":
            bag["items"][45]["quantity"] = 4 if bag["items"][45]["quantity"] == 3 else 3
        publish()
finally:
    db.close()
    fixture.doCleanups()
