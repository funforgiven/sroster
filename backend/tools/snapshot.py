"""Create a consistent local SQLite backup or restore one to a new path."""

import argparse
from contextlib import closing
import os
from pathlib import Path
import sqlite3
import tempfile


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
        with closing(sqlite3.connect(source.as_uri() + "?mode=ro", uri=True, timeout=15)) as origin, closing(sqlite3.connect(temporary)) as db:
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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("backup", "restore"))
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    try:
        snapshot(args.source, args.destination, args.action == "restore")
    except (OSError, ValueError, sqlite3.Error) as exc:
        parser.exit(1, f"Snapshot failed: {exc}\n")
    print("Verified " + args.action + " complete.")
