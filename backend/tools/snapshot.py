"""Back up, restore, and compare access in local Sroster SQLite databases."""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import time


def open_readonly(path):
    return sqlite3.connect(path.resolve(strict=True).as_uri() + "?mode=ro", uri=True, timeout=15)


def verify(db):
    if db.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
        raise ValueError("SQLite integrity check failed")
    if db.execute("PRAGMA foreign_key_check").fetchone() is not None:
        raise ValueError("Snapshot has invalid foreign keys")
    required = {"sroster_player", "sroster_character", "web_sessions", "oidc_attempts", "gameplay_commands"}
    tables = {r[0] for r in db.execute("SELECT name FROM sqlite_schema WHERE type='table'")}
    if not required.issubset(tables):
        raise ValueError("Expected a Sroster database")
    return tables


def snapshot(source, destination, restore):
    source = source.resolve(strict=True)
    destination = destination.absolute()
    if destination.exists():
        raise ValueError("Choose a new destination path")
    # Keep the temporary database on the destination filesystem. link() publishes
    # it atomically without overwriting any file created by a concurrent process.
    with tempfile.TemporaryDirectory(prefix=".sroster-snapshot-", dir=destination.parent) as folder:
        temporary = Path(folder) / "snapshot.sqlite3"
        temporary.touch(mode=0o600, exist_ok=False)
        with closing(open_readonly(source)) as origin, closing(sqlite3.connect(temporary)) as db:
            origin.backup(db, pages=256, sleep=0.05)
            tables = verify(db)
            db.execute("PRAGMA journal_mode=DELETE")
            db.execute("PRAGMA secure_delete=ON")
            db.execute("PRAGMA foreign_keys=ON")
            with db:
                for table in (
                    "web_sessions", "oidc_attempts", "oidc_deletion_attempts",
                    "account_deletion_proofs", "discord_alert_deliveries", "push_devices", "chat_outbox", "django_session", "live_inventory_frames",
                    "telegram_link_codes", "telegram_alert_settings",
                ):
                    if table in tables:
                        db.execute("DELETE FROM " + table)
                if "discord_alert_settings" in tables:
                    db.execute("UPDATE discord_alert_settings SET webhook=NULL,enabled=0,paused_until=0,revision=revision+1 WHERE webhook IS NOT NULL")
                if "feedback" in tables:
                    db.execute("UPDATE feedback SET relay_state=CASE WHEN relay_state='sending' THEN 'unconfirmed' ELSE 'cancelled' END,relay_after=0 WHERE relay_state IN ('queued','sending')")
                    db.execute("UPDATE feedback SET relay_tag=NULL WHERE relay_tag IS NOT NULL")
                if restore:
                    if "native_route_requests" in tables:
                        db.execute("DELETE FROM native_route_requests")
                    if "item_picture_links" in tables:
                        db.execute("DELETE FROM item_picture_links")
                    for table in ("alert_presence", "alert_no_progress_episodes", "chat_publishers"):
                        if table in tables:
                            db.execute("DELETE FROM " + table)
                    if "installation_rotations" in tables:
                        db.execute("UPDATE installation_rotations SET pending_digest=NULL")
                    if "stream_overlays" in tables:
                        db.execute("UPDATE stream_overlays SET panel_digest=NULL,drops_digest=NULL,revision=revision+1 WHERE panel_digest IS NOT NULL OR drops_digest IS NOT NULL")
                    if "stall_publication" in tables:
                        db.execute("UPDATE stall_publication SET enabled=0,revision=revision+1 WHERE enabled=1")
                    if "schedules" in tables:
                        db.execute("UPDATE schedules SET enabled=0,revision=revision+1 WHERE enabled=1")
                    db.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE status='queued'")
                    # A dispatched command might have run before the snapshot. Keep
                    # its receipt eligible for reconciliation, and never redeliver it.
                    db.execute("UPDATE gameplay_commands SET expires=min(expires,unixepoch()) WHERE status='dispatched'")
            db.execute("VACUUM")
            verify(db)
        with temporary.open("rb") as stream:
            os.fsync(stream.fileno())
        os.link(temporary, destination)
        directory = os.open(destination.parent, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)


