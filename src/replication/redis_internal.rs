//! What a Redis 8.12 master sends its replicas, and writes into its AOF,
//! that no client may send it (internal commands, unknown to a client).
//!
//! Redis 8.12 keeps a bitmap either as a string or as roaring containers
//! (its `TYPE` `bitmap`), and its master tells its replicas which:
//!
//! - `BITCONVERT key`: the key's string becomes a roaring bitmap of the same
//!   bits; a key that is not there becomes an empty one. Sent before the
//!   `SETBIT` or `BITFIELD` that made the master convert it.
//! - `BITROAROP op dest key...`: `BITOP`, its result kept as a roaring
//!   bitmap.
//!
//! KiviDB keeps every bitmap as a string, so a bitmap's bits are all there
//! is to follow: `BITROAROP` is applied as `BITOP`, and `BITCONVERT` as
//! `SET key "" NX`, which makes the empty bitmap of a key that is not there
//! and leaves any other as it is.

/// Whether a command is one of those [`translate`] rewrites.
pub(crate) fn is_internal<A: AsRef<[u8]>>(cmd: &[A]) -> bool {
    match cmd.first().map(AsRef::as_ref) {
        Some(name) => {
            (name.eq_ignore_ascii_case(b"BITROAROP") && cmd.len() >= 4)
                || (name.eq_ignore_ascii_case(b"BITCONVERT") && cmd.len() == 2)
        }
        None => false,
    }
}

/// The command as it is applied here: `BITROAROP` as `BITOP`, `BITCONVERT`
/// as `SET key "" NX`. Any other is left as it is.
pub(crate) fn translate(cmd: Vec<&[u8]>) -> Vec<&[u8]> {
    if !is_internal(&cmd) {
        return cmd;
    }
    if cmd[0].eq_ignore_ascii_case(b"BITROAROP") {
        let mut cmd = cmd;
        cmd[0] = &b"BITOP"[..];
        return cmd;
    }
    vec![&b"SET"[..], cmd[1], &b""[..], &b"NX"[..]]
}

/// [`translate`], for a command owned.
pub(crate) fn translate_owned(cmd: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    if !is_internal(&cmd) {
        return cmd;
    }
    translate(cmd.iter().map(Vec::as_slice).collect())
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redis_8_12_bitmap_commands_are_applied_as_string_ones() {
        assert_eq!(
            translate(vec![&b"BITROAROP"[..], b"OR", b"d", b"a", b"b"]),
            vec![&b"BITOP"[..], b"OR", b"d", b"a", b"b"]
        );
        assert_eq!(
            translate(vec![&b"bitconvert"[..], b"k"]),
            vec![&b"SET"[..], b"k", b"", b"NX"]
        );
        // Forms Redis never sends, and every other command: as they are.
        for cmd in [
            vec![&b"BITCONVERT"[..]],
            vec![&b"BITCONVERT"[..], b"a", b"b"],
            vec![&b"BITROAROP"[..], b"OR", b"d"],
            vec![&b"SETBIT"[..], b"k", b"1", b"1"],
        ] {
            assert_eq!(translate(cmd.clone()), cmd);
        }
        assert_eq!(
            translate_owned(vec![b"BITCONVERT".to_vec(), b"k".to_vec()]),
            [b"SET".to_vec(), b"k".to_vec(), Vec::new(), b"NX".to_vec()]
        );
    }
}
