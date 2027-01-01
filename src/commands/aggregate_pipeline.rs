// Reusable aggregation pipeline runner.
//
// FT.AGGREGATE and FT.HYBRID both end with a sequence of pipeline clauses
// (LOAD / GROUPBY+REDUCE / APPLY / FILTER / SORTBY / LIMIT) operating on
// a Vec<Row>. The grammar is identical; only the row-source differs:
//   - FT.AGGREGATE: rows from a keyspace walk
//   - FT.HYBRID:    rows from fused-and-paged hybrid results, post-LOAD
//
// This module holds the parser-and-executor for the pipeline tail. Both
// commands build their initial Vec<Row> however they want, then call
// `run(rows, cmd, start_idx)`.
//
// The input row buffer is consumed (moved in) and the result is returned
// — same value-passing pattern the inline ft_aggregate code already uses.

pub type Row = ahash::AHashMap<String, String>;

// ── Numbers ─────────────────────────────────────────────────────────────────
//
// A row's values are strings, but a number the pipeline computed, or read
// from a NUMERIC field, is a number to the steps after it (they work on the
// double, not on the text of it), and is written as Redis writes a double:
// as an integer when it is one (and fits), else with 12 significant digits
// (`1.20376952202`). So a number is held in a row as this marker and its 16
// hex digits of bits, and written as text only where the reply is
// (`value_reply`), or where a step takes it as text (`text_of`).

pub(crate) const NUMBER: char = '\u{2}';

/// `x` as a row holds a number.
pub(crate) fn number_value(x: f64) -> String {
    format!("{NUMBER}{:016x}", x.to_bits())
}

/// The number a row value is, if it is held as one.
pub(crate) fn held_number(value: &str) -> Option<f64> {
    let digits = value.strip_prefix(NUMBER)?;
    // Exactly the 16 lower case hex digits of the bits: no sign, no space.
    if digits.len() != 16 {
        return None;
    }
    let mut bits = 0u64;
    for b in digits.bytes() {
        let nibble = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            _ => return None,
        };
        bits = bits << 4 | u64::from(nibble);
    }
    Some(f64::from_bits(bits))
}

/// What a stored text that starts with one of the row's markers is given in
/// front of it, so that it is not taken for what the marker marks.
pub(crate) const ESCAPE: char = '\u{3}';

/// Whether a row's value is a list a reducer made.
pub(crate) fn is_nested(value: &str) -> bool {
    value.starts_with(NESTED)
}

/// `raw`, a value as a document holds it, as a row holds it: with [`ESCAPE`]
/// in front if it starts with a marker.
pub(crate) fn escaped(raw: &str) -> std::borrow::Cow<'_, str> {
    if raw.starts_with([NUMBER, NESTED, ESCAPE]) {
        std::borrow::Cow::Owned(format!("{ESCAPE}{raw}"))
    } else {
        std::borrow::Cow::Borrowed(raw)
    }
}

/// A document's value as a row holds it: text as it is, and any other bytes
/// as [`crate::key_bytes::text_of`] keeps them, which the reply writes back
/// as they were.
pub(crate) fn document_value(raw: &[u8]) -> String {
    escaped(&crate::key_bytes::text_of(raw)).into_owned()
}

// ── A value and the form it is shown in ──────────────────────────────────────
//
// From dialect 3 on a value of a JSON document is shown as the array of what
// its path finds (`[10]`), while every step reads the first of them (`10`), as
// in Redis. The row holds what the steps read under the field's name, and the
// form beside it under a name of its own, which begins with `__` as the names
// no reply shows do (a coordinator of an earlier version leaves it out too). A
// value that is passed on whole (`APPLY "@price" AS p`, a property grouped by,
// `FIRST_VALUE`, `TOLIST`, ...) takes its form along.

const SHOWN: &str = "__\u{4}";

/// The name a row holds the shown form of its value `name` under.
fn shown_key(name: &str) -> String {
    format!("{SHOWN}{name}")
}

/// A row's value `name` as it is shown: its form, if it has one.
fn shown_value<'a>(row: &'a Row, name: &str, shown: &str) -> Option<&'a String> {
    let value = row.get(name)?;
    Some(row.get(shown).unwrap_or(value))
}

/// `value` into the row as `name`, in place of one there and of its form.
pub(crate) fn set_value(row: &mut Row, name: String, value: String) {
    row.remove(&shown_key(&name));
    row.insert(name, value);
}

/// Each value of a row that has a form of its own, in that form: for the
/// reply, when no step is left to read it.
pub(crate) fn show_forms(row: &mut Row) {
    let forms: Vec<String> = row
        .keys()
        .filter(|name| name.starts_with(SHOWN))
        .cloned()
        .collect();
    for held in forms {
        if let Some(form) = row.remove(&held) {
            row.insert(held[SHOWN.len()..].to_string(), form);
        }
    }
}

/// The rows of a cluster's masters, all in one form: those of a master of an
/// earlier version come with no form of their own, and then none is shown,
/// as that version shows them.
pub(crate) fn level_forms(rows: &mut [Row], schema: &[crate::vector::SchemaField]) {
    let fields: Vec<(&str, String)> = schema
        .iter()
        .filter(|f| !f.options.sortable)
        .map(|f| (f.attribute(), shown_key(f.attribute())))
        .collect();
    let plain = |row: &Row| {
        fields
            .iter()
            .any(|(name, shown)| row.contains_key(*name) && !row.contains_key(shown))
    };
    if rows.iter().any(plain) {
        for row in rows {
            row.retain(|name, _| !name.starts_with(SHOWN));
        }
    }
}

/// What the steps of a command read of each document: a row holds no more of
/// what is costly to hold (bytes that are not text, such as a vector's, and
/// the values of a JSON document).
pub(crate) struct Wanted {
    names: ahash::AHashSet<String>,
    /// JSONPaths a `LOAD` names.
    paths: Vec<String>,
    /// `LOAD *`.
    pub all: bool,
    /// `FIELDS *` of a `COLLECT`: every field the schema names.
    every: bool,
    /// An expression did not parse: what it reads is not known.
    unknown: bool,
}

impl Wanted {
    /// Of the clauses from `cmd[start]` on, each read as the step it is runs
    /// it.
    pub fn of(cmd: &[&[u8]], start: usize) -> Self {
        let mut wanted = Wanted {
            names: ahash::AHashSet::new(),
            paths: Vec::new(),
            all: false,
            every: false,
            unknown: false,
        };
        let mut i = start;
        while i < cmd.len() {
            match cmd[i].to_ascii_uppercase().as_slice() {
                b"LOAD" if cmd.get(i + 1).is_some_and(|a| *a == b"*") => wanted.all = true,
                b"LOAD" => {
                    for (name, _) in loaded(cmd, i) {
                        if name.starts_with('$') {
                            wanted.paths.push(name.clone());
                        }
                        wanted.names.insert(name);
                    }
                }
                b"GROUPBY" => {
                    let (_, props, reducers) = parse_groupby(cmd, i);
                    wanted.names.extend(props);
                    for reducer in reducers {
                        wanted.every |= reducer
                            .args
                            .windows(2)
                            .any(|w| w[0].eq_ignore_ascii_case("FIELDS") && w[1] == "*");
                        wanted.names.extend(reducer.args);
                    }
                }
                b"SORTBY" => {
                    let from = step(cmd, i, 2);
                    for raw in &cmd[from..step(cmd, from, count_at(cmd, i + 1))] {
                        let name = String::from_utf8_lossy(raw);
                        wanted
                            .names
                            .insert(name.trim_start_matches('@').to_string());
                    }
                }
                b"APPLY" | b"FILTER" => match cmd.get(i + 1).map(|expr| parse_step(expr)) {
                    Some(Ok(expr)) => expr.each_field(&mut |name| {
                        wanted.names.insert(name.to_string());
                    }),
                    _ => wanted.unknown = true,
                },
                _ => {}
            }
            i = clause_end(cmd, i);
        }
        wanted
    }

    pub fn names(&self, name: &str) -> bool {
        self.unknown || self.names.contains(name)
    }
}

/// What the `LOAD n ...` at `cmd[at]` names: each field or path, and the name
/// it is given (`AS`), its own if none.
fn loaded(cmd: &[&[u8]], at: usize) -> Vec<(String, String)> {
    let name = |raw: &[u8]| {
        String::from_utf8_lossy(raw)
            .trim_start_matches('@')
            .to_string()
    };
    let mut i = step(cmd, at, 2);
    let end = step(cmd, i, count_at(cmd, at + 1));
    let mut out = Vec::new();
    while i < end {
        let field = name(cmd[i]);
        i += 1;
        let mut label = field.clone();
        if i + 1 < end && cmd[i].eq_ignore_ascii_case(b"AS") {
            label = name(cmd[i + 1]);
            i += 2;
        }
        out.push((field, label));
    }
    out
}

/// The fields of a document into its row: of a hash, its fields, by their
/// names; of a JSON document (`doc`), the values of the schema's fields, by
/// their attributes, and of the paths a `LOAD` names, and the document itself
/// as `$` with `LOAD *`; from dialect 3 on with the form `FT.SEARCH` returns
/// each in beside it. A NUMERIC field's value is a number in the row
/// (`numeric` has the names of those), and written as Redis writes one.
pub(crate) fn load_document(
    row: &mut Row,
    def: &crate::vector::IndexDef,
    fields: &crate::vector::Fields,
    doc: Option<&crate::json_tree::Value>,
    numeric: &ahash::AHashSet<String>,
    wanted: &Wanted,
    dialect: u8,
) {
    let number = |name: &str, text: &str| -> Option<String> {
        if numeric.is_empty() || !numeric.contains(name) {
            return None;
        }
        text.trim().parse::<f64>().ok().map(number_value)
    };
    let Some(doc) = doc else {
        for (name, value) in fields.iter() {
            // A row's names are text (`key_bytes::text_of`).
            let name = crate::key_bytes::text_of(name);
            let held = match std::str::from_utf8(&value) {
                Ok(text) => number(&name, text).unwrap_or_else(|| document_value(text.as_bytes())),
                Err(_) if wanted.all || wanted.names(&name) => document_value(&value),
                // A vector, as a rule, that nothing reads.
                Err(_) => continue,
            };
            row.insert(name.into_owned(), held);
        }
        return;
    };
    // The dialect whose values the steps read, whatever is shown.
    const READ: u8 = 2;
    let forms = dialect > READ;
    for field in &def.fields {
        let name = field.attribute();
        if !wanted.every && !wanted.names(name) {
            continue;
        }
        let sortable = field.options.sortable;
        let value = |dialect| crate::vector::json_return_value(doc, &field.name, dialect, sortable);
        let Some(read) = value(READ) else {
            continue;
        };
        if forms
            && !sortable
            && let Some(form) = value(dialect)
        {
            row.insert(shown_key(name), document_value(&form));
        }
        let held = std::str::from_utf8(&read)
            .ok()
            .and_then(|text| number(name, text))
            .unwrap_or_else(|| document_value(&read));
        row.insert(name.to_string(), held);
    }
    for path in &wanted.paths {
        let value = |dialect| crate::vector::json_return_value(doc, path, dialect, false);
        if !row.contains_key(path)
            && let Some(read) = value(READ)
        {
            row.insert(path.clone(), document_value(&read));
            if forms && let Some(form) = value(dialect) {
                row.insert(shown_key(path), document_value(&form));
            }
        }
    }
    if wanted.all {
        let whole = crate::vector::json_whole(doc, READ);
        row.insert("$".to_string(), document_value(&whole));
        if forms {
            let form = crate::vector::json_whole(doc, dialect);
            row.insert(shown_key("$"), document_value(&form));
        }
    }
}

/// A row value as a number: one held as a number, or text that reads as one.
pub(crate) fn as_number(value: &str) -> Option<f64> {
    held_number(value).or_else(|| value.parse::<f64>().ok())
}

