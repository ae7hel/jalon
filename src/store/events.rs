//! The event writer of SPEC 4.6: one `Event` node per change, in the same
//! transaction, with a sequence number taken from `Meta.next_seq`.

use relate::Connection;

use crate::error::AppError;
use crate::store::query::{params, put_int, put_str};

const Q_EVENT: &str = "CREATE (:Event {seq: $seq, at: $at, kind: $kind, target: $target, \
     session: $session, detail: $detail})";
const Q_BUMP: &str = "MATCH (m:Meta) SET m.next_seq = $next";

pub fn write(
    conn: &mut Connection,
    next_seq: &mut i64,
    kind: &str,
    target: &str,
    session: &str,
    detail: &str,
    at: i64,
) -> Result<(), AppError> {
    let seq = *next_seq;
    let mut p = params();
    put_int(&mut p, "seq", seq);
    put_int(&mut p, "at", at);
    put_str(&mut p, "kind", kind);
    put_str(&mut p, "target", target);
    put_str(&mut p, "session", session);
    put_str(&mut p, "detail", detail);
    conn.query_with_params(Q_EVENT, p)?;
    let mut bump = params();
    put_int(&mut bump, "next", seq + 1);
    conn.query_with_params(Q_BUMP, bump)?;
    *next_seq = seq + 1;
    Ok(())
}
