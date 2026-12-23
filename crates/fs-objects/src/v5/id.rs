//! Ids: monotonic `UUIDv7` object ids. The clock is `fs_kernel_types::Clock` (one clock type for everyone; move 8): a caller hands the
//! milliseconds of its clock to `new_id`.
//!
//! Pattern: Factory (an id from a time and OS randomness).

use std::sync::{Mutex, PoisonError};

use fs_kernel_types::ObjectId;

use super::error::{Error, Result};

/// Last `(ms, counter)` handed out in this process: ids made here only grow, whatever the clock does.
static LAST: Mutex<(u64, u16)> = Mutex::new((0, 0));

/// Random bytes from the OS. Without them there is no id: a clock and a process number are not randomness, and an
/// id that may repeat on another device is worse than a refused write.
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0_u8; N];
    getrandom::fill(&mut b)
        .map_err(|e| Error::Unavailable(format!("no OS randomness for an object id: {e}")))?;
    Ok(b)
}

/// A new object id, `UUIDv7` (RFC 9562): 48 bit milliseconds, version 7, a 12 bit counter (random start in each new
/// millisecond, then +1), variant bits and 62 random bits. Unique across processes and devices by the randomness,
/// strictly increasing within one process by the counter; a clock that goes back keeps the last millisecond.
///
/// # Errors
/// `Unavailable` when the OS gives no randomness.
pub fn new_id(now_ms: i64) -> Result<ObjectId> {
    let now = u64::try_from(now_ms).unwrap_or(0) & 0xFFFF_FFFF_FFFF;
    let (ms, seq) = {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let start = u16::from_be_bytes(random::<2>()?) & 0x7FF;
        let next = if now > last.0 {
            (now, start)
        } else if last.1 >= 0xFFF {
            (last.0 + 1, start)
        } else {
            (last.0, last.1 + 1)
        };
        *last = next;
        next
    };
    let mut b = [0_u8; 16];
    b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    b[6] = 0x70 | u8::try_from(seq >> 8).unwrap_or(0);
    b[7] = u8::try_from(seq & 0xFF).unwrap_or(0);
    b[8..].copy_from_slice(&random::<8>()?);
    b[8] = (b[8] & 0x3F) | 0x80;
    Ok(ObjectId(b))
}

/// A new id that is STRICTLY ABOVE `floor` (the highest activity id the store has seen), whatever the clock of this process says.
///
/// `new_id` only rises inside one process; a restart with the clock behind, or a second writer process, can mint a smaller id than a reader's
/// cursor holds. The store therefore passes the stored high-water mark: when the fresh id is not above it, the id is built from the floor
/// (same millisecond, counter + 1; at the end of the counter the next millisecond) with fresh randomness.
///
/// # Errors
/// `Unavailable` when the OS gives no randomness.
pub fn new_id_above(now_ms: i64, floor: Option<ObjectId>) -> Result<ObjectId> {
    let fresh = new_id(now_ms)?;
    let Some(f) = floor else { return Ok(fresh) };
    if fresh.0 > f.0 {
        return Ok(fresh);
    }
    let ms = u64::from_be_bytes([0, 0, f.0[0], f.0[1], f.0[2], f.0[3], f.0[4], f.0[5]]);
    let seq = (u16::from(f.0[6] & 0x0F) << 8) | u16::from(f.0[7]);
    let (ms, seq) = if seq >= 0xFFF {
        (ms + 1, u16::from_be_bytes(random::<2>()?) & 0x7FF)
    } else {
        (ms, seq + 1)
    };
    let mut b = [0_u8; 16];
    b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    b[6] = 0x70 | u8::try_from(seq >> 8).unwrap_or(0);
    b[7] = u8::try_from(seq & 0xFF).unwrap_or(0);
    b[8..].copy_from_slice(&random::<8>()?);
    b[8] = (b[8] & 0x3F) | 0x80;
    Ok(ObjectId(b))
}

/// The v4 id of a v5 id (the only place where `uuid` shows: the edge to the v4 API).
///
/// # Errors
/// `Invalid` when the bytes are not a `UUIDv7` (an id from [`new_id`] always is).
pub fn to_v4(id: ObjectId) -> crate::Result<crate::ObjectId> {
    Ok(crate::ObjectId::from_uuid(uuid::Uuid::from_bytes(id.0))?)
}

/// The v5 id of a v4 id.
#[must_use]
pub fn from_v4(id: crate::ObjectId) -> ObjectId {
    ObjectId(*id.as_uuid().as_bytes())
}