/// A row value as text: a number as Redis writes it, anything else as it is.
pub(crate) fn text_of(value: &str) -> std::borrow::Cow<'_, str> {
    if let Some(text) = value.strip_prefix(ESCAPE) {
        return std::borrow::Cow::Borrowed(text);
    }
    match held_number(value) {
        Some(x) => std::borrow::Cow::Owned(redis_number_text(x)),
        None => std::borrow::Cow::Borrowed(value),
    }
}

/// A double as Redis writes it in an aggregate reply: an integer when it is
/// one that fits in 64 bits (`%lld`), else `%.12g`; `nan`, `-nan`, `inf` and
/// `-inf` for the rest, the sign of a NaN as the C library prints it.
pub(crate) fn redis_number_text(x: f64) -> String {
    let mut out = String::new();
    write_redis_number(x, &mut out);
    out
}

/// A stack buffer for the 12 significant digits of a double in exponent
/// form (`-1.23456789012e-308`, 19 bytes at most).
struct Digits {
    bytes: [u8; 32],
    len: usize,
}

impl std::fmt::Write for Digits {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.len + s.len();
        if end > self.bytes.len() {
            return Err(std::fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// [`redis_number_text`], written at the end of `out`: the 12 digits are
/// asked for once, in exponent form, and laid out as `%.12g` lays them out
/// (fixed for an exponent of -4 to 11, else exponent form; trailing zeros
/// off), with no second formatting, no split and no parse.
pub(crate) fn write_redis_number(x: f64, out: &mut String) {
    use std::fmt::Write;
    if x.is_nan() {
        out.push_str(if x.is_sign_negative() { "-nan" } else { "nan" });
        return;
    }
    if x.is_infinite() {
        out.push_str(if x > 0.0 { "inf" } else { "-inf" });
        return;
    }
    if x == x.trunc() && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&x) {
        let _ = write!(out, "{}", x as i64);
        return;
    }
    let mut buf = Digits {
        bytes: [0; 32],
        len: 0,
    };
    let _ = write!(buf, "{x:.11e}");
    let text = &buf.bytes[..buf.len];
    let (negative, text) = match text.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, text),
    };
    // `d.ddddddddddde[-]x`: the 12 digits, then the exponent.
    let mut digits = [0u8; 12];
    digits[0] = text[0];
    digits[1..].copy_from_slice(&text[2..13]);
    let (exp_negative, exp_digits) = match text[14..].split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, &text[14..]),
    };
    let mut exponent = 0i32;
    for &b in exp_digits {
        exponent = exponent * 10 + i32::from(b - b'0');
    }
    if exp_negative {
        exponent = -exponent;
    }
    // Trailing zeros of the digits are not written (the first is not zero).
    let mut used = digits.len();
    while used > 1 && digits[used - 1] == b'0' {
        used -= 1;
    }
    let digits = std::str::from_utf8(&digits[..used]).unwrap_or("0");
    if negative {
        out.push('-');
    }
    if !(-4..12).contains(&exponent) {
        out.push_str(&digits[..1]);
        if used > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        let _ = write!(
            out,
            "e{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
    } else if exponent < 0 {
        out.push_str("0.");
        for _ in 0..(-exponent - 1) {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        // The digits before the point, zeros where the digits ran out, then
        // the rest of them after it.
        let before = exponent as usize + 1;
        if used <= before {
            out.push_str(digits);
            for _ in used..before {
                out.push('0');
            }
        } else {
            out.push_str(&digits[..before]);
            out.push('.');
            out.push_str(&digits[before..]);
        }
    }
}

// ── Values that are not strings ──────────────────────────────────────────────
//
// A row's values are strings, which is what nearly every stage of a
// pipeline makes and reads. Two reducers make something else: `TOLIST` and
// `RANDOM_SAMPLE` a list, `COLLECT` a list of documents. Those travel as a
// string too — this marker, then JSON — and are unpacked where the reply is
// written.

const NESTED: char = '\u{1}';

fn nested(value: &serde_json::Value) -> String {
    format!("{NESTED}{value}")
}

/// One value of a row, as the reply carries it: a string, or for a nested
/// value arrays within arrays (an entry of a `COLLECT` is name, value, name,
/// value … under RESP2 and a map under RESP3).
pub fn value_reply(value: &str, resp: u8) -> Vec<u8> {
    use crate::key_bytes::bytes_of;
    use crate::resp::write::{resp_array, resp_bulk, resp_bulk_str, resp_map_for};
    fn write(value: &serde_json::Value, resp: u8) -> Vec<u8> {
        match value {
            serde_json::Value::String(s) => resp_bulk(&bytes_of(s)),
            serde_json::Value::Array(items) => {
                resp_array(items.iter().map(|item| write(item, resp)).collect())
            }
            serde_json::Value::Object(entries) => resp_map_for(
                resp,
                entries
                    .iter()
                    .flat_map(|(name, value)| [resp_bulk_str(name), write(value, resp)])
                    .collect(),
            ),
            other => resp_bulk_str(&other.to_string()),
        }
    }
    match value
        .strip_prefix(NESTED)
        .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
    {
        Some(value) => write(&value, resp),
        None => resp_bulk(&bytes_of(&text_of(value))),
    }
}

/// [`value_reply`] written at the end of `out`; `scratch` holds the text of a
/// held number and is cleared on the way in.
pub(crate) fn write_value_reply(out: &mut Vec<u8>, value: &str, resp: u8, scratch: &mut String) {
    use crate::resp::write::push_header;
    if value.starts_with(NESTED) {
        out.extend_from_slice(&value_reply(value, resp));
        return;
    }
    let text: &str = if let Some(text) = value.strip_prefix(ESCAPE) {
        text
    } else if let Some(x) = held_number(value) {
        scratch.clear();
        write_redis_number(x, scratch);
        scratch.as_str()
    } else {
        value
    };
    let bytes = crate::key_bytes::bytes_of(text);
    push_header(out, b'$', bytes.len());
    out.extend_from_slice(&bytes);
    out.extend_from_slice(b"\r\n");
}

/// Rows in the order `keys` gives: each a field and whether ascending.
/// Values that are both numbers compare as numbers.
fn sort_rows(rows: &mut [&Row], keys: &[(String, bool)]) {
    rows.sort_by(|a, b| compare_rows(a, b, keys));
}

fn compare_rows(a: &Row, b: &Row, keys: &[(String, bool)]) -> std::cmp::Ordering {
    for (field, ascending) in keys {
        let va = a.get(field).map(|s| s.as_str()).unwrap_or("");
        let vb = b.get(field).map(|s| s.as_str()).unwrap_or("");
        let ord = match (as_number(va), as_number(vb)) {
            (Some(na), Some(nb)) => na.total_cmp(&nb),
            _ => {
                let (ta, tb) = (text_of(va), text_of(vb));
                crate::key_bytes::bytes_of(&ta).cmp(&crate::key_bytes::bytes_of(&tb))
            }
        };
        let ord = if *ascending { ord } else { ord.reverse() };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

/// `field [ASC | DESC] …` — sort keys, as `SORTBY` gives them.
fn parse_sort_keys(words: &[String]) -> Vec<(String, bool)> {
    let mut keys = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let field = words[i].trim_start_matches('@').to_string();
        i += 1;
        let mut ascending = true;
        if let Some(direction) = words.get(i) {
            if direction.eq_ignore_ascii_case("ASC") {
                i += 1;
            } else if direction.eq_ignore_ascii_case("DESC") {
                ascending = false;
                i += 1;
            }
        }
        keys.push((field, ascending));
    }
    keys
}

/// The number at `cmd[i]`, or 0. A count is the client's word: no more
/// than the arguments after it.
fn count_at(cmd: &[&[u8]], i: usize) -> usize {
    cmd.get(i)
        .and_then(|b| std::str::from_utf8(b).ok())
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0)
        .min(cmd.len())
}

/// `at + n`, and no further than the end of `cmd`.
fn step(cmd: &[&[u8]], at: usize, n: usize) -> usize {
    at.saturating_add(n).min(cmd.len())
}

/// The options that are a word alone, and those that take one value. Of the
/// ones Redis takes in `FT.AGGREGATE`, those that change nothing here are
/// taken too, and `WITHSCHEMA`, which redis-py can send.
const WORD_OPTIONS: [&str; 12] = [
    "VERBATIM",
    "ADDSCORES",
    "NOSTOPWORDS",
    "WITHSCORES",
    "EXPLAINSCORE",
    "NOCONTENT",
    "INORDER",
    "WITHRAWIDS",
    "WITHCOUNT",
    "WITHOUTCOUNT",
    "WITHSCHEMA",
    "_NUM_SSTRING",
];
const VALUE_OPTIONS: [&str; 9] = [
    "DIALECT",
    "SCORER",
    "TIMEOUT",
    "LANGUAGE",
    "SLOP",
    "FORMAT",
    "PAYLOAD",
    "EXPANDER",
    "BM25STD_TANH_FACTOR",
];

/// Whether every word of the command from `cmd[start]` on is a clause, an
/// option or part of one, as Redis has it: a word that is not, such as what
/// follows a `FILTER`'s one argument, is an error and not left out. Not for a
/// command another master sends on, which may say what this release does not
/// know (`cluster::search`).
pub fn check_known(cmd: &[&[u8]], start: usize) -> Result<(), String> {
    let mut i = start;
    while i < cmd.len() {
        let clause = String::from_utf8_lossy(cmd[i]).to_ascii_uppercase();
        match clause.as_str() {
            "LOAD" | "GROUPBY" | "APPLY" | "FILTER" | "SORTBY" | "LIMIT" | "PARAMS"
            | "WITHCURSOR" => {}
            word if WORD_OPTIONS.contains(&word) => {}
            word if VALUE_OPTIONS.contains(&word) => {
                if i + 1 >= cmd.len() {
                    return Err(none_provided(word));
                }
            }
            // They say which documents or fields the query is held to.
            "INKEYS" | "INFIELDS" => {
                return Err(format!("{clause} is not supported by FT.AGGREGATE"));
            }
            _ => {
                return Err(format!(
                    "Unknown argument `{}` at position {i} for <main>",
                    String::from_utf8_lossy(cmd[i])
                ));
            }
        }
        i = clause_end(cmd, i);
    }
    Ok(())
}

thread_local! {
    /// Why the steps that ran last on this thread gave no answer.
    static REFUSED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// The error of the steps that ran last on this thread ([`run_from`]), if
/// they were given up.
pub fn refused() -> Option<&'static str> {
    REFUSED.take()
}

/// Where the clause at `cmd[i]` ends: what [`run_within`] steps over for it,
/// without running it. Always past `i`, and never past the end of `cmd`.
fn clause_end(cmd: &[&[u8]], i: usize) -> usize {
    let is = |at: usize, word: &str| {
        cmd.get(at)
            .is_some_and(|a| a.eq_ignore_ascii_case(word.as_bytes()))
    };
    let clause = String::from_utf8_lossy(cmd[i]).to_ascii_uppercase();
    let end = match clause.as_str() {
        "LOAD" if cmd.get(i + 1).is_some_and(|a| *a == b"*") => step(cmd, i, 2),
        "LOAD" | "PARAMS" => step(cmd, step(cmd, i, 2), count_at(cmd, i + 1)),
        "GROUPBY" => {
            let mut at = step(cmd, step(cmd, i, 2), count_at(cmd, i + 1));
            while is(at, "REDUCE") {
                at = step(cmd, step(cmd, at, 3), count_at(cmd, at + 2));
                if is(at, "AS") {
                    at = step(cmd, at, 2);
                }
            }
            at
        }
        "APPLY" if is(i + 2, "AS") => step(cmd, i, 4),
        "APPLY" | "FILTER" => step(cmd, i, 2),
        _ if VALUE_OPTIONS.contains(&clause.as_str()) => step(cmd, i, 2),
        "SORTBY" => {
            let at = step(cmd, step(cmd, i, 2), count_at(cmd, i + 1));
            if is(at, "MAX") { step(cmd, at, 2) } else { at }
        }
        "LIMIT" => step(cmd, i, 3),
        "WITHCURSOR" => {
            let mut at = i + 1;
            while is(at, "COUNT") || is(at, "MAXIDLE") {
                at = step(cmd, at, 2);
            }
            at
        }
        _ => i + 1,
    };
    end.max(i + 1)
}

/// The clauses from `cmd[start]` on, checked before any of them is run or
/// stepped over: every count a clause gives (`LOAD n`, `GROUPBY n`, a
/// `REDUCE`'s `nargs`, `SORTBY n`, `PARAMS n`) is a number of the size
/// Redis takes, and no more than the arguments left; `SORTBY`'s `MAX`,
/// `LIMIT`'s two numbers and `WITHCURSOR`'s `COUNT` and `MAXIDLE` are
/// numbers; the expressions of `APPLY` and `FILTER` are read whole, and an
/// `APPLY`'s `AS` has its name. The errors are Redis 8.10's, without its `SEARCH_PARSE_ARGS`
/// code, as the other search errors here are.
pub fn check(cmd: &[&[u8]], start: usize) -> Result<(), String> {
    let is = |at: usize, word: &str| {
        cmd.get(at)
            .is_some_and(|a| a.eq_ignore_ascii_case(word.as_bytes()))
    };
    let mut i = start;
    while i < cmd.len() {
        let clause = String::from_utf8_lossy(cmd[i]).to_ascii_uppercase();
        i = match clause.as_str() {
            "LOAD" if cmd.get(i + 1).is_some_and(|a| *a == b"*") => i + 2,
            "LOAD" | "PARAMS" => i + 2 + clause_count(cmd, i + 1, &clause)?,
            "GROUPBY" => {
                let mut at = i + 2 + clause_count(cmd, i + 1, "GROUPBY")?;
                while is(at, "REDUCE") {
                    let Some(function) = cmd.get(at + 1) else {
                        return Err(none_provided("REDUCE"));
                    };
                    let function = String::from_utf8_lossy(function).to_ascii_uppercase();
                    at += 3 + clause_count(cmd, at + 2, &function)?;
                    if is(at, "AS") {
                        at += 2;
                    }
                }
                at
            }
            "SORTBY" => {
                let at = i + 2 + clause_count(cmd, i + 1, "SORTBY")?;
                if is(at, "MAX") {
                    let max = cmd.get(at + 1).ok_or_else(|| none_provided("MAX"))?;
                    std::str::from_utf8(max)
                        .ok()
                        .and_then(|s| s.parse::<u32>().ok())
                        .ok_or_else(|| not_converted("MAX"))?;
                    at + 2
                } else {
                    at
                }
            }
            "LIMIT" => {
                let number = |at: usize| {
                    cmd.get(at)
                        .and_then(|a| std::str::from_utf8(a).ok())
                        .and_then(|s| s.parse::<i64>().ok())
                        // `strtoll`'s overflow, to Redis, as `i64::MAX` is.
                        .is_some_and(|n| (0..i64::MAX).contains(&n))
                };
                if !number(i + 1) || !number(i + 2) {
                    return Err("LIMIT needs two numeric arguments".to_string());
                }
                i + 3
            }
            "WITHCURSOR" => {
                let mut at = i + 1;
                while is(at, "COUNT") || is(at, "MAXIDLE") {
                    let what = String::from_utf8_lossy(cmd[at]).to_ascii_uppercase();
                    clause_number(cmd, at + 1, &what)?;
                    at += 2;
                }
                at
            }
            "APPLY" | "FILTER" => {
                let Some(expr) = cmd.get(i + 1) else {
                    return Err(none_provided("APPLY/FILTER"));
                };
                parse_step(expr)?;
                if clause == "APPLY" && is(i + 2, "AS") {
                    let name = cmd.get(i + 3).ok_or("AS needs argument")?;
                    std::str::from_utf8(name)
                        .map_err(|_| "The name after AS must be valid UTF-8")?;
                }
                clause_end(cmd, i)
            }
            _ => clause_end(cmd, i),
        };
    }
    Ok(())
}

/// The expression of an `APPLY` or a `FILTER`.
fn parse_step(expr: &[u8]) -> Result<crate::commands::expr::Expr, String> {
    let text = std::str::from_utf8(expr).map_err(|_| "An expression must be valid UTF-8")?;
    crate::commands::expr::parse(text)
}

fn none_provided(what: &str) -> String {
    format!("Bad arguments for {what}: Expected an argument, but none provided")
}

fn not_converted(what: &str) -> String {
    format!("Bad arguments for {what}: Could not convert argument to expected type")
}

/// The number at `cmd[at]`, as Redis reads the number of a clause: an
/// integer, from 0 to `u32::MAX`.
fn clause_number(cmd: &[&[u8]], at: usize, what: &str) -> Result<usize, String> {
    let raw = cmd.get(at).ok_or_else(|| none_provided(what))?;
    let n = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        // Redis reads the number with `strtoll`, whose overflow it cannot
        // tell from these two.
        .filter(|n| *n != i64::MAX && *n != i64::MIN)
        .ok_or_else(|| {
            if what == "LOAD" {
                "Bad arguments for LOAD: Expected number of fields or `*`".to_string()
            } else {
                not_converted(what)
            }
        })?;
    if !(0..=u32::MAX as i64).contains(&n) {
        return Err(format!(
            "Bad arguments for {what}: Value is outside acceptable bounds"
        ));
    }
    Ok(n as usize)
}

/// The count at `cmd[at]` of the clause `what`: a [`clause_number`], and no
/// more than the arguments after it.
fn clause_count(cmd: &[&[u8]], at: usize, what: &str) -> Result<usize, String> {
    let n = clause_number(cmd, at, what)?;
    if n > cmd.len().saturating_sub(at + 1) {
        return Err(none_provided(what));
    }
    Ok(n)
}

/// Where the option `name` (`TIMEOUT`, ...) is in the clauses from
/// `cmd[start]` on, walked clause by clause as [`run_within`] walks them: a word
/// inside a clause (an `APPLY`'s `AS timeout`, a parameter's name or value,
/// a `FILTER`'s expression) is not the option.
pub fn option_at(cmd: &[&[u8]], start: usize, name: &str) -> Option<usize> {
    let mut i = start;
    while i < cmd.len() {
        if cmd[i].eq_ignore_ascii_case(name.as_bytes()) {
            return Some(i);
        }
        i = clause_end(cmd, i);
    }
    None
}

/// Execute pipeline clauses starting at cmd[start_idx]. Returns the
/// transformed rows. On an unrecognised clause we advance past it (lenient
/// behaviour matching the existing ft_aggregate implementation), which
/// handles tokens like SCORER/DIALECT that ft_search consumes earlier.
///
/// It stops when `deadline` has passed; then the second value is
/// true. A step cut short keeps only what it finished (an `APPLY` the rows
/// it computed, a `FILTER` the rows it found good, a `GROUPBY` the groups
/// of the rows it read, or the groups it reduced), a sort with no time left
/// is left out, and so are the steps after it, but `LIMIT`, which is cheap
/// and bounds the reply. Under [`DEADLINE_EVERY`] rows no step reads the
/// clock.
///
/// [`DEADLINE_EVERY`]: crate::commands::search::DEADLINE_EVERY
pub fn run_within(
    rows: Vec<Row>,
    cmd: &[&[u8]],
    start_idx: usize,
    deadline: Option<std::time::Instant>,
) -> (Vec<Row>, bool) {
    let (rows, cut, _) = run_counted(rows, cmd, start_idx, deadline);
    (rows, cut)
}

/// [`run_within`], and the number of groups the last `GROUPBY` made, before
/// any `LIMIT` or `SORTBY ... MAX` cut them down: it is what Redis reports
/// as the total of a grouped aggregation, so that a client can page through
/// the groups. With no `GROUPBY`, a `SORTBY` gives the number of rows that
/// reached it, which is Redis's total of a sorted aggregation; a `FILTER`
/// after the sort takes off the rows it drops, as in Redis. `None` when
/// there is neither, or a `FILTER` follows a `GROUPBY` with no sort between
/// (Redis's total then depends on how many rows it read before the page was
/// full, and is not the same under RESP2 and RESP3).
pub fn run_counted(
    rows: Vec<Row>,
    cmd: &[&[u8]],
    start_idx: usize,
    deadline: Option<std::time::Instant>,
) -> (Vec<Row>, bool, Option<usize>) {
    run_from(rows, cmd, start_idx, deadline, false, None)
}

/// [`run_counted`] from `cmd[start_idx]` on, given what the steps before
/// it left: whether they were cut short (`cut`: only `LIMIT` runs then) and
/// the number of groups the last `GROUPBY` made. [`StreamGroups`] ran a
/// query's first `GROUPBY` with the scan; the steps after it start here.
pub fn run_from(
    mut rows: Vec<Row>,
    cmd: &[&[u8]],
    start_idx: usize,
    deadline: Option<std::time::Instant>,
    mut cut: bool,
    mut groups: Option<usize>,
) -> (Vec<Row>, bool, Option<usize>) {
    use crate::commands::expr::{Expr, Limits, Stop, TOO_LARGE, eval_row};
    use crate::commands::search::{deadline_due, no_time_for};
    REFUSED.set(None);
    let limits = Limits::new(deadline);
    let mut i = start_idx;
    // Whether a `SORTBY` has run since the last `GROUPBY`.
    let mut sorted = false;
    // The `LIMIT` just before the `SORTBY` that runs next: (offset, count).
    let mut page: Option<(usize, usize)> = None;
    // Whether the `LIMIT` that runs next came just after a `SORTBY`: it
    // pages that one's rows, whatever follows it.
    let mut pages_sort = false;
    let is = |at: usize, word: &str| {
        cmd.get(at)
            .is_some_and(|a| a.eq_ignore_ascii_case(word.as_bytes()))
    };

    while i < cmd.len() {
        let clause = match std::str::from_utf8(cmd[i]) {
            Ok(s) => s.to_ascii_uppercase(),
            Err(_) => {
                i += 1;
                continue;
            }
        };
        if cut && clause != "LIMIT" {
            i = clause_end(cmd, i);
            continue;
        }

        match clause.as_str() {
            "LOAD" => {
                // LOAD count @field [AS name] ... | LOAD *
                // Every field is in the row already; which of them the reply
                // shows is decided where the reply is written. One loaded
                // under another name is there by that name too.
                if !is(i + 1, "*") {
                    let mut named = loaded(cmd, i);
                    named.retain(|(field, label)| field != label);
                    if !named.is_empty() {
                        for row in &mut rows {
                            load_as(row, &named);
                        }
                    }
                }
                i = clause_end(cmd, i);
            }

            "GROUPBY" => {
                let (consumed, new_rows) = run_groupby(rows, cmd, i, deadline, &mut cut);
                rows = new_rows;
                groups = Some(rows.len());
                sorted = false;
                i = consumed;
            }

            "APPLY" => {
                i += 1;
                if let Some(expr_bytes) = cmd.get(i) {
                    // `check` has refused what is no expression.
                    if let Ok(ast) = parse_step(expr_bytes) {
                        i += 1;
                        // Optional AS <alias>
                        let alias = if cmd
                            .get(i)
                            .and_then(|b| std::str::from_utf8(b).ok())
                            .map(|s| s.eq_ignore_ascii_case("AS"))
                            .unwrap_or(false)
                        {
                            i += 1;
                            let a = cmd
                                .get(i)
                                .and_then(|b| std::str::from_utf8(b).ok())
                                .unwrap_or("value")
                                .to_string();
                            i += 1;
                            a
                        } else {
                            // no alias keyword — synthesise from expression
                            String::from_utf8_lossy(expr_bytes).into_owned()
                        };

                        // A value passed on as it is keeps its form.
                        let form_of = match &ast {
                            Expr::Field(name) => Some(shown_key(name)),
                            _ => None,
                        };
                        let shown = shown_key(&alias);
                        let mut seen = 0u32;
                        let mut done = rows.len();
                        for (at, row) in rows.iter_mut().enumerate() {
                            if deadline_due(deadline, &mut seen) {
                                done = at;
                                cut = true;
                                break;
                            }
                            let Some(value) = eval_row(&ast, row, &limits) else {
                                done = at;
                                cut = true;
                                break;
                            };
                            match form_of.as_ref().and_then(|form| row.get(form)).cloned() {
                                Some(form) => row.insert(shown.clone(), form),
                                None => row.remove(&shown),
                            };
                            row.insert(alias.clone(), value.row_string());
                        }
                        rows.truncate(done);
                    } else {
                        i += 1;
                    }
                }
            }

            "FILTER" => {
                let before = rows.len();
                i += 1;
                if let Some(expr_bytes) = cmd.get(i) {
                    // `check` has refused what is no expression; no row
                    // passes one.
                    let ast = parse_step(expr_bytes);
                    if ast.is_err() {
                        rows.clear();
                    }
                    if let Ok(ast) = ast {
                        let mut seen = 0u32;
                        rows.retain(|row| {
                            if !cut && deadline_due(deadline, &mut seen) {
                                cut = true;
                            }
                            !cut && {
                                let value = eval_row(&ast, row, &limits);
                                cut |= value.is_none();
                                value.is_some_and(|value| value.is_truthy())
                            }
                        });
                    }
                    i += 1;
                }
                groups = groups
                    .filter(|_| sorted && !cut)
                    .map(|total| total - (before - rows.len()));
            }

            "SORTBY" => {
                i += 1;
                let nargs = count_at(cmd, i);
                i += 1;

                let mut sort_keys: Vec<(String, bool)> = Vec::new();
                let end = step(cmd, i, nargs);
                while i < end && i < cmd.len() {
                    let field = match std::str::from_utf8(cmd[i]) {
                        Ok(s) => s.trim_start_matches('@').to_string(),
                        Err(_) => {
                            i += 1;
                            continue;
                        }
                    };
                    i += 1;

                    let ascending = if i < end && i < cmd.len() {
                        let dir = std::str::from_utf8(cmd[i])
                            .map(|s| s.to_ascii_uppercase())
                            .unwrap_or_default();
                        match dir.as_str() {
                            "ASC" => {
                                i += 1;
                                true
                            }
                            "DESC" => {
                                i += 1;
                                false
                            }
                            _ => true, // direction omitted, default ASC
                        }
                    } else {
                        true
                    };
                    sort_keys.push((field, ascending));
                }

                if no_time_for(deadline, rows.len()) {
                    cut = true;
                } else {
                    // The rows that reach the sort are the total of a
                    // query with no `GROUPBY` (Redis counts them in the
                    // sorter), whatever `MAX` or `LIMIT` keep of them. A
                    // `SORTBY 0` sorts nothing and counts nothing.
                    if groups.is_none() && !sort_keys.is_empty() {
                        groups = Some(rows.len());
                    }
                    sorted |= !sort_keys.is_empty();
                    // Rows level on every key keep their order so far (that
                    // of their documents' writes, before a GROUPBY), or its
                    // reverse where the last key is descending, as in Redis.
                    if sort_keys.last().is_some_and(|(_, ascending)| !ascending) {
                        rows.reverse();
                    }
                    rows.sort_by(|a, b| compare_rows(a, b, &sort_keys));
                }

                // A `LIMIT` beside the sort, before it or after, and `MAX n`
                // say which of the sorted rows are wanted: one step, as in
                // Redis, and of several the last given counts. `MAX 0` is
                // none.
                let (offset, mut count) = page.take().unwrap_or((0, usize::MAX));
                if is(i, "MAX") {
                    if let Some(max) = cmd
                        .get(i + 1)
                        .and_then(|b| std::str::from_utf8(b).ok())
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|&max| max > 0)
                    {
                        count = max;
                    }
                    i += 2;
                }
                pages_sort = is(i, "LIMIT");
                if !pages_sort {
                    rows.drain(..offset.min(rows.len()));
                    rows.truncate(count);
                }
            }

            "LIMIT" => {
                i += 1;
                let offset = cmd
                    .get(i)
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                i += 1;
                let count = cmd
                    .get(i)
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(usize::MAX);
                i += 1;
                if is(i, "LIMIT") {
                    // The last of several counts.
                } else if !cut && !pages_sort && is(i, "SORTBY") {
                    page = Some((offset, count));
                } else {
                    pages_sort = false;
                    rows = rows.into_iter().skip(offset).take(count).collect();
                }
            }

            // `PARAMS n name value …` was read by the query parser.
            "PARAMS" => {
                i = step(cmd, step(cmd, i, 2), count_at(cmd, i + 1));
            }

            // `WITHCURSOR [COUNT n] [MAXIDLE ms]`
            "WITHCURSOR" => {
                i += 1;
                while cmd.get(i).is_some_and(|a| {
                    a.eq_ignore_ascii_case(b"COUNT") || a.eq_ignore_ascii_case(b"MAXIDLE")
                }) {
                    i += 2;
                }
            }

            // Options are read where the command is: they say nothing to
            // the pipeline.
            _ => i = clause_end(cmd, i),
        }
        if limits.stopped() == Some(Stop::TooLarge) {
            REFUSED.set(Some(TOO_LARGE));
            return (Vec::new(), false, None);
        }
    }

    (rows, cut, groups)
}

