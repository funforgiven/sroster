use super::Result;
use rusqlite::Transaction;

pub(super) fn stage(tx: &Transaction, version: i64) -> Result<bool> {
    if version >= 4 {
        return Ok(false);
    }
    let columns = tx.query_row(
        "SELECT count(*),count(CASE WHEN name='all_accounts_owner' THEN 1 END)
         FROM pragma_table_info('sroster_friendgrant')",
        [],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )?;
    if columns.0 == 0 || columns.1 != 0 {
        return Ok(false);
    }
    tx.execute_batch(
        "CREATE TEMP TABLE prior_friend_grants AS SELECT id,access,character_id,grantee_id,account_id FROM sroster_friendgrant;
         CREATE TEMP TABLE prior_friend_grant_sequence AS
           SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name='sroster_friendgrant'),0) AS seq;
         DROP VIEW IF EXISTS active_character_grants;
         DROP VIEW IF EXISTS active_friend_grants;
         DROP TABLE sroster_friendgrant;",
    )?;
    Ok(true)
}

pub(super) fn restore(tx: &Transaction, staged: bool) -> Result<()> {
    if staged {
        tx.execute_batch(
            "INSERT INTO sroster_friendgrant(id,access,character_id,grantee_id,account_id)
             SELECT id,access,character_id,grantee_id,account_id FROM prior_friend_grants;
             INSERT INTO sqlite_sequence(name,seq) SELECT 'sroster_friendgrant',0
               WHERE NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name='sroster_friendgrant');
             UPDATE sqlite_sequence SET seq=max(seq,(SELECT seq FROM prior_friend_grant_sequence))
               WHERE name='sroster_friendgrant';
             DROP TABLE prior_friend_grants;
             DROP TABLE prior_friend_grant_sequence;",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::db::initialize;
    use rusqlite::Connection;

    #[test]
    fn legacy_grant_ids_expiration_and_revoked_sequence_survive_the_upgrade() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../schema.sql")).unwrap();
        db.execute_batch("
            PRAGMA foreign_keys=OFF;
            DROP VIEW active_character_grants;
            DROP VIEW active_friend_grants;
            DROP TABLE sroster_friendgrant;
            CREATE TABLE sroster_friendgrant(id INTEGER PRIMARY KEY AUTOINCREMENT,access TEXT NOT NULL,
                character_id INTEGER REFERENCES sroster_character(id),grantee_id INTEGER NOT NULL REFERENCES sroster_player(id),
                account_id INTEGER REFERENCES sroster_gameaccount(id), CHECK ((character_id IS NULL) != (account_id IS NULL)),
                UNIQUE(grantee_id,character_id), UNIQUE(grantee_id,account_id));
            CREATE VIEW active_friend_grants AS SELECT g.* FROM sroster_friendgrant g
                LEFT JOIN friend_grant_expirations x ON g.id=x.grant_id WHERE x.expires_at IS NULL OR x.expires_at>unixepoch();
            INSERT INTO sroster_player VALUES(1,'issuer','first','Owner','1111'),(2,'issuer','second','Friend','2222');
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',1,1),(2,'Legion',2,1);
            INSERT INTO sroster_friendgrant(id,access,grantee_id,account_id) VALUES(6,'read',2,1),(19,'play',2,2);
            INSERT INTO friend_grant_expirations VALUES(6,1);
            DELETE FROM sroster_friendgrant WHERE id=19;
            PRAGMA user_version=3;
        ").unwrap();
        initialize(&mut db).unwrap();
        initialize(&mut db).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT access,account_id FROM sroster_friendgrant WHERE id=6",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            )
            .unwrap(),
            ("read".into(), 1)
        );
        assert_eq!(
            db.query_row(
                "SELECT expires_at FROM friend_grant_expirations WHERE grant_id=6",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert!(
            !db.prepare("SELECT 1 FROM active_friend_grants WHERE id=6")
                .unwrap()
                .exists([])
                .unwrap()
        );
        assert!(
            !db.prepare("PRAGMA foreign_key_check")
                .unwrap()
                .exists([])
                .unwrap()
        );
        db.execute("INSERT INTO sroster_friendgrant(access,grantee_id,all_accounts_owner) VALUES('read',2,1)",[]).unwrap();
        assert_eq!(db.last_insert_rowid(), 20);
    }
}
