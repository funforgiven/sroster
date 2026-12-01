use super::*;

#[test]
fn rate_limit_retries_and_lost_confirmations_do_not_duplicate_notices() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../../schema.sql")).unwrap();
    db.execute_batch("INSERT INTO sroster_player VALUES(1,'issuer','p','Owner','invite');
        INSERT INTO feedback(id,author,request_id,category,page,message,contact,created,relay_state,relay_tag)
        VALUES('notice',1,'attempt','idea','/private','A private feedback message','reply@example.test',100,'queued','current'),
            ('rotated',1,'previous','idea',NULL,'Not for the new destination.',NULL,99,'queued','previous');").unwrap();
    let notice = claim(&mut db, 100, "current").unwrap().unwrap();
    assert!(claim(&mut db, 101, "current").unwrap().is_none());
    let payload = message("https://example.test", &notice.id, Locale::Es);
    assert_eq!(payload["content"], "Nuevos comentarios sobre Sroster. <https://example.test/feedback/review/notice>");
    assert_eq!(payload["allowed_mentions"]["parse"], json!([]));
    assert!(!payload.to_string().contains("private feedback"));
    assert!(!payload.to_string().contains("reply@"));
    finish(&mut db, &notice, Outcome::RateLimited(5), 101).unwrap();
    assert!(claim(&mut db, 105, "current").unwrap().is_none());
    let retry = claim(&mut db, 106, "current").unwrap().unwrap();
    assert_eq!(retry.attempts, 2);

    assert!(claim(&mut db, 166, "current").unwrap().is_none());
    finish(&mut db, &retry, Outcome::Sent, 167).unwrap();
    let status: String = db.query_row("SELECT relay_state FROM feedback WHERE id='notice'", [], |row| row.get(0)).unwrap();
    assert_eq!(status, "unconfirmed");
    let rotated: String = db.query_row("SELECT relay_state FROM feedback WHERE id='rotated'", [], |row| row.get(0)).unwrap();
    assert_eq!(rotated, "cancelled");
}