/// The values of a row a `LOAD` gives other names, by those names: all read
/// before any is put there, so that two may trade names. One the row does not
/// have takes what was there by its new name away.
fn load_as(row: &mut Row, named: &[(String, String)]) {
    let values: Vec<(Option<String>, Option<String>)> = named
        .iter()
        .map(|(field, _)| (row.get(field).cloned(), row.get(&shown_key(field)).cloned()))
        .collect();
    for ((_, label), (value, form)) in named.iter().zip(values) {
        for (name, value) in [(label.clone(), value), (shown_key(label), form)] {
            match value {
                Some(value) => row.insert(name, value),
                None => row.remove(&name),
            };
        }
    }
}

// ── GROUPBY + REDUCE ────────────────────────────────────────────────────────
//
// Extracted as its own function to keep `run` readable. Returns the
// post-clause cursor index and the new rows.

/// One `REDUCE` of a `GROUPBY`.
#[derive(Debug)]
struct Reducer {
    func: String,
    args: Vec<String>,
    alias: String,
}

impl Reducer {
    /// The field the reducer reads (its first argument), or "".
    fn field(&self) -> &str {
        self.args.first().map(String::as_str).unwrap_or("")
    }
}

/// The `GROUPBY` at `cmd[start]`: where it ends, the properties it groups
/// by, and its reducers.
fn parse_groupby(cmd: &[&[u8]], start: usize) -> (usize, Vec<String>, Vec<Reducer>) {
    let mut i = start + 1; // skip GROUPBY

    // Counts are the client's word: no more than the arguments there are.
    let nargs = count_at(cmd, i);
    i += 1;

    let mut group_props: Vec<String> = Vec::new();
    for _ in 0..nargs {
        if let Some(prop) = cmd.get(i).and_then(|b| std::str::from_utf8(b).ok()) {
            group_props.push(prop.trim_start_matches('@').to_string());
        }
        i += 1;
    }

    let mut reducers: Vec<Reducer> = Vec::new();

    while i < cmd.len() {
        let next = match std::str::from_utf8(cmd[i]) {
            Ok(s) => s.to_ascii_uppercase(),
            Err(_) => break,
        };
        if next != "REDUCE" {
            break;
        }
        i += 1;

        let func = match cmd.get(i).and_then(|b| std::str::from_utf8(b).ok()) {
            Some(f) => f.to_ascii_uppercase(),
            None => break,
        };
        i += 1;

        let r_nargs = count_at(cmd, i);
        i += 1;

        let mut args: Vec<String> = Vec::new();
        for _ in 0..r_nargs {
            if let Some(a) = cmd.get(i).and_then(|b| std::str::from_utf8(b).ok()) {
                args.push(a.trim_start_matches('@').to_string());
            }
            i += 1;
        }

        let alias = if cmd
            .get(i)
            .and_then(|b| std::str::from_utf8(b).ok())
            .map(|s| s.eq_ignore_ascii_case("AS"))
            .unwrap_or(false)
        {
            i += 1;
            let a = cmd
                .get(i)
                .and_then(|b| std::str::from_utf8(b).ok())
                .unwrap_or("value")
                .to_string();
            i += 1;
            a
        } else if args.is_empty() {
            func.to_lowercase()
        } else {
            format!("{}({})", func.to_lowercase(), args[0])
        };

        reducers.push(Reducer { func, args, alias });
    }
    (i, group_props, reducers)
}