def access_labels(value):
    if value is None:
        return None
    entries = json.loads(value)
    if not isinstance(entries, list) or not all(isinstance(entry, str) for entry in entries):
        raise ValueError("Sroster access settings contain an invalid list")
    return frozenset(entries)


def access_state(path, now):
    with closing(open_readonly(path)) as db:
        db.execute("BEGIN")
        tables = verify(db)
        grant_columns = {column[1] for column in db.execute("PRAGMA table_info(sroster_friendgrant)")}
        if not grant_columns or not {"sroster_gameaccount", "sroster_publiclink", "sroster_installation"}.issubset(tables):
            raise ValueError("Database is missing the Sroster access tables")

        has_pins = "dashboard_pins" in tables
        pin = "pin.encoded" if has_pins else "NULL"
        pin_join = "LEFT JOIN dashboard_pins pin ON pin.player=p.id" if has_pins else ""
        has_expirations = "friend_grant_expirations" in tables
        expiry = "e.expires_at" if has_expirations else "NULL"
        expiry_join = "LEFT JOIN friend_grant_expirations e ON e.grant_id=g.id" if has_expirations else ""
        all_accounts = "g.all_accounts_owner" if "all_accounts_owner" in grant_columns else "NULL"
        permissions = "g.permissions" if "permissions" in grant_columns else "'[]'"

        return {
            "sign-in profiles": set(db.execute(f"""
                SELECT p.id,p.issuer,p.subject,p.friend_code,{pin}
                FROM sroster_player p {pin_join}
            """)),
            "Silkroad accounts": set(db.execute("SELECT id,owner_id,server,number FROM sroster_gameaccount")),
            "character bindings": set(db.execute("""
                SELECT id,owner_id,server,name,account_id,installation_id FROM sroster_character
            """)),
            "installation credentials": set(db.execute("""
                SELECT id,owner_id,credential_digest FROM sroster_installation WHERE revoked_at IS NULL
            """)),
            "friend grants": {(*row[:-1], access_labels(row[-1])) for row in db.execute(f"""
                SELECT g.grantee_id,g.character_id,g.account_id,{all_accounts},g.access,{expiry},{permissions}
                FROM sroster_friendgrant g {expiry_join}
                WHERE {expiry} IS NULL OR {expiry}>?1
            """, (now,))},
            "public character links": {(*row[:-1], access_labels(row[-1])) for row in db.execute("""
                SELECT character_id,digest,sections FROM sroster_publiclink WHERE revoked_at IS NULL
            """)},
            "published layouts": set(db.execute("SELECT id,owner,visibility FROM layout_gallery")) if "layout_gallery" in tables else set(),
        }


def check_access(candidate, current):
    if candidate.samefile(current):
        raise ValueError("Provide a restored database and a separate current access source")
    now = int(time.time())
    restored = access_state(candidate, now)
    current_access = access_state(current, now)
    differences = []
    for category, rows in restored.items():
        if count := len(rows - current_access[category]):
            differences.append(f"{category} ({count})")
    if differences:
        raise ValueError("Restored access needs review for " + ", ".join(differences) + ".")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("backup", "restore"):
        command = commands.add_parser(action)
        command.add_argument("source", type=Path)
        command.add_argument("destination", type=Path)
    access = commands.add_parser("check-access", help="Compare a restored database with newer authoritative access state")
    access.add_argument("candidate", type=Path)
    access.add_argument("current", type=Path)
    args = parser.parse_args()
    try:
        if args.action == "check-access":
            check_access(args.candidate, args.current)
        else:
            snapshot(args.source, args.destination, args.action == "restore")
    except (OSError, ValueError, sqlite3.Error) as exc:
        if args.action == "check-access":
            parser.exit(1, f"{exc}\n")
        parser.exit(1, f"Snapshot failed: {exc}\n")
    print("Verified " + args.action + " complete.")