/// The columns of the rows the `GROUPBY` at `cmd[start]` makes, in the order
/// Redis shows them: the properties it groups by, then its reducers' names.
pub(crate) fn group_columns(cmd: &[&[u8]], start: usize) -> Vec<String> {
    let (_, props, reducers) = parse_groupby(cmd, start);
    props
        .into_iter()
        .chain(reducers.into_iter().map(|reducer| reducer.alias))
        .collect()
}

fn run_groupby(
    rows: Vec<Row>,
    cmd: &[&[u8]],
    start: usize,
    deadline: Option<std::time::Instant>,
    cut: &mut bool,
) -> (usize, Vec<Row>) {
    use crate::commands::search::{DEADLINE_EVERY, deadline_due, past_deadline};
    let (i, group_props, reducers) = parse_groupby(cmd, start);
    let shown: Vec<String> = group_props.iter().map(|p| shown_key(p)).collect();

    // The rows of each group, groups in the order they first appear.
    let mut index: ahash::AHashMap<Vec<String>, usize> = ahash::AHashMap::new();
    let mut groups: Vec<(Vec<String>, Vec<&Row>)> = Vec::new();
    let mut seen = 0u32;
    for row in &rows {
        if deadline_due(deadline, &mut seen) {
            *cut = true;
            break;
        }
        let key: Vec<String> = group_props
            .iter()
            .map(|p| row.get(p).cloned().unwrap_or_default())
            .collect();
        let at = *index.entry(key.clone()).or_insert_with(|| {
            groups.push((key, Vec::new()));
            groups.len() - 1
        });
        groups[at].1.push(row);
    }

    let mut new_rows: Vec<Row> = Vec::with_capacity(groups.len());
    // A group's reducers cost as many rows as it has: the clock is read
    // every DEADLINE_EVERY rows reduced, however they are grouped. Grouping
    // cut short, the groups of the rows it read are reduced whole: that is
    // no more work than reading them was.
    let mut reduced = 0usize;
    for (group_key, members) in &groups {
        if !*cut && reduced >= DEADLINE_EVERY as usize {
            reduced = 0;
            if past_deadline(deadline) {
                *cut = true;
                break;
            }
        }
        reduced += members.len();
        let mut row: Row = ahash::AHashMap::new();
        for (prop, val) in group_props.iter().zip(group_key.iter()) {
            row.insert(prop.clone(), val.clone());
        }
        // A group shows the form its first row has.
        for shown in &shown {
            if let Some(form) = members.first().and_then(|first| first.get(shown)) {
                row.insert(shown.clone(), form.clone());
            }
        }
        for reducer in &reducers {
            set_value(
                &mut row,
                reducer.alias.clone(),
                reduce(&reducer.func, &reducer.args, members),
            );
            if reducer.func == "FIRST_VALUE"
                && let Some(first) = first_valued(&reducer.args, members)
                && let Some(form) = first.get(&shown_key(reducer.field()))
            {
                row.insert(shown_key(&reducer.alias), form.clone());
            }
        }
        new_rows.push(row);
    }

    (i, new_rows)
}

// ── GROUPBY as the documents are read ───────────────────────────────────────
//
// Steps that begin with a GROUPBY whose reducers each keep a running value
// (COUNT, SUM, AVG, MIN, MAX, COUNT_DISTINCT) have no use for the rows of
// the documents: each document goes into its group as the scan reads it,
// and is never a row. A row is a map of every field of the document, each
// name and value a string of its own: on #761's 2,000,000 documents of four
// fields, some 14 million allocations and over a gigabyte held until the
// GROUPBY made its 1,000 groups of them.
//
// The groups, their order (that in which they first appear) and every
// reducer's value are those `run_groupby` makes of the same documents in
// the same order: the values a document is read for are those its row would
// hold, and sums are added up in the same order.

/// A reducer's value so far, in a group.
#[derive(Debug)]
enum Running {
    Count,
    /// The sum of the values that read as numbers, and how many there were:
    /// SUM, and AVG, which divides it by them, as `reduce` does.
    Sum(f64, usize),
    Avg(f64, usize),
    Min(Option<f64>),
    Max(Option<f64>),
    /// The distinct values, a missing one as "".
    Distinct(ahash::AHashSet<Box<str>>),
}

impl Running {
    /// What a reducer of `func` starts from, if it can run as documents
    /// are read.
    fn new(func: &str) -> Option<Self> {
        Some(match func {
            "COUNT" => Running::Count,
            // `Iterator::sum` of f64 starts from -0.0, as `reduce` adds up.
            "SUM" => Running::Sum(-0.0, 0),
            "AVG" => Running::Avg(-0.0, 0),
            "MIN" => Running::Min(None),
            "MAX" => Running::Max(None),
            "COUNT_DISTINCT" | "COUNT_DISTINCTISH" => Running::Distinct(Default::default()),
            _ => return None,
        })
    }

    #[inline]
    fn add(&mut self, value: Option<&str>) {
        // Text of a document, never a number a row holds.
        let number = || value.and_then(|v| v.parse::<f64>().ok());
        match self {
            Running::Count => {}
            Running::Sum(sum, count) | Running::Avg(sum, count) => {
                if let Some(n) = number() {
                    *sum += n;
                    *count += 1;
                }
            }
            // As `Iterator::min_by` keeps the first of equal values and
            // `max_by` the last.
            Running::Min(least) => {
                if let Some(n) = number()
                    && least.is_none_or(|l| n.total_cmp(&l).is_lt())
                {
                    *least = Some(n);
                }
            }
            Running::Max(most) => {
                if let Some(n) = number()
                    && most.is_none_or(|m| n.total_cmp(&m).is_ge())
                {
                    *most = Some(n);
                }
            }
            Running::Distinct(seen) => {
                let value = value.unwrap_or("");
                if !seen.contains(value) {
                    seen.insert(value.into());
                }
            }
        }
    }

    /// The reducer's value for a group of `members` documents.
    fn value(self, members: usize) -> String {
        match self {
            Running::Count => number_value(members as f64),
            Running::Sum(sum, count) => number_value(sum_of(sum, count)),
            Running::Avg(sum, count) => number_value(average_of(sum, count)),
            Running::Min(n) => number_value(n.unwrap_or(f64::INFINITY)),
            Running::Max(n) => number_value(n.unwrap_or(f64::NEG_INFINITY)),
            Running::Distinct(seen) => number_value(seen.len() as f64),
        }
    }
}

#[derive(Debug)]
struct StreamGroup {
    /// The group's value of each property it is grouped by.
    key: Box<[Box<str>]>,
    members: usize,
    running: Box<[Running]>,
    /// The least number (`Postings::written`) of its documents: the groups
    /// come out in that order, that of their first documents written,
    /// whatever the order the documents are read in.
    first: u64,
    /// Where the group was first met, by document id, if it was counted
    /// from postings ([`StreamGroups::add_counted`]); else 0. Groups whose
    /// first documents are numbered alike come in this order, then in the
    /// one they were made in.
    met: u32,
}

/// A query's first `GROUPBY`, run as the documents are read: see above.
#[derive(Debug)]
pub struct StreamGroups {
    props: Vec<String>,
    reducers: Vec<Reducer>,
    /// Where the steps after the `GROUPBY` start.
    end: usize,
    hasher: ahash::RandomState,
    /// Group numbers, found by the hash of their key.
    index: hashbrown::HashTable<u32>,
    groups: Vec<StreamGroup>,
    /// By property: it is a NUMERIC field, so its group key is the number
    /// (1.50 and 1.5 are one group), as a row holds it.
    numeric_props: Vec<bool>,
    /// By reducer: a `COUNT_DISTINCT` of a NUMERIC field counts numbers.
    numeric_distinct: Vec<bool>,
}

/// The most properties a `GROUPBY` read as the documents are may group by.
const MAX_KEYS: usize = 8;

/// A number as a row holds it (see [`number_value`]), in a buffer: the text
/// of a group key or of a distinct value, with nothing allocated.
fn number_key_bytes(x: f64) -> [u8; 17] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bits = x.to_bits();
    let mut out = [0u8; 17];
    out[0] = NUMBER as u8;
    for (k, digit) in out[1..].iter_mut().enumerate() {
        *digit = HEX[((bits >> (60 - 4 * k)) & 0xf) as usize];
    }
    out
}

impl StreamGroups {
    /// Tell the groups which fields are NUMERIC (by the name a row gives
    /// them).
    pub fn with_numeric(mut self, numeric: &ahash::AHashSet<String>) -> Self {
        self.numeric_props = self.props.iter().map(|p| numeric.contains(p)).collect();
        self.numeric_distinct = self
            .reducers
            .iter()
            .map(|r| r.func.starts_with("COUNT_DISTINCT") && numeric.contains(r.field()))
            .collect();
        self
    }

    /// Whether what the groups hold is the same in whatever order their
    /// documents are added: `COUNT`, `MIN`, `MAX` and `COUNT_DISTINCT` only
    /// (a `SUM` or `AVG` adds numbers that round in the order they come).
    /// The groups' order is that of their first documents written either
    /// way (see [`StreamGroup::first`]).
    pub fn order_free(&self) -> bool {
        self.reducers.iter().all(|r| {
            matches!(
                Running::new(&r.func),
                Some(Running::Count | Running::Min(_) | Running::Max(_) | Running::Distinct(_))
            )
        })
    }

    /// The first `GROUPBY` of the steps from `cmd[start]` on, if it can run
    /// as documents are read: no step before it but those that leave the
    /// rows as they are (`LOAD`, which only says what the reply shows, and
    /// the query's options), and only reducers that keep a running value.
    pub fn plan(cmd: &[&[u8]], start: usize) -> Option<Self> {
        let mut i = start;
        // Names a `LOAD` gives: only a row has its values by them.
        let mut given: Vec<String> = Vec::new();
        while i < cmd.len() {
            let word = cmd[i].to_ascii_uppercase();
            match word.as_slice() {
                b"GROUPBY" => {
                    let (end, props, reducers) = parse_groupby(cmd, i);
                    // A GROUPBY of no property is one group of every row.
                    if props.is_empty()
                        || props.len() > MAX_KEYS
                        || reducers.iter().any(|r| Running::new(&r.func).is_none())
                        || given.iter().any(|name| {
                            props.contains(name) || reducers.iter().any(|r| r.args.contains(name))
                        })
                    {
                        return None;
                    }
                    return Some(Self {
                        props,
                        reducers,
                        end,
                        hasher: ahash::RandomState::new(),
                        index: hashbrown::HashTable::new(),
                        groups: Vec::new(),
                        numeric_props: Vec::new(),
                        numeric_distinct: Vec::new(),
                    });
                }
                b"APPLY" | b"FILTER" | b"SORTBY" | b"LIMIT" => return None,
                b"LOAD" => {
                    let named = loaded(cmd, i).into_iter();
                    given.extend(named.filter(|(f, l)| f != l).map(|(_, label)| label));
                    i = clause_end(cmd, i);
                }
                _ => i = clause_end(cmd, i),
            }
        }
        None
    }

    /// The property grouped by, if it is the only one, a NUMERIC field, and
    /// every reducer is a `COUNT`: then how many documents hold each number
    /// is all the groups need, and postings know it without the documents.
    pub fn counts_by_number(&self) -> Option<&str> {
        match (self.props.as_slice(), self.numeric_props.as_slice()) {
            ([prop], [true])
                if self
                    .reducers
                    .iter()
                    .all(|r| matches!(Running::new(&r.func), Some(Running::Count))) =>
            {
                Some(prop)
            }
            _ => None,
        }
    }

    /// The group of the `members` documents that hold the number `x`, the
    /// first of them written numbered `first`, the least id among them
    /// `met`. Only where [`Self::counts_by_number`], and once for a number,
    /// before any document of it is [added](Self::add).
    pub fn add_counted(&mut self, x: f64, members: usize, first: u64, met: u32) {
        let held = number_key_bytes(x);
        let text = std::str::from_utf8(&held).unwrap_or("");
        let Self {
            reducers,
            hasher,
            index,
            groups,
            ..
        } = self;
        let g = groups.len() as u32;
        groups.push(StreamGroup {
            key: Box::new([Box::from(text)]),
            members,
            running: reducers.iter().map(|_| Running::Count).collect(),
            first,
            met,
        });
        index.insert_unique(Self::hash(hasher, std::iter::once(text)), g, |&g| {
            Self::hash(hasher, groups[g as usize].key.iter().map(|k| &**k))
        });
    }

    fn hash<'a>(hasher: &ahash::RandomState, parts: impl Iterator<Item = &'a str>) -> u64 {
        use std::hash::{BuildHasher, Hasher};
        let mut h = hasher.build_hasher();
        for part in parts {
            h.write_usize(part.len());
            h.write(part.as_bytes());
        }
        h.finish()
    }

    /// A document into its group: `value(name)` is what its row would hold
    /// under `name`, `number` the number of its last write, and `met` its id
    /// where groups are counted from postings too (see [`StreamGroup::met`]).
    #[inline]
    pub fn add<'a>(
        &mut self,
        number: u64,
        met: u32,
        value: impl Fn(&str) -> Option<std::borrow::Cow<'a, str>>,
    ) {
        let Self {
            props,
            reducers,
            hasher,
            index,
            groups,
            numeric_props,
            numeric_distinct,
            ..
        } = self;
        // Each key's text, read once. A NUMERIC property's is the number as
        // a row holds it (held in a buffer on the stack: this is the
        // per-document path); one that starts with a marker is escaped, as
        // a row has it.
        let mut raws: [Option<std::borrow::Cow<'a, str>>; MAX_KEYS] = [const { None }; MAX_KEYS];
        let mut held = [[0u8; 17]; MAX_KEYS];
        let mut is_held = [false; MAX_KEYS];
        let mut escaped_keys: Vec<(usize, String)> = Vec::new();
        for (i, p) in props.iter().enumerate() {
            let raw = value(p);
            if numeric_props.get(i).copied().unwrap_or(false)
                && let Some(x) = raw.as_ref().and_then(|v| v.trim().parse::<f64>().ok())
            {
                held[i] = number_key_bytes(x);
                is_held[i] = true;
            } else if let Some(v) = &raw
                && v.starts_with([NUMBER, NESTED, ESCAPE])
            {
                escaped_keys.push((i, escaped(v).into_owned()));
            }
            raws[i] = raw;
        }
        let of = |i: usize| -> &str {
            if is_held[i] {
                return std::str::from_utf8(&held[i]).unwrap_or("");
            }
            if !escaped_keys.is_empty()
                && let Some((_, text)) = escaped_keys.iter().find(|(j, _)| *j == i)
            {
                return text;
            }
            raws[i].as_deref().unwrap_or("")
        };
        let hash = Self::hash(hasher, (0..props.len()).map(of));
        let found = index
            .find(hash, |&g| {
                groups[g as usize]
                    .key
                    .iter()
                    .enumerate()
                    .all(|(i, k)| **k == *of(i))
            })
            .copied();
        let at = match found {
            Some(g) => g as usize,
            None => {
                groups.push(StreamGroup {
                    key: (0..props.len()).map(|i| Box::from(of(i))).collect(),
                    members: 0,
                    running: reducers
                        .iter()
                        .map(|r| Running::new(&r.func).unwrap_or(Running::Count))
                        .collect(),
                    first: number,
                    met,
                });
                let g = (groups.len() - 1) as u32;
                index.insert_unique(hash, g, |&g| {
                    Self::hash(hasher, groups[g as usize].key.iter().map(|k| &**k))
                });
                g as usize
            }
        };
        let group = &mut groups[at];
        group.members += 1;
        group.first = group.first.min(number);
        group.met = group.met.min(met);
        for (at, (reducer, running)) in reducers.iter().zip(group.running.iter_mut()).enumerate() {
            if matches!(running, Running::Count) {
                continue;
            }
            let raw = value(reducer.field());
            if numeric_distinct.get(at).copied().unwrap_or(false)
                && let Some(x) = raw.as_ref().and_then(|v| v.trim().parse::<f64>().ok())
            {
                let number = number_key_bytes(x);
                running.add(std::str::from_utf8(&number).ok());
            } else {
                running.add(raw.as_deref());
            }
        }
    }

    /// Where the steps after the `GROUPBY` start.
    pub fn end(&self) -> usize {
        self.end
    }

    /// The groups, as rows: as `run_groupby` makes them.
    pub fn finish(self) -> Vec<Row> {
        let Self {
            props,
            reducers,
            mut groups,
            ..
        } = self;
        // In the order of their first documents written (stable: groups of
        // documents numbered alike keep the order they were met in).
        groups.sort_by_key(|group| (group.first, group.met));
        groups
            .into_iter()
            .map(|group| {
                let mut row: Row = ahash::AHashMap::new();
                for (prop, value) in props.iter().zip(group.key.into_vec()) {
                    row.insert(prop.clone(), value.into_string());
                }
                for (reducer, running) in reducers.iter().zip(group.running.into_vec()) {
                    row.insert(reducer.alias.clone(), running.value(group.members));
                }
                row
            })
            .collect()
    }
}

/// SUM of `count` numbers that add up to `sum`: NaN when there were none.
fn sum_of(sum: f64, count: usize) -> f64 {
    if count == 0 { f64::NAN } else { sum }
}

/// AVG of `count` numbers that add up to `sum`: NaN when there were none.
fn average_of(sum: f64, count: usize) -> f64 {
    if count == 0 {
        f64::NAN
    } else {
        sum / count as f64
    }
}

/// The row whose value `FIRST_VALUE field [BY other [ASC | DESC]]` gives:
/// the group's first that has the field, or the one of them first by `other`.
fn first_valued<'a>(args: &[String], members: &[&'a Row]) -> Option<&'a Row> {
    let field = args.first()?;
    let mut having = members
        .iter()
        .copied()
        .filter(|row| row.contains_key(field));
    if args.get(1).is_some_and(|by| by.eq_ignore_ascii_case("BY")) {
        let keys = parse_sort_keys(&args[2..]);
        having.min_by(|a, b| compare_rows(a, b, &keys))
    } else {
        having.next()
    }
}

/// One reducer over the rows of one group.
fn reduce(func: &str, args: &[String], members: &[&Row]) -> String {
    use serde_json::Value;

    let field = args.first().map(String::as_str).unwrap_or("");
    let values = || members.iter().filter_map(|row| row.get(field));
    let numbers = || values().filter_map(|v| as_number(v));
    let shown = shown_key(field);
    // What the members hold, each as it is read and as it is shown.
    let forms = || {
        members
            .iter()
            .filter_map(|row| Some((row.get(field)?, shown_value(row, field, &shown)?)))
    };

    match func {
        "COUNT" => number_value(members.len() as f64),
        // Of the values that are numbers: with none, SUM and AVG are NaN,
        // MIN is infinity and MAX minus infinity, as in Redis.
        "SUM" => {
            let all: Vec<f64> = numbers().collect();
            number_value(sum_of(all.iter().sum(), all.len()))
        }
        "AVG" => {
            let all: Vec<f64> = numbers().collect();
            number_value(average_of(all.iter().sum(), all.len()))
        }
        "MIN" => number_value(
            numbers()
                .min_by(|a, b| a.total_cmp(b))
                .unwrap_or(f64::INFINITY),
        ),
        "MAX" => number_value(
            numbers()
                .max_by(|a, b| a.total_cmp(b))
                .unwrap_or(f64::NEG_INFINITY),
        ),
        "COUNT_DISTINCT" | "COUNT_DISTINCTISH" => {
            let mut seen: ahash::AHashSet<&str> = ahash::AHashSet::new();
            let distinct = members
                .iter()
                .filter(|row| seen.insert(row.get(field).map_or("", |v| v.as_str())))
                .count();
            number_value(distinct as f64)
        }
        "STDDEV" => {
            // Of a sample: n - 1 below the line.
            let all: Vec<f64> = numbers().collect();
            if all.len() < 2 {
                return number_value(0.0);
            }
            let mean = all.iter().sum::<f64>() / all.len() as f64;
            let variance =
                all.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (all.len() - 1) as f64;
            number_value(variance.sqrt())
        }
        // QUANTILE field q — the value at rank ceil(q * n) of the n numbers,
        // in order (the first for q 0).
        "QUANTILE" => {
            let mut all: Vec<f64> = numbers().collect();
            if all.is_empty() {
                return number_value(f64::NAN);
            }
            all.sort_by(|a, b| a.total_cmp(b));
            let q = args
                .get(1)
                .and_then(|q| q.parse::<f64>().ok())
                .unwrap_or(0.5)
                .clamp(0.0, 1.0);
            let rank = (q * all.len() as f64).ceil() as usize;
            number_value(all[rank.saturating_sub(1).min(all.len() - 1)])
        }
        // Every distinct value, as a list.
        // In the order they first appear.
        "TOLIST" => {
            let mut seen: ahash::AHashSet<&String> = ahash::AHashSet::new();
            nested(&Value::Array(
                forms()
                    .filter(|(value, _)| seen.insert(*value))
                    .map(|(_, form)| Value::String(text_of(form).into_owned()))
                    .collect(),
            ))
        }
        // RANDOM_SAMPLE field n — n of the values, picked at random.
        "RANDOM_SAMPLE" => {
            use rand::seq::SliceRandom;
            let n = args
                .get(1)
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(1);
            let all: Vec<&String> = forms().map(|(_, form)| form).collect();
            nested(&Value::Array(
                all.choose_multiple(&mut rand::thread_rng(), n)
                    .map(|v| Value::String(text_of(v).into_owned()))
                    .collect(),
            ))
        }
        // FIRST_VALUE field [BY other [ASC | DESC]] — the group's first row's
        // value, or that of the row first by `other`.
        "FIRST_VALUE" => first_valued(args, members)
            .and_then(|row| row.get(field))
            .cloned()
            .unwrap_or_default(),
        "COLLECT" => collect(args, members),
        _ => String::new(),
    }
}

/// `REDUCE COLLECT n FIELDS (* | m field …) [SORTBY k field [ASC | DESC] …]
/// [LIMIT offset count] [DISTINCT]` — the group's rows themselves, each as
/// the fields asked for: sorted, deduplicated and cut within the group.
/// (Redis 8.8. Whole documents per group in one query, where it used to take
/// a query per group.)
fn collect(args: &[String], members: &[&Row]) -> String {
    use serde_json::Value;

    // `None`: every field the pipeline has.
    let mut fields: Option<Vec<String>> = None;
    let mut order: Vec<(String, bool)> = Vec::new();
    let mut limit: Option<(usize, usize)> = None;
    let mut distinct = false;
    let number = |at: usize| args.get(at).and_then(|n| n.parse::<usize>().ok());
    let mut i = 0;
    while i < args.len() {
        match args[i].to_ascii_uppercase().as_str() {
            "FIELDS" if args.get(i + 1).is_some_and(|a| a == "*") => i += 2,
            "FIELDS" => {
                let n = number(i + 1).unwrap_or(0);
                let end = (i + 2).saturating_add(n).min(args.len());
                fields = Some(
                    args[(i + 2).min(end)..end]
                        .iter()
                        .map(|f| f.trim_start_matches('@').to_string())
                        .collect(),
                );
                i = end;
            }
            "SORTBY" => {
                let n = number(i + 1).unwrap_or(0);
                let end = (i + 2).saturating_add(n).min(args.len());
                order = parse_sort_keys(&args[(i + 2).min(end)..end]);
                i = end;
            }
            "LIMIT" => {
                limit = Some((
                    number(i + 1).unwrap_or(0),
                    number(i + 2).unwrap_or(usize::MAX),
                ));
                i += 3;
            }
            "DISTINCT" => {
                distinct = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    let mut rows: Vec<&Row> = members.to_vec();
    if !order.is_empty() {
        sort_rows(&mut rows, &order);
    }
    let entry = |row: &Row| -> Value {
        let mut entry = serde_json::Map::new();
        match &fields {
            Some(fields) => {
                for field in fields {
                    if let Some(value) = shown_value(row, field, &shown_key(field)) {
                        entry.insert(field.clone(), Value::String(text_of(value).into_owned()));
                    }
                }
            }
            None => {
                let mut all: Vec<(&String, &String)> = row
                    .iter()
                    .filter(|(name, _)| !name.starts_with("__"))
                    .collect();
                all.sort();
                for (name, value) in all {
                    let value = row.get(&shown_key(name)).unwrap_or(value);
                    entry.insert(name.clone(), Value::String(text_of(value).into_owned()));
                }
            }
        }
        Value::Object(entry)
    };
    let mut entries: Vec<Value> = rows.into_iter().map(entry).collect();
    if distinct {
        let mut seen: ahash::AHashSet<String> = ahash::AHashSet::new();
        entries.retain(|entry| seen.insert(entry.to_string()));
    }
    if let Some((offset, count)) = limit {
        entries = entries.into_iter().skip(offset).take(count).collect();
    }
    nested(&Value::Array(entries))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn row_of(pairs: &[(&str, &str)]) -> Row {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    /// The names a command's steps read are those its expressions parse to,
    /// and the words of its other clauses, with an `@` or without.
    #[test]
    fn what_the_steps_read_is_what_they_parse_to() {
        let wanted = |steps: &[&str]| {
            let cmd: Vec<&[u8]> = steps.iter().map(|word| word.as_bytes()).collect();
            Wanted::of(&cmd, 0)
        };
        for (expr, names) in [
            ("@srt- 1", &["srt"][..]),
            ("@a\\.b*2", &["a.b"]),
            ("@a-@b", &["a", "b"]),
            ("@a-b", &["a-b"]),
            ("!exists(@a) || upper(@b) == '@c'", &["a", "b"]),
        ] {
            for clause in ["APPLY", "FILTER"] {
                let wanted = wanted(&[clause, expr]);
                let mut found: Vec<&str> = wanted.names.iter().map(String::as_str).collect();
                found.sort_unstable();
                assert_eq!(found, names, "{clause} {expr}");
                assert!(!wanted.unknown && !wanted.every, "{clause} {expr}");
            }
        }
        assert!(wanted(&["APPLY", "@a +"]).names("anything"));
        let steps = "GROUPBY 1 name REDUCE SUM 1 price AS s SORTBY 2 srt ASC LOAD 4 $.x AS y @z";
        let wanted = wanted(&steps.split(' ').collect::<Vec<_>>());
        for name in ["name", "price", "srt", "$.x", "z"] {
            assert!(wanted.names(name), "{name}");
        }
        assert!(!wanted.names("s") && !wanted.names("y"));
        assert_eq!(wanted.paths, ["$.x"]);
    }

    /// Rows of masters of two versions are shown in one form, whichever of
    /// them has rows, and in the array form where every master gives it.
    #[test]
    fn rows_of_two_versions_are_shown_in_one_form() {
        use crate::vector::{FieldOptions, FieldType, SchemaField};
        let field = |name: &str, sortable| SchemaField {
            name: format!("$.{name}"),
            field_type: FieldType::Tag,
            options: FieldOptions {
                alias: Some(name.to_string()),
                sortable,
                ..FieldOptions::default()
            },
        };
        let schema = [field("price", false), field("srt", true)];
        let shown = shown_key("price");
        let new = row_of(&[("price", "10"), (&shown, "[10]"), ("srt", "1")]);
        let old = row_of(&[("price", "9"), ("srt", "2")]);
        let none = row_of(&[("srt", "3")]);
        let prices = |mut rows: Vec<Row>| -> Vec<Option<String>> {
            level_forms(&mut rows, &schema);
            rows.iter_mut().for_each(show_forms);
            assert!(rows.iter().all(|row| !row.contains_key(&shown)));
            rows.iter().map(|row| row.get("price").cloned()).collect()
        };
        let text = |s: &str| Some(s.to_string());
        assert_eq!(
            prices(vec![new.clone(), old, none.clone()]),
            [text("10"), text("9"), None]
        );
        assert_eq!(prices(vec![new, none]), [text("[10]"), None]);
    }

    /// `LOAD ... AS`: two fields may trade names, and a field the row does
    /// not have leaves nothing under the name it is given.
    #[test]
    fn a_field_is_loaded_under_another_name() {
        let cmd = words("LOAD 9 @a AS b @b AS a @none AS c");
        let rows = vec![row_of(&[("a", "1"), ("b", "2"), ("c", "3")])];
        let (rows, _) = run_within(rows, &cmd, 0, None);
        assert_eq!(rows, [row_of(&[("a", "2"), ("b", "1")])]);
    }

    /// A double as Redis 8.10.2 writes it in an FT.AGGREGATE reply (what
    /// `APPLY "<x>*1"` replied for each): an integer when it is one that fits
    /// in 64 bits, else 12 significant digits (`%.12g`).
    #[test]
    #[allow(clippy::approx_constant)]
    fn numbers_are_written_as_redis_writes_them() {
        for (x, text) in [
            (1e18, "1000000000000000000"),
            (9_223_372_036_854_775_807.0, "9.22337203685e+18"),
            (9.3e18, "9.3e+18"),
            (123_456_789_012_345_680.0, "123456789012345680"),
            (123_456_789.123_456_79, "123456789.123"),
            (0.000_099_999_999_999_999, "0.0001"),
            (99_999_999_999.95, "99999999999.9"),
            (999_999_999_999.5, "1e+12"),
            (999_999_999_999.4, "999999999999"),
            (1e11 * 1.5, "150000000000"),
            (0.000_01, "1e-05"),
            (12_345_678_901.234_5, "12345678901.2"),
            (1.5e300, "1.5e+300"),
            (5e-324, "4.94065645841e-324"),
            (2.0 / 3.0, "0.666666666667"),
            (0.1 * 3.0, "0.3"),
            (1.000_000_000_000_5, "1"),
            (1.0 / 7.0 * 1e15, "1.42857142857e+14"),
            (1.0 / 7.0 * 1e-5, "1.42857142857e-06"),
            (-7.25, "-7.25"),
            (-1e-7, "-1e-07"),
            (1.234567e-6, "1.234567e-06"),
            (1.203_769_522_023_45, "1.20376952202"),
            (3.141_592_653_589_79, "3.14159265359"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            (f64::NAN, "nan"),
            // The sign of a NaN as the C library writes it (`0.0 / 0.0` and
            // the square root of a negative number have it set on x86).
            (f64::from_bits(0xfff8_0000_0000_0000), "-nan"),
        ] {
            assert_eq!(redis_number_text(x), text, "{x:e}");
        }
        // Held in a row, a number is its bits: the steps after it compute with
        // the double, and the reply writes the text.
        let held = number_value(2.0 / 3.0);
        assert_eq!(as_number(&held), Some(2.0 / 3.0));
        assert_eq!(text_of(&held), "0.666666666667");
        assert_eq!(text_of("1.50"), "1.50");
        assert_eq!(as_number("1.50"), Some(1.5));
    }

    /// REDUCE over values that are not numbers, as Redis 8.10.2 replies
    /// (a group of `abc` and `def`): NaN, NaN, infinity, minus infinity and
    /// 0 for SUM, AVG, MIN, MAX and STDDEV, and NaN for QUANTILE; and a
    /// quantile is the value at rank ceil(q n).
    #[test]
    fn reducers_work_on_the_values_that_are_numbers() {
        let row = |v: &str| -> Row { [("u".to_string(), v.to_string())].into_iter().collect() };
        let text = |members: Vec<Row>, func: &str, args: &[&str]| {
            let members: Vec<&Row> = members.iter().collect();
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            text_of(&reduce(func, &args, &members)).into_owned()
        };
        let words = vec![row("abc"), row("def")];
        for (func, want) in [
            ("SUM", "nan"),
            ("AVG", "nan"),
            ("MIN", "inf"),
            ("MAX", "-inf"),
            ("STDDEV", "0"),
        ] {
            assert_eq!(text(words.clone(), func, &["u"]), want, "{func}");
        }
        assert_eq!(text(words, "QUANTILE", &["u", "0.5"]), "nan");
        // 2, x, 3.5: the average is of the two that are numbers.
        let mixed = vec![row("2"), row("x"), row("3.5")];
        assert_eq!(text(mixed.clone(), "SUM", &["u"]), "5.5");
        assert_eq!(text(mixed.clone(), "AVG", &["u"]), "2.75");
        assert_eq!(text(mixed, "STDDEV", &["u"]), "1.06066017178");
        // 1, 2, 10: rank ceil(q * 3).
        let three = vec![row("10"), row("1"), row("2")];
        for (q, want) in [
            ("0", "1"),
            ("0.1", "1"),
            ("0.5", "2"),
            ("0.75", "10"),
            ("1", "10"),
        ] {
            assert_eq!(text(three.clone(), "QUANTILE", &["u", q]), want, "q {q}");
        }
    }

    fn words(line: &str) -> Vec<&[u8]> {
        line.split(' ').map(str::as_bytes).collect()
    }

    /// A count larger than the arguments after it: `option_at` and
    /// `run_within` read no further than the command, and `check` refuses
    /// the count.
    #[test]
    fn a_count_larger_than_the_arguments_is_refused() {
        for count in [
            "18446744073709551614",
            "18446744073709551615",
            "9223372036854775807",
        ] {
            for clause in ["LOAD", "PARAMS", "GROUPBY", "SORTBY"] {
                let line = format!("FT.AGGREGATE idx * {clause} {count} @t TIMEOUT 5");
                assert_eq!(option_at(&words(&line), 3, "TIMEOUT"), None, "{line}");
                assert!(check(&words(&line), 3).is_err(), "{line}");
                let rows = vec![Row::from_iter([("t".to_string(), "x".to_string())])];
                run_within(rows, &words(&line), 3, None);
            }
            let line = format!("FT.AGGREGATE idx * GROUPBY 1 @t REDUCE COUNT {count} AS c");
            assert_eq!(option_at(&words(&line), 3, "TIMEOUT"), None, "{line}");
            assert!(check(&words(&line), 3).is_err(), "{line}");
            run_within(Vec::new(), &words(&line), 3, None);
        }
        assert_eq!(
            check(&words("FT.AGGREGATE idx * LOAD 1 @t TIMEOUT 5"), 3),
            Ok(())
        );
    }

    /// An option is found where an option can be, not inside another
    /// clause that has a word of the same name.
    #[test]
    fn an_option_is_found_only_where_an_option_is() {
        let at = |line: &str| option_at(&words(line), 3, "TIMEOUT");
        assert_eq!(at("FT.AGGREGATE idx * TIMEOUT 5"), Some(3));
        assert_eq!(at("FT.AGGREGATE idx * LOAD 1 @t TIMEOUT 5"), Some(6));
        assert_eq!(at("FT.AGGREGATE idx * APPLY @t AS TIMEOUT"), None);
        assert_eq!(
            at("FT.AGGREGATE idx * APPLY @t AS timeout TIMEOUT 7"),
            Some(7)
        );
        assert_eq!(at("FT.AGGREGATE idx * PARAMS 2 TIMEOUT 5"), None);
        assert_eq!(at("FT.AGGREGATE idx * PARAMS 2 x TIMEOUT"), None);
        assert_eq!(at("FT.AGGREGATE idx * FILTER TIMEOUT"), None);
        assert_eq!(at("FT.AGGREGATE idx * LOAD 2 @a TIMEOUT"), None);
        assert_eq!(
            at(
                "FT.AGGREGATE idx * GROUPBY 1 @a REDUCE COUNT 0 AS TIMEOUT SORTBY 2 @TIMEOUT DESC MAX 3"
            ),
            None
        );
        assert_eq!(
            at("FT.AGGREGATE idx * GROUPBY 1 @a REDUCE SUM 1 @b AS s WITHCURSOR COUNT 2 TIMEOUT 9"),
            Some(15)
        );
        assert_eq!(
            at("FT.AGGREGATE idx * LIMIT 0 10 DIALECT 2 TIMEOUT 1"),
            Some(8)
        );
    }

    fn rows(n: usize) -> Vec<Row> {
        (0..n)
            .map(|i| {
                let mut row = Row::new();
                row.insert("n".to_string(), i.to_string());
                row.insert("g".to_string(), (i % 3).to_string());
                row
            })
            .collect()
    }

    /// A GROUPBY run as the documents are read makes the groups that of
    /// their rows does: the same groups, in the same order, with the same
    /// values, a missing or unreadable value included.
    #[test]
    fn groups_made_as_read_are_those_of_the_rows() {
        let docs: Vec<Row> = (0..5000)
            .map(|i: usize| {
                let mut row = Row::new();
                row.insert("__key".to_string(), format!("k:{i}"));
                if !i.is_multiple_of(7) {
                    row.insert("g".to_string(), (i % 13).to_string());
                }
                if !i.is_multiple_of(5) {
                    let v = match i % 4 {
                        0 => format!("{}.25", i % 17),
                        1 => "-0".to_string(),
                        2 => "x".to_string(),
                        _ => format!("-{}", i % 11),
                    };
                    row.insert("v".to_string(), v);
                }
                row.insert("h".to_string(), (i % 3).to_string());
                row
            })
            .collect();
        for line in [
            "FT.AGGREGATE idx * GROUPBY 1 @g REDUCE COUNT 0 AS n",
            "FT.AGGREGATE idx * LOAD 1 @v GROUPBY 2 @g @h REDUCE SUM 1 @v AS s REDUCE AVG 1 @v \
             REDUCE MIN 1 @v AS lo REDUCE MAX 1 @v AS hi REDUCE COUNT_DISTINCT 1 @v AS d \
             SORTBY 2 @s DESC LIMIT 0 7",
            "FT.AGGREGATE idx * GROUPBY 1 @v REDUCE COUNT_DISTINCTISH 1 @h REDUCE SUM 1 @nothing",
            "FT.AGGREGATE idx * GROUPBY 1 @__key REDUCE COUNT 0 AS n LIMIT 10 3",
        ] {
            let cmd = words(line);
            let (expect, cut, groups) = run_counted(docs.clone(), &cmd, 3, None);
            assert!(!cut);
            let mut stream = StreamGroups::plan(&cmd, 3).expect(line);
            for (number, doc) in docs.iter().enumerate() {
                stream.add(number as u64, 0, |name| {
                    doc.get(name).map(|text| text.as_str().into())
                });
            }
            let end = stream.end();
            let made = stream.finish();
            let n = made.len();
            let (got, cut, got_groups) = run_from(made, &cmd, end, None, false, Some(n));
            assert!(!cut);
            assert_eq!(got_groups, groups, "{line}");
            assert_eq!(got, expect, "{line}");
        }
        // Not as the documents are read: a step before the GROUPBY that
        // changes the rows, a reducer with no running value, no property.
        for line in [
            "FT.AGGREGATE idx * APPLY @v*2 AS w GROUPBY 1 @g REDUCE COUNT 0",
            "FT.AGGREGATE idx * FILTER @v>1 GROUPBY 1 @g REDUCE COUNT 0",
            "FT.AGGREGATE idx * GROUPBY 1 @g REDUCE TOLIST 1 @v",
            "FT.AGGREGATE idx * GROUPBY 0 REDUCE COUNT 0 AS n",
            "FT.AGGREGATE idx * SORTBY 1 @v",
        ] {
            assert!(StreamGroups::plan(&words(line), 3).is_none(), "{line}");
        }
    }

    /// Past the deadline a pipeline stops, keeping only rows it finished;
    /// under DEADLINE_EVERY rows, or with time left, it runs to the end.
    #[test]
    fn groups_made_as_read_come_in_the_order_of_their_first_documents() {
        for (line, free) in [
            ("FT.AGGREGATE idx * GROUPBY 1 @g REDUCE COUNT 0 AS n", true),
            (
                "FT.AGGREGATE idx * GROUPBY 1 @g REDUCE MIN 1 @v REDUCE MAX 1 @v",
                true,
            ),
            (
                "FT.AGGREGATE idx * GROUPBY 1 @g REDUCE COUNT_DISTINCT 1 @v",
                true,
            ),
            ("FT.AGGREGATE idx * GROUPBY 1 @g REDUCE SUM 1 @v", false),
            (
                "FT.AGGREGATE idx * GROUPBY 1 @g REDUCE COUNT 0 REDUCE AVG 1 @v",
                false,
            ),
        ] {
            let cmd = words(line);
            let mut stream = StreamGroups::plan(&cmd, 3).expect(line);
            assert_eq!(stream.order_free(), free, "{line}");
            // Read in another order than written: by number, g is b, a, c.
            for (number, g) in [(7, "c"), (3, "a"), (1, "b"), (9, "a"), (5, "c")] {
                let doc: Row = [
                    ("g".to_string(), g.to_string()),
                    ("v".to_string(), "1".into()),
                ]
                .into_iter()
                .collect();
                stream.add(number, 0, |name| {
                    doc.get(name).map(|text| text.as_str().into())
                });
            }
            let groups: Vec<String> = stream
                .finish()
                .into_iter()
                .map(|row| row["g"].clone())
                .collect();
            assert_eq!(groups, ["b", "a", "c"], "{line}");
        }
    }

    /// Groups made of counts by number are those of adding each document,
    /// and one added after goes into the group its number has.
    #[test]
    fn counted_groups_are_those_of_adding_each_document() {
        let cmd = words("i q GROUPBY 1 @x REDUCE COUNT 0 AS n");
        let numeric: ahash::AHashSet<String> = ["x".to_string()].into_iter().collect();
        let plan = || StreamGroups::plan(&cmd, 2).unwrap().with_numeric(&numeric);
        let mut each = plan();
        for (id, (number, x)) in [
            (7, "0"),
            (7, "-0"),
            (3, "1.50"),
            (9, "0"),
            (7, "1.5"),
            (7, "z"),
        ]
        .into_iter()
        .enumerate()
        {
            each.add(number, id as u32, |_| Some(x.into()));
        }
        let mut counted = plan();
        assert_eq!(counted.counts_by_number(), Some("x"));
        counted.add_counted(1.5, 1, 3, 2);
        counted.add_counted(-0.0, 1, 7, 1);
        counted.add_counted(0.0, 2, 7, 0);
        counted.add(7, 5, |_| Some("z".into()));
        counted.add(7, 4, |_| Some(" 1.5".into()));
        let rows = counted.finish();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows, each.finish());

        // Not by a field that is no number, by two, or with more than a count.
        assert!(
            StreamGroups::plan(&cmd, 2)
                .unwrap()
                .counts_by_number()
                .is_none()
        );
        for line in [
            "i q GROUPBY 2 @x @x REDUCE COUNT 0",
            "i q GROUPBY 1 @x REDUCE MAX 1 @x",
        ] {
            let stream = StreamGroups::plan(&words(line), 2)
                .unwrap()
                .with_numeric(&numeric);
            assert!(stream.counts_by_number().is_none(), "{line}");
        }
    }

    #[test]
    fn a_pipeline_keeps_the_deadline() {
        let gone = Some(Instant::now() - Duration::from_secs(1));
        let later = Some(Instant::now() + Duration::from_secs(60));
        let many = crate::commands::search::DEADLINE_EVERY as usize * 4;
        let cmd = words("FT.AGGREGATE idx * APPLY @n*2 AS d SORTBY 2 @n DESC LIMIT 0 5");

        let (out, cut) = run_within(rows(10), &cmd, 3, gone);
        assert!(!cut);
        assert_eq!(out.len(), 5);
        assert_eq!(text_of(&out[0]["d"]), "18");

        let (out, cut) = run_within(rows(many), &cmd, 3, later);
        assert!(!cut);
        assert_eq!(out[0]["n"], (many - 1).to_string());

        // APPLY stops at the first clock read: the rows it computed, then
        // LIMIT; SORTBY is left out.
        let (out, cut) = run_within(rows(many), &cmd, 3, gone);
        assert!(cut);
        assert_eq!(out.len(), 5);
        assert!(out.iter().all(|row| row.contains_key("d")));

        // FILTER keeps only rows it found good.
        let cmd = words("FT.AGGREGATE idx * FILTER @g==1");
        let (out, cut) = run_within(rows(many), &cmd, 3, gone);
        assert!(cut);
        assert!(out.len() < many / 3);
        assert!(out.iter().all(|row| row["g"] == "1"));

        // GROUPBY: the groups of the rows it read.
        let cmd = words("FT.AGGREGATE idx * GROUPBY 1 @g REDUCE COUNT 0 AS c");
        let (out, cut) = run_within(rows(many), &cmd, 3, gone);
        assert!(cut);
        let counted: usize = out
            .iter()
            .map(|row| as_number(&row["c"]).unwrap() as usize)
            .sum();
        assert!(counted < many);
        let (out, cut) = run_within(rows(many), &cmd, 3, later);
        assert!(!cut);
        let counted: usize = out
            .iter()
            .map(|row| as_number(&row["c"]).unwrap() as usize)
            .sum();
        assert_eq!(counted, many);
    }
}

/// The reference text of a double: `%.12g` by formatting twice, splitting and
/// parsing. [`write_redis_number`] is held to byte for byte the same text.
#[cfg(test)]
mod number_text_equivalence {
    use super::*;
    use rand::{Rng, SeedableRng};

    fn reference(x: f64) -> String {
        if x.is_nan() {
            return if x.is_sign_negative() { "-nan" } else { "nan" }.to_string();
        }
        if x.is_infinite() {
            return if x > 0.0 { "inf" } else { "-inf" }.to_string();
        }
        if x == x.trunc()
            && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&x)
        {
            return format!("{}", x as i64);
        }
        let scientific = format!("{x:.11e}");
        let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        let trim = |text: &str| -> String {
            if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.').to_string()
            } else {
                text.to_string()
            }
        };
        if !(-4..12).contains(&exponent) {
            let sign = if exponent < 0 { '-' } else { '+' };
            format!("{}e{sign}{:02}", trim(digits), exponent.abs())
        } else {
            let decimals = (11 - exponent) as usize;
            trim(&format!("{x:.decimals$}"))
        }
    }

    fn same(x: f64) {
        let want = reference(x);
        assert_eq!(redis_number_text(x), want, "{:#018x}", x.to_bits());
        let mut out = String::from("keep:");
        write_redis_number(x, &mut out);
        assert_eq!(out, format!("keep:{want}"), "{:#018x}", x.to_bits());
        if !x.is_nan() {
            assert_eq!(text_of(&number_value(x)), want);
        }
    }

    #[test]
    fn edge_values_are_written_as_the_twice_formatted_text() {
        let mut table = vec![
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.5,
            -0.5,
            0.1,
            0.25,
            1.5,
            9.999_999_999_995,
            9.999_999_999_994_9,
            99_999_999_999.95,
            99_999_999_999.949,
            999_999_999_999.5,
            999_999_999_999.4,
            1e11,
            1e12,
            1e12 + 0.5,
            123_456_789_012.5,
            1e15,
            1e16,
            1e21,
            1e22,
            1.5e21,
            9.2e18,
            9_223_372_036_854_775_807.0,
            9_223_372_036_854_775_808.0,
            -9_223_372_036_854_775_808.0,
            -9_223_372_036_854_777_856.0,
            1e300,
            1.797_693_134_862_315_7e308,
            -1.797_693_134_862_315_7e308,
            f64::MIN_POSITIVE,
            f64::MIN_POSITIVE / 3.0,
            5e-324,
            -5e-324,
            1e-4,
            9.999_999_999_995e-5,
            9.999_999_999_994e-5,
            1e-5,
            0.000_123_456_789_012_5,
            0.099_999_999_999_95,
            0.999_999_999_999_5,
            0.999_999_999_999_4,
            2.0 / 3.0,
            1.0 / 3.0,
            std::f64::consts::PI,
            -std::f64::consts::E,
            1.203_769_522_023_45,
            f64::MAX,
            f64::MIN,
            f64::EPSILON,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            f64::from_bits(0xfff8_0000_0000_0000),
            f64::from(f32::MAX),
            f64::from(f32::MIN_POSITIVE),
            f64::from(f32::EPSILON),
            f64::from(1.0f32 / 3.0),
        ];
        // Every power of ten and of two, and the doubles next to them.
        for e in -330..=310 {
            let x: f64 = format!("1e{e}").parse().unwrap();
            for y in [x, -x, 9.5 * x, 9.999_999_999_995 * x] {
                table.extend([
                    y,
                    f64::from_bits(y.to_bits().wrapping_add(1)),
                    f64::from_bits(y.to_bits().wrapping_sub(1)),
                ]);
            }
        }
        for e in -1074..=1023 {
            table.push(2f64.powi(e));
        }
        for x in table {
            same(x);
        }
    }

    #[test]
    fn random_values_are_written_as_the_twice_formatted_text() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x5eed_d157);
        // Any bits at all, as an f64 and as an f32.
        for _ in 0..150_000 {
            same(f64::from_bits(rng.r#gen::<u64>()));
            same(f64::from(f32::from_bits(rng.r#gen::<u32>())));
        }
        // Ordinary sizes: distances, scores, sums.
        for _ in 0..150_000 {
            let unit: f64 = rng.r#gen();
            same(unit);
            same(unit * 2.0 - 1.0);
            same(unit * 10f64.powi(rng.gen_range(-8..16)));
            same(f64::from(rng.r#gen::<f32>()));
            same((unit * 1e6).round() / 1e3);
        }
    }
}
