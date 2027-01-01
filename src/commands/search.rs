// src/commands/search.rs
//
// FT.CREATE's schema, FT.INFO, and FT.SEARCH: the arguments, running a parsed
// query (`vector::filter`) against an index, and the reply.

use crate::store::ValueRef;
use ahash::AHashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::commands::ctx::Ctx;
use crate::resp::write::*;
use crate::store::Db;
use crate::types::KiviDBValue;
use crate::vector::filter::{self, Filter, Params, TextMatch};
use crate::vector::{
    DistanceMetric, FieldOptions, FieldType, IndexDef, IndexOn, IndexSchema, LiveIndex,
    SchemaField, VectorAlgo, VectorType,
};

use crate::vector::Fields;

fn text(arg: &[u8]) -> &str {
    std::str::from_utf8(arg).unwrap_or("")
}

fn is(arg: &[u8], word: &str) -> bool {
    arg.eq_ignore_ascii_case(word.as_bytes())
}

// ── Schema ────────────────────────────────────────────────────────────────────

/// `VECTOR <algo> <attr_count> [attr value …]`, after the word VECTOR.
fn parse_vector_spec(field: &str, cmd: &[&[u8]], i: &mut usize) -> Result<FieldType, String> {
    let algo_name = cmd
        .get(*i)
        .map(|a| text(a).to_ascii_uppercase())
        .ok_or_else(|| format!("VECTOR field `{field}` is missing its algorithm"))?;
    *i += 1;
    // The count is the number of attribute words that follow. Clients are not
    // careful with it — some count only the required ones — so it is checked
    // for being a number and the attributes are then read by name.
    let declared = cmd
        .get(*i)
        .and_then(|a| text(a).parse::<usize>().ok())
        .ok_or_else(|| format!("VECTOR field `{field}`: the attribute count must be a number"))?;
    *i += 1;
    if declared < 6 {
        return Err(format!(
            "VECTOR field `{field}` requires at least 6 attribute words (TYPE, DIM, \
             DISTANCE_METRIC)"
        ));
    }

    let mut dim: Option<usize> = None;
    let mut metric: Option<DistanceMetric> = None;
    let mut data_type = VectorType::Float32;
    let mut m = 16usize;
    let mut ef_construction = 200usize;
    let mut ef_runtime = 10usize;
    while *i + 1 < cmd.len() {
        let key = text(cmd[*i]).to_ascii_uppercase();
        let value = text(cmd[*i + 1]).to_ascii_uppercase();
        let number = || {
            value.parse::<usize>().map_err(|_| {
                format!("VECTOR field `{field}`: {key} must be a number, got `{value}`")
            })
        };
        match key.as_str() {
            // Redis 8.2's reply; 8.10 puts `SEARCH_PARSE_ARGS` in front of it.
            "TYPE" => {
                data_type = VectorType::parse(&value).ok_or_else(|| {
                    format!(
                        "Bad arguments for vector similarity {algo_name} index `TYPE`: Unknown \
                         argument"
                    )
                })?;
            }
            "DIM" => dim = Some(number()?),
            "DISTANCE_METRIC" => {
                metric = Some(DistanceMetric::metric_from_str(&value).ok_or_else(|| {
                    format!(
                        "VECTOR field `{field}`: invalid DISTANCE_METRIC `{value}` (use L2, \
                         COSINE or IP)"
                    )
                })?);
            }
            "M" => m = number()?,
            "EF_CONSTRUCTION" => ef_construction = number()?,
            "EF_RUNTIME" => ef_runtime = number()?,
            // Sizing and approximation hints that change no result.
            "INITIAL_CAP" | "BLOCK_SIZE" | "EPSILON" => {}
            _ => break,
        }
        *i += 2;
    }
    let dim = dim
        .filter(|d| *d > 0)
        .ok_or_else(|| format!("VECTOR field `{field}` is missing DIM"))?;
    let algo = match algo_name.as_str() {
        "FLAT" => VectorAlgo::Flat,
        "HNSW" => VectorAlgo::Hnsw {
            m,
            ef_construction,
            ef_runtime,
        },
        other => {
            return Err(format!(
                "VECTOR field `{field}`: unknown algorithm `{other}` (use FLAT or HNSW)"
            ));
        }
    };
    Ok(FieldType::Vector {
        algo,
        dim,
        metric: metric.unwrap_or(DistanceMetric::L2),
        data_type,
    })
}

/// `<name> [AS <attribute>] <type> [options…]`, repeated to the end of the
/// command. Shared by `FT.CREATE … SCHEMA` and `FT.ALTER … SCHEMA ADD`.
pub(crate) fn parse_schema_fields(
    cmd: &[&[u8]],
    i: &mut usize,
    strict: bool,
) -> Result<Vec<SchemaField>, String> {
    let mut fields: Vec<SchemaField> = Vec::new();
    while *i < cmd.len() {
        let name = std::str::from_utf8(cmd[*i])
            .map_err(|_| "Field names must be valid UTF-8".to_string())?
            .to_string();
        *i += 1;

        let mut options = FieldOptions::default();
        if cmd.get(*i).is_some_and(|a| is(a, "AS")) {
            let alias = cmd
                .get(*i + 1)
                .ok_or_else(|| format!("Field `{name}`: AS needs a name"))?;
            options.alias = Some(text(alias).to_string());
            *i += 2;
        }

        let Some(type_word) = cmd.get(*i).map(|a| text(a).to_ascii_uppercase()) else {
            return Err(match crate::vector::field_option_owner(&name) {
                // `… f TAG WEIGHT`: the option was taken for a field name.
                Some(owner) => misplaced_option(&name, owner, fields.last()),
                None => format!("Field `{name}` does not have a type"),
            });
        };
        *i += 1;
        let field_type = match type_word.as_str() {
            "TEXT" => FieldType::Text,
            "TAG" => FieldType::Tag,
            "NUMERIC" => FieldType::Numeric,
            "VECTOR" => parse_vector_spec(&name, cmd, i)?,
            "GEO" => FieldType::Geo,
            // `GEOSHAPE [FLAT | SPHERICAL]`, SPHERICAL if neither is given.
            "GEOSHAPE" => {
                let flat = match cmd.get(*i).map(|a| text(a).to_ascii_uppercase()).as_deref() {
                    Some("FLAT") => Some(true),
                    Some("SPHERICAL") => Some(false),
                    _ => None,
                };
                if flat.is_some() {
                    *i += 1;
                }
                FieldType::GeoShape {
                    flat: flat.unwrap_or(false),
                }
            }
            other => {
                // The usual cause: an option that the previous field's type
                // does not take was read as a field name, and what followed
                // it as that field's type.
                return Err(match crate::vector::field_option_owner(&name) {
                    Some(owner) => misplaced_option(&name, owner, fields.last()),
                    None => format!("Invalid field type `{other}` for field `{name}`"),
                });
            }
        };
        options.consume(&name, &field_type, cmd, i)?;
        // Redis's words, and as strict about capitals. A command from a
        // master or the AOF is taken as it is: 1.3.0 took any value.
        if strict
            && options
                .phonetic
                .as_deref()
                .is_some_and(|m| !matches!(m, "dm:en" | "dm:fr" | "dm:pt" | "dm:es"))
        {
            return Err(
                "Matcher Format: <2 chars algorithm>:<2 chars language>. Support algorithms: \
                 double metaphone (dm). Supported languages: English (en), French (fr), \
                 Portuguese (pt) and Spanish (es)"
                    .into(),
            );
        }

        let field = SchemaField {
            name,
            field_type,
            options,
        };
        if fields.iter().any(|f| f.attribute() == field.attribute()) {
            return Err(format!("Duplicate field in schema - {}", field.attribute()));
        }
        fields.push(field);
    }
    Ok(fields)
}

fn misplaced_option(option: &str, owner: &str, previous: Option<&SchemaField>) -> String {
    let option = option.to_ascii_uppercase();
    match previous {
        Some(field) => format!(
            "Unsupported option `{option}` for {} field `{}`: it is an option of {owner} fields",
            field.type_name(),
            field.attribute()
        ),
        None => format!("`{option}` is a field option, not a field name"),
    }
}

/// A field as `FT.INFO` describes it, and as `FT.CREATE` would be given it.
///
/// `valkey`: valkey-search's layout of a vector field, which keeps what the
/// index holds in an `index` list (`dimensions`, `distance_metric`,
/// `data_type` and `algorithm`) where Redis lists them one after another.
/// valkey-glide's callers (Open WebUI) read the dimensions from there.
fn describe_field(field: &SchemaField, valkey: bool) -> Vec<Vec<u8>> {
    let mut out = vec![
        resp_bulk_str("identifier"),
        resp_bulk_str(&field.name),
        resp_bulk_str("attribute"),
        resp_bulk_str(field.attribute()),
        resp_bulk_str("type"),
        resp_bulk_str(field.type_name()),
    ];
    if let FieldType::GeoShape { flat } = field.field_type {
        out.push(resp_bulk_str("coord_system"));
        out.push(resp_bulk_str(if flat { "FLAT" } else { "SPHERICAL" }));
    }
    if valkey
        && let FieldType::Vector {
            algo,
            dim,
            metric,
            data_type,
        } = &field.field_type
    {
        let algorithm = match algo {
            VectorAlgo::Flat => vec![resp_simple("name"), resp_simple("FLAT")],
            VectorAlgo::Hnsw {
                m,
                ef_construction,
                ef_runtime,
            } => vec![
                resp_simple("name"),
                resp_simple("HNSW"),
                resp_simple("m"),
                resp_integer(*m as i64),
                resp_simple("ef_construction"),
                resp_integer(*ef_construction as i64),
                resp_simple("ef_runtime"),
                resp_integer(*ef_runtime as i64),
            ],
        };
        out.push(resp_simple("index"));
        out.push(resp_array(vec![
            resp_simple("dimensions"),
            resp_integer(*dim as i64),
            resp_simple("distance_metric"),
            resp_simple(match metric {
                DistanceMetric::L2 => "L2",
                DistanceMetric::Cosine => "COSINE",
                DistanceMetric::InnerProduct => "IP",
            }),
            resp_simple("data_type"),
            resp_simple(data_type.name()),
            resp_simple("algorithm"),
            resp_array(algorithm),
        ]));
    } else if let FieldType::Vector {
        algo,
        dim,
        metric,
        data_type,
    } = &field.field_type
    {
        let pairs = [
            (
                "algorithm",
                match algo {
                    VectorAlgo::Flat => "FLAT".to_string(),
                    VectorAlgo::Hnsw { .. } => "HNSW".to_string(),
                },
            ),
            ("data_type", data_type.name().to_string()),
            ("dim", dim.to_string()),
            (
                "distance_metric",
                match metric {
                    DistanceMetric::L2 => "L2",
                    DistanceMetric::Cosine => "COSINE",
                    DistanceMetric::InnerProduct => "IP",
                }
                .to_string(),
            ),
        ];
        for (name, value) in pairs {
            out.push(resp_bulk_str(name));
            // `dim` is a number, as Redis returns it.
            match value.parse::<i64>() {
                Ok(n) if name == "dim" => out.push(resp_integer(n)),
                _ => out.push(resp_bulk_str(&value)),
            }
        }
        if let VectorAlgo::Hnsw {
            m, ef_construction, ..
        } = algo
        {
            out.push(resp_bulk_str("M"));
            out.push(resp_integer(*m as i64));
            out.push(resp_bulk_str("ef_construction"));
            out.push(resp_integer(*ef_construction as i64));
        }
    }
    // Redis does not report `PHONETIC` in `FT.INFO`'s attributes (it is kept,
    // and saved: see `IndexDef::create_args`).
    let mut words = field.options.words(&field.field_type).into_iter();
    while let Some(word) = words.next() {
        if word == "PHONETIC" {
            words.next();
            continue;
        }
        out.push(resp_bulk_str(&word));
    }
    out
}

// ── FT.CREATE ─────────────────────────────────────────────────────────────────

pub(crate) fn ft_create(ctx: &mut Ctx) -> Option<Vec<u8>> {
    Some(match create(ctx) {
        Ok(()) => resp_simple("OK"),
        Err(e) => resp_error(&e),
    })
}

/// Whether an `FT.CREATE` comes from a master, the log or another node of the
/// cluster, and not from a client: its `FILTER` is as `expr::to_store` made
/// it, or an earlier release's.
fn comes_stored(ctx: &Ctx) -> bool {
    ctx.apply_replication || crate::cluster::ddl::is_forwarded(ctx)
}

/// A client's `FT.CREATE` as it goes to the replicas, the log and the other
/// nodes of the cluster, if it is not as it came: with its `FILTER` as
/// `expr::to_store` has it.
pub(crate) fn create_as_stored(ctx: &Ctx) -> Option<Vec<Vec<u8>>> {
    let cmd = &ctx.cmd;
    if comes_stored(ctx) {
        return None;
    }
    let mut i = 2;
    while i + 1 < cmd.len() {
        match text(cmd[i]).to_ascii_uppercase().as_str() {
            "SCHEMA" => return None,
            "FILTER" => {
                let given = text(cmd[i + 1]);
                let stored = crate::commands::expr::to_store(given);
                if stored != given {
                    let mut out: Vec<Vec<u8>> = cmd.iter().map(|a| a.to_vec()).collect();
                    out[i + 1] = stored.into_owned().into_bytes();
                    return Some(out);
                }
                i += 2;
            }
            "PREFIX" | "STOPWORDS" => {
                i += text(cmd[i + 1])
                    .parse::<usize>()
                    .unwrap_or(0)
                    .saturating_add(2);
            }
            "ON" | "LANGUAGE" | "LANGUAGE_FIELD" | "SCORE" | "SCORE_FIELD" | "PAYLOAD_FIELD"
            | "TEMPORARY" => i += 2,
            _ => i += 1,
        }
    }
    None
}

fn create(ctx: &mut Ctx) -> Result<(), String> {
    let cmd = &ctx.cmd;
    if cmd.len() < 4 {
        return Err("ERR wrong number of arguments for 'FT.CREATE' command".into());
    }
    let name = std::str::from_utf8(cmd[1])
        .map_err(|_| "Index names must be valid UTF-8".to_string())?
        .to_string();

    let mut on = IndexOn::Hash;
    let mut prefixes: Vec<String> = Vec::new();
    let mut stopwords: Option<Vec<String>> = None;
    let mut language = crate::vector::stem::LanguageOptions::default();
    let mut default_score = 1.0;
    let mut score_field = None;
    let mut nofreqs = false;
    let mut filter: Option<String> = None;
    let mut skip_initial_scan = false;
    let mut schema_found = false;
    let mut i = 2usize;
    // A count, then that many words.
    let counted = |what: &str, i: &mut usize| -> Result<Vec<String>, String> {
        let n = cmd
            .get(*i + 1)
            .and_then(|a| text(a).parse::<usize>().ok())
            .ok_or_else(|| format!("Bad arguments for {what}: expected a count"))?;
        let words: Vec<String> = cmd
            .iter()
            .skip(*i + 2)
            .take(n)
            .map(|a| text(a).to_string())
            .collect();
        if words.len() != n {
            return Err(format!(
                "Bad arguments for {what}: {n} values were announced"
            ));
        }
        *i += 2 + n;
        Ok(words)
    };
    while i < cmd.len() {
        let word = text(cmd[i]).to_ascii_uppercase();
        match word.as_str() {
            "SCHEMA" => {
                i += 1;
                schema_found = true;
                break;
            }
            "ON" => {
                on = match cmd
                    .get(i + 1)
                    .map(|a| text(a).to_ascii_uppercase())
                    .as_deref()
                {
                    Some("HASH") => IndexOn::Hash,
                    Some("JSON") => IndexOn::Json,
                    _ => return Err("Invalid rule type: use ON HASH or ON JSON".into()),
                };
                i += 2;
            }
            "PREFIX" => prefixes = counted("PREFIX", &mut i)?,
            "STOPWORDS" => {
                stopwords = Some(
                    counted("STOPWORDS", &mut i)?
                        .into_iter()
                        .map(|w| w.to_lowercase())
                        .collect(),
                );
            }
            "SKIPINITIALSCAN" => {
                skip_initial_scan = true;
                i += 1;
            }
            // What the words of TEXT fields are stemmed in (see `stem`).
            "LANGUAGE" => {
                let name = cmd
                    .get(i + 1)
                    .map(|a| text(a))
                    .ok_or_else(|| "Bad arguments for LANGUAGE: expected a value".to_string())?;
                language.language = crate::vector::stem::Language::parse(name)
                    .ok_or_else(|| "Invalid language".to_string())?;
                i += 2;
            }
            "LANGUAGE_FIELD" => {
                let field = cmd.get(i + 1).map(|a| text(a)).ok_or_else(|| {
                    "Bad arguments for LANGUAGE_FIELD: expected a value".to_string()
                })?;
                language.field = Some(field.to_string());
                i += 2;
            }
            "SCORE" => {
                let raw = cmd
                    .get(i + 1)
                    .map(|a| text(a))
                    .ok_or_else(|| "Bad arguments for SCORE: expected a value".to_string())?;
                let score = raw
                    .trim_matches(|c: char| c.is_ascii_whitespace())
                    .parse::<f64>()
                    .map_err(|_| "Invalid score".to_string())?;
                // Not `!(0.0..=1.0).contains(&score)`: that refuses NaN,
                // which Redis 8.10 takes (`SCORE nan` is `OK` there).
                #[allow(clippy::manual_range_contains)]
                if score > 1.0 || score < 0.0 {
                    return Err("Invalid score".into());
                }
                default_score = score;
                i += 2;
            }
            "SCORE_FIELD" => {
                score_field = Some(
                    cmd.get(i + 1)
                        .map(|a| text(a))
                        .ok_or_else(|| {
                            "Bad arguments for SCORE_FIELD: expected a value".to_string()
                        })?
                        .to_string(),
                );
                i += 2;
            }
            // Storage hints with no counterpart here. They change no result
            // a query can see.
            "PAYLOAD_FIELD" | "TEMPORARY" => {
                if cmd.get(i + 1).is_none() {
                    return Err(format!("Bad arguments for {word}: expected a value"));
                }
                i += 2;
            }
            "NOFREQS" => {
                nofreqs = true;
                i += 1;
            }
            "MAXTEXTFIELDS" | "NOOFFSETS" | "NOHL" | "NOFIELDS" => i += 1,
            "FILTER" => {
                let raw = cmd
                    .get(i + 1)
                    .map(|a| text(a))
                    .ok_or_else(|| "Bad arguments for FILTER: expected a value".to_string())?;
                filter = Some(if comes_stored(ctx) {
                    if let Err(e) = crate::commands::expr::parse_stored(raw) {
                        log_error!("{}", crate::vector::unreadable_filter(&name, &e));
                    }
                    raw.to_string()
                } else {
                    crate::commands::expr::parse(raw)
                        .map_err(|_| "Invalid filter expression".to_string())?;
                    crate::commands::expr::to_store(raw).into_owned()
                });
                i += 2;
            }
            _ => {
                return Err(format!(
                    "Unknown argument `{}` at position {i} for <main>",
                    text(cmd[i])
                ));
            }
        }
    }
    if !schema_found {
        return Err("No schema found".into());
    }
    let fields = parse_schema_fields(cmd, &mut i, !ctx.apply_replication)?;
    if fields.is_empty() {
        return Err("Fields arguments are missing".into());
    }

    let mut def = IndexSchema {
        name: name.clone(),
        db_index: *ctx.selected_db,
        on,
        prefixes,
        fields,
        aliases: Vec::new(),
        stopwords,
        synonyms: Default::default(),
        language,
        default_score,
        score_field,
        nofreqs,
        filter,
    }
    .into_def();

    // Registered before the documents already there are indexed, so that a
    // write to one of them from here on indexes it itself (#275). The walk
    // used to come first: a document written after the walk had passed it,
    // and before the index was registered, was in no index until its next
    // write. The walk takes each key's write order and reads it as it is
    // then (`vector::walk_documents`), so it cannot put back what a write
    // to the key has replaced. A clone of the definition shares its live
    // indexes. Added once the writes that found no index are done, if it is
    // the first (`vector::Indexes::write_to_add`, #570).
    def.name = name.clone();
    def.skipped_scan = skip_initial_scan;
    let given = crate::cluster::ddl::given(ctx);
    // One at a time from here to the end of its walk, which brings back documents
    // that the next one counts. Not a script's that holds its keys' order: the walk
    // of the one before may be waiting for that.
    static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let waits = crate::store::promote::on() && !crate::write_order::holds_stripes();
    let _one = waits.then(|| ONE.lock());
    if !skip_initial_scan && !ctx.apply_replication && !ctx.index_store.read().contains_key(&name) {
        crate::vector::documents_fit(&[(&ctx.store[def.db_index], &def)])?;
    }
    {
        let mut store = ctx.index_store.write_to_add()?;
        if store.contains_key(&name) {
            return Err("Index already exists".into());
        }
        // The index dropped here, from a node that has not heard of that yet.
        if given.is_some_and(|heard| ctx.index_store.dropped_unheard(&name, &heard)) {
            return Err(no_such_index(&name));
        }
        store.insert(name, def.clone());
    }
    if !skip_initial_scan {
        crate::vector::backfill_from_db(&ctx.store[def.db_index], &def);
    }
    crate::aof::failpoint("ft-create-walked");
    Ok(())
}

// ── FT.INFO ───────────────────────────────────────────────────────────────────

/// What `index_definition` of FT.INFO says of the index's language, as Redis
/// says it: nothing for English.
fn language_definition(language: &crate::vector::stem::LanguageOptions) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if language.language != crate::vector::stem::Language::English {
        out.push(resp_bulk_str("default_language"));
        out.push(resp_bulk_str(language.language.name()));
    }
    if let Some(field) = &language.field {
        out.push(resp_bulk_str("language_field"));
        out.push(resp_bulk_str(field));
    }
    out
}

/// Documents the index holds, as it counts them itself
/// ([`IndexDef::count_docs`]), not by a walk of its database, which read
/// every key of it under each shard's lock in turn (#590). In a cluster,
/// those in the slots this node serves.
///
/// A document is counted from when it is indexed until it is unindexed: one
/// past its time is, until an expiry deletes it, as the walk counted it.
pub(crate) fn count_docs(def: &IndexDef, cluster: Option<&crate::cluster::ClusterState>) -> usize {
    // Read before the index's own locks are taken: nothing reads the slot
    // table with one held (see `ClusterState`, #353).
    let served = cluster.map(crate::cluster::search::served_slots);
    def.count_docs(served.as_deref())
}

/// Whether the document at `key` (a name: see `key_bytes::text_of`) is one
/// of `def`'s: its key is covered, the index did not leave it out (a GEO
/// field that holds no point), and it has met it (`SKIPINITIALSCAN`).
pub(crate) fn covers(def: &IndexDef, key: &str) -> bool {
    def.covers(&crate::key_bytes::bytes_of(key)) && !def.refusals.refused(key) && !def.lacks(key)
}

pub(crate) fn ft_info(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;
    if cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'FT.INFO' command",
        ));
    }
    let name = text(cmd[1]);
    let Some(def) = ctx.index_store.read().get(name).cloned() else {
        return Some(resp_error(&no_such_index(name)));
    };
    let def = &def;
    let (resp, valkey) = search_shape(ctx);
    // A coordinator's part: what this node serves, before it is read.
    let asked: Vec<Vec<u8>> = ctx.cmd.iter().map(|a| a.to_vec()).collect();
    let before = match crate::cluster::search::begin(ctx, &asked, None) {
        Ok(before) => before,
        Err(e) => return Some(crate::cluster::search::refused(&e)),
    };
    let cluster = ctx.cluster.enabled.then_some(&**ctx.cluster);
    // The index's own database, whichever the client has selected.
    let mut num_docs = count_docs(def, cluster);
    // The other masters' indexing failures (#1004), as their documents.
    let mut other_failures = 0u64;
    // In a cluster, the documents of every master.
    if let Some(before) = before {
        match crate::cluster::search::fan_out(ctx, before) {
            Ok(replies) => {
                for reply in replies {
                    if let crate::cluster::search::Reply::Array(items) = reply {
                        let at = items
                            .iter()
                            .position(|item| item.text().as_deref() == Some("num_docs"));
                        if let Some(crate::cluster::search::Reply::Int(n)) =
                            at.and_then(|at| items.get(at + 1))
                        {
                            num_docs += (*n).max(0) as usize;
                        }
                        let at = items.iter().position(|item| {
                            item.text().as_deref() == Some("hash_indexing_failures")
                        });
                        if let Some(crate::cluster::search::Reply::Int(n)) =
                            at.and_then(|at| items.get(at + 1))
                        {
                            other_failures += (*n).max(0) as u64;
                        }
                    }
                }
            }
            Err(e) => return Some(crate::cluster::search::refused(&e)),
        }
    }

    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut put = |key: &str, value: Vec<u8>| {
        out.push(reply_name(key, valkey));
        out.push(value);
    };
    put("index_name", resp_bulk_str(&def.name));
    put(
        "index_options",
        resp_array(if def.nofreqs {
            vec![resp_bulk_str("NOFREQS")]
        } else {
            vec![]
        }),
    );
    let mut definition = vec![
        reply_name("key_type", valkey),
        resp_bulk_str(match def.on {
            IndexOn::Hash => "HASH",
            IndexOn::Json => "JSON",
        }),
        reply_name("prefixes", valkey),
        resp_array(def.prefixes.iter().map(|p| resp_bulk_str(p)).collect()),
    ];
    if let Some(filter) = &def.filter {
        definition.push(resp_bulk_str("filter"));
        definition.push(resp_bulk_str(crate::commands::expr::as_given(filter)));
    }
    definition.extend(language_definition(&def.language));
    if def.default_score != 0.0 {
        definition.push(resp_bulk_str("default_score"));
        definition.push(resp_bulk_str(&score_text(def.default_score)));
    }
    if let Some(field) = &def.score_field {
        definition.push(resp_bulk_str("score_field"));
        definition.push(resp_bulk_str(field));
    }
    put(
        "index_definition",
        resp_map_for(resp, simple_names(definition, valkey)),
    );
    put(
        "attributes",
        resp_array(
            def.fields
                .iter()
                .map(|field| resp_array(simple_names(describe_field(field, valkey), valkey)))
                .collect(),
        ),
    );
    put("num_docs", resp_integer(num_docs as i64));
    put("max_doc_id", resp_integer(num_docs as i64));
    let (num_terms, num_records, text_bytes) = {
        let text = def.text.read();
        (text.num_terms(), text.num_records(), text.bytes())
    };
    put("num_terms", resp_integer(num_terms as i64));
    put("num_records", resp_integer(num_records as i64));
    // What the TEXT index holds, and what it costs.
    put("text_terms_bytes", resp_integer(text_bytes.terms as i64));
    put(
        "text_postings_bytes",
        resp_integer(text_bytes.postings as i64),
    );
    put("text_docs_bytes", resp_integer(text_bytes.docs as i64));
    // What the TAG and NUMERIC postings hold, and what they cost.
    if def.keeps_postings() {
        let p = def.postings.read();
        let bytes = p.bytes();
        put("doc_ids", resp_integer(p.len() as i64));
        put("tag_values", resp_integer(bytes.tag_values as i64));
        put("postings_ids_bytes", resp_integer(bytes.ids as i64));
        put("postings_tag_bytes", resp_integer(bytes.tags as i64));
        put("postings_numeric_bytes", resp_integer(bytes.numbers as i64));
        // The GEOSHAPE fields' parsed shapes, as Redis names their size.
        if def.has_shape {
            put("postings_shape_bytes", resp_integer(bytes.shapes as i64));
            put(
                "geoshapes_sz_mb",
                resp_bulk_str(&(bytes.shapes as f64 / (1024.0 * 1024.0)).to_string()),
            );
        }
    }
    // The documents left out (a GEO field holding no point), and what
    // keeping their keys costs. A GEO field's postings are counted in
    // `postings_numeric_bytes`.
    if def.refuses() {
        put("refused_docs", resp_integer(def.refusals.len() as i64));
        put(
            "refused_docs_bytes",
            resp_integer(def.refusals.bytes() as i64),
        );
    }
    put("indexing", resp_integer(0));
    put("percent_indexed", resp_bulk_str("1"));
    // As Redis 8.10 counts them: a document's write that was refused (a GEO
    // field holding no point) is a failure, and it is left out of the index.
    let (failures, last) = def.refusals.report();
    let failures = failures + other_failures;
    put("hash_indexing_failures", resp_integer(failures as i64));
    let (last_error, last_key) = last.unwrap_or_else(|| ("N/A".into(), "N/A".into()));
    put(
        "Index Errors",
        resp_array(vec![
            resp_bulk_str("indexing failures"),
            resp_integer(failures as i64),
            resp_bulk_str("last indexing error"),
            resp_bulk_str(&last_error),
            resp_bulk_str("last indexing error key"),
            resp_bulk_str(&last_key),
            resp_bulk_str("background indexing status"),
            resp_bulk_str("OK"),
        ]),
    );
    if let Some(words) = &def.stopwords {
        put(
            "stopwords_list",
            resp_array(words.iter().map(|w| resp_bulk_str(w)).collect()),
        );
    }

    // What this reply had before it was given Redis's shape. Kept, for
    // anything that reads it. valkey-search's reply has none of it, and
    // valkey-glide reads a `fields` that holds strings as an error.
    if !valkey {
        put("index_on", {
            resp_bulk_str(match def.on {
                IndexOn::Hash => "hash",
                IndexOn::Json => "json",
            })
        });
        put(
            "prefixes",
            resp_array(def.prefixes.iter().map(|p| resp_bulk_str(p)).collect()),
        );
        put("num_fields", resp_bulk_str(&def.fields.len().to_string()));
        put(
            "fields",
            resp_array(
                def.fields
                    .iter()
                    .map(|f| {
                        let label = match &f.field_type {
                            FieldType::Vector {
                                algo,
                                dim,
                                metric,
                                data_type,
                            } => {
                                let algo = match algo {
                                    VectorAlgo::Flat => "FLAT".to_string(),
                                    VectorAlgo::Hnsw {
                                        m, ef_construction, ..
                                    } => format!("HNSW(M={m},ef={ef_construction})"),
                                };
                                let metric = match metric {
                                    DistanceMetric::L2 => "L2",
                                    DistanceMetric::Cosine => "COSINE",
                                    DistanceMetric::InnerProduct => "IP",
                                };
                                // As it was for FLOAT32, which was all there was.
                                match data_type {
                                    VectorType::Float32 => {
                                        format!("VECTOR {algo} DIM={dim} {metric}")
                                    }
                                    ty => format!("VECTOR {algo} {} DIM={dim} {metric}", ty.name()),
                                }
                            }
                            _ => f.type_name().to_string(),
                        };
                        resp_bulk_str(&format!("{} ({})", f.name, label))
                    })
                    .collect(),
            ),
        );
    }

    // ── HNSW stats: one entry per HNSW field, and flat keys for the first.
    use std::sync::atomic::Ordering::Relaxed;
    let graphs: Vec<(&str, &crate::vector::HnswIndex)> = def
        .fields
        .iter()
        .filter_map(|f| match def.indexes.get(&f.name) {
            Some(LiveIndex::Hnsw(graph)) => Some((f.name.as_str(), graph.as_ref())),
            _ => None,
        })
        .collect();
    if let Some((_, first)) = graphs.first() {
        put(
            "hnsw_live_count",
            resp_bulk_str(&first.live_count.load(Relaxed).to_string()),
        );
        put(
            "hnsw_tombstone_count",
            resp_bulk_str(&first.tombstone_count.load(Relaxed).to_string()),
        );
        put(
            "hnsw_tombstone_ratio",
            resp_bulk_str(&format!("{:.4}", first.tombstone_ratio())),
        );
        put(
            "hnsw_compaction_in_progress",
            resp_bulk_str(if first.compaction_in_progress.load(Relaxed) {
                "1"
            } else {
                "0"
            }),
        );
        // Vectors written and not linked into the graph yet (searches find
        // them all the same): see `vector::backlog`.
        put(
            "hnsw_backlog",
            resp_bulk_str(&first.backlog.len().to_string()),
        );
        put(
            "hnsw_backlog_bytes",
            resp_bulk_str(&first.backlog.bytes().to_string()),
        );
        put(
            "hnsw_indexes",
            resp_array(
                graphs
                    .iter()
                    .map(|(field, graph)| {
                        resp_array(simple_names(
                            vec![
                                resp_bulk_str("field"),
                                resp_bulk_str(field),
                                resp_bulk_str("live_count"),
                                resp_bulk_str(&graph.live_count.load(Relaxed).to_string()),
                                resp_bulk_str("tombstone_count"),
                                resp_bulk_str(&graph.tombstone_count.load(Relaxed).to_string()),
                                resp_bulk_str("tombstone_ratio"),
                                resp_bulk_str(&format!("{:.4}", graph.tombstone_ratio())),
                                resp_bulk_str("compaction_in_progress"),
                                resp_bulk_str(if graph.compaction_in_progress.load(Relaxed) {
                                    "1"
                                } else {
                                    "0"
                                }),
                                resp_bulk_str("backlog"),
                                resp_bulk_str(&graph.backlog.len().to_string()),
                            ],
                            valkey,
                        ))
                    })
                    .collect(),
            ),
        );
        // The helper threads that link them (server-wide), and how many of
        // them take jobs now: `search-index-threads auto` changes that. After
        // `hnsw_indexes`, so that the fields before keep their places.
        let (threads, active) = crate::vector::backlog::threads();
        put("hnsw_index_threads", resp_bulk_str(&threads.to_string()));
        put(
            "hnsw_index_threads_active",
            resp_bulk_str(&active.to_string()),
        );
    }

    let copies: Vec<Vec<u8>> = def
        .fields
        .iter()
        .filter_map(|f| match def.indexes.get(&f.name) {
            Some(LiveIndex::Flat(flat)) => flat.int8_copy().map(|c| (f.name.as_str(), c)),
            _ => None,
        })
        .map(|(field, (bytes, skipped, rescored))| {
            resp_array(simple_names(
                vec![
                    resp_bulk_str("field"),
                    resp_bulk_str(field),
                    resp_bulk_str("bytes"),
                    resp_bulk_str(&bytes.to_string()),
                    resp_bulk_str("skipped"),
                    resp_bulk_str(&skipped.to_string()),
                    resp_bulk_str("rescored"),
                    resp_bulk_str(&rescored.to_string()),
                ],
                valkey,
            ))
        })
        .collect();
    if !copies.is_empty() {
        put("flat_int8_indexes", resp_array(copies));
    }

    Some(resp_map_for(resp, out))
}

/// The error for an index that does not exist, as Redis 8 gives it for
/// every command that names one: `SEARCH_INDEX_NOT_FOUND`, then the name.
/// Clients look for "not found" in it to know they should create the index.
pub(crate) fn no_such_index(name: &str) -> String {
    format!("SEARCH_INDEX_NOT_FOUND Index not found: {name}")
}

/// Whether `error`, a node's error reply without its `-` (its line ending
/// may still be there), is [`no_such_index`]'s, or the wording KiviDB used
/// before it.
pub(crate) fn is_no_such_index(error: &str) -> bool {
    let error = error.trim_end();
    error.starts_with("SEARCH_INDEX_NOT_FOUND ")
        || error.ends_with("no such index")
        || (error.starts_with("Index with name '") && error.contains("' not found in database "))
}

/// Whether the error text for a missing index is valkey-search's for this
/// connection: `search-resp3-reply valkey`, or `auto` and a connection that
/// named itself a GLIDE client. Like the shape of a RESP3 reply, but on
/// every protocol. Not for a node answering a coordinator of its cluster
/// (a forwarded search or schema command), and not inside a script, which
/// reads the Redis text whoever calls it.
pub(crate) fn valkey_wording(ctx: &Ctx) -> bool {
    let setting = RESP3_REPLY.load(std::sync::atomic::Ordering::Relaxed);
    if setting == RESP3_REDIS {
        return false;
    }
    let glide = setting == RESP3_AUTO && ctx.client_registry.get_glide(ctx.client_id);
    let forwarded =
        crate::cluster::search::is_forwarded(ctx) || crate::cluster::ddl::is_forwarded(ctx);
    #[cfg(feature = "lua")]
    let in_script = crate::commands::lua::script_eval_script_resp().is_some();
    #[cfg(not(feature = "lua"))]
    let in_script = false;
    wording_is_valkey(setting, glide, forwarded, in_script)
}

/// The decision of [`valkey_wording`]: `setting` is the value of
/// `search-resp3-reply`, `glide` whether an `auto` connection is a GLIDE
/// client's.
fn wording_is_valkey(setting: u8, glide: bool, forwarded: bool, in_script: bool) -> bool {
    if forwarded || in_script {
        return false;
    }
    match setting {
        RESP3_REDIS => false,
        RESP3_VALKEY => true,
        _ => glide,
    }
}

/// `reply`, if it is the error [`no_such_index`] makes, worded as
/// valkey-search words it: `Index with name '<name>' not found in database
/// <db>`. Any other reply is returned as it is.
pub(crate) fn valkey_missing_index(reply: Vec<u8>, db: usize) -> Vec<u8> {
    const HEAD: &[u8] = b"-SEARCH_INDEX_NOT_FOUND Index not found: ";
    if let Some(name) = reply
        .strip_prefix(HEAD)
        .and_then(|rest| rest.strip_suffix(b"\r\n"))
        && !name.contains(&b'\r')
        && !name.contains(&b'\n')
    {
        let mut out = b"-Index with name '".to_vec();
        out.extend_from_slice(name);
        out.extend_from_slice(format!("' not found in database {db}\r\n").as_bytes());
        return out;
    }
    reply
}

// ── Running a filter ──────────────────────────────────────────────────────────

/// One document a query matched.
pub(crate) struct Match {
    pub key: String,
    /// Relevance: BM25 over the query's words; 1 for a query with none.
    pub score: f64,
    /// The distance a `VECTOR_RANGE` clause measured, if the query has one.
    pub distance: Option<f32>,
    /// The distances it is shown with, by name (`$YIELD_DISTANCE_AS`).
    pub yields: Vec<(String, f32)>,
}

/// Documents a filter accepted, and whether the scan stopped because the
/// query's timeout ran out.
pub(crate) struct FilterHits {
    pub matches: Vec<Match>,
    pub timed_out: bool,
}

/// When the query must stop. `timeout_ms` is the command's `TIMEOUT`, or
/// the engine's `FT.CONFIG TIMEOUT` (`search-timeout`) when the command did
/// not name one. `0` is no limit, and the default.
pub(crate) fn search_deadline(timeout_ms: Option<u64>) -> Option<Instant> {
    let ms =
        timeout_ms.unwrap_or_else(|| crate::commands::search_tools::config_number("TIMEOUT", 0));
    if ms == 0 {
        None
    } else {
        // A limit further off than the clock can count is none: adding it
        // would panic where the clock counts less far.
        Instant::now().checked_add(Duration::from_millis(ms))
    }
}

pub(crate) fn past_deadline(deadline: Option<Instant>) -> bool {
    deadline.is_some_and(|d| Instant::now() >= d)
}

/// Documents between clock reads during a scan. A million-document query
/// then pays a thousand reads, not a million.
pub(crate) const DEADLINE_EVERY: u32 = 1024;

/// True when `deadline` has passed, reading the clock every [`DEADLINE_EVERY`]
/// documents. `seen` is how many have been looked at since the last read.
pub(crate) fn deadline_due(deadline: Option<Instant>, seen: &mut u32) -> bool {
    if deadline.is_none() {
        return false;
    }
    *seen += 1;
    if *seen < DEADLINE_EVERY {
        return false;
    }
    *seen = 0;
    past_deadline(deadline)
}

/// Every document of `db` into `each`, shard by shard, until `deadline` has
/// passed: then true. The clock is read between runs of [`DEADLINE_EVERY`]
/// documents, counted across shards, and only while documents are left to
/// read: a scan that got to the end is whole, however long it took.
///
/// Not in the loop over the documents of a run: the scan waits on memory,
/// document after document, and with a check in that loop, however cheap,
/// the compiler kept less of the per-document work inline. Filtered KNN
/// queries took 12% longer that way.
pub(crate) fn scan_docs(
    db: &Db,
    deadline: Option<Instant>,
    mut each: impl FnMut(&str, ValueRef<'_>),
) -> bool {
    let run = DEADLINE_EVERY as usize;
    let mut seen = 0usize;
    for shard in db.iter() {
        let map = shard.read();
        let expired = expired_in(&map);
        let mut left = map.len();
        let mut docs = map.iter();
        while left > 0 {
            if seen >= run {
                seen = 0;
                if past_deadline(deadline) {
                    return true;
                }
            }
            let this_run = left.min(run);
            if expired.is_empty() {
                for (key, value) in docs.by_ref().take(this_run) {
                    each(&crate::key_bytes::text_of(key), value);
                }
            } else {
                for (key, value) in docs.by_ref().take(this_run) {
                    let key = crate::key_bytes::text_of(key);
                    let key: &str = &key;
                    if !expired.contains(key) {
                        each(key, value);
                    }
                }
            }
            left -= this_run;
            seen += this_run;
        }
    }
    false
}

/// The keys of a shard whose time to live has ended, which nothing has
/// deleted yet: no documents, as a read finds them.
fn expired_in(map: &crate::store::ShardMap) -> AHashSet<String> {
    if map.ttl_len() == 0 {
        return AHashSet::new();
    }
    let now = crate::commands::helpers::now_ms();
    let (due, _) = map.due(now, usize::MAX);
    due.into_iter()
        .map(|key| crate::key_bytes::text_of(&key).into_owned())
        .collect()
}

/// Whether a step over `n` items that cannot stop part-way (a sort) is to
/// be left out because the deadline has passed. Fewer than
/// [`DEADLINE_EVERY`] items cost less than reading the clock, and always
/// run: a query that small is never reported as cut short.
pub(crate) fn no_time_for(deadline: Option<Instant>, n: usize) -> bool {
    n >= DEADLINE_EVERY as usize && past_deadline(deadline)
}

/// `ON_TIMEOUT fail` errors instead of returning what was found.
pub(crate) fn on_timeout_fails() -> bool {
    crate::commands::search_tools::on_timeout_fails()
}

/// The exact words a query looks for: what relevance is scored on, and what
/// `HIGHLIGHT` marks.
pub(crate) fn query_terms(filter: &Filter, out: &mut AHashSet<String>) {
    match filter {
        Filter::Text {
            term: TextMatch::Exact(term) | TextMatch::Expanded(term) | TextMatch::Phonetic(term),
            ..
        } => {
            out.insert(term.clone());
        }
        // A stem, written as the index has it.
        Filter::Text {
            term: TextMatch::Stem(stem),
            ..
        } => {
            out.insert(format!("{}{}", crate::vector::stem::STEM_PREFIX, stem.stem));
        }
        Filter::Phrase { terms, .. } => out.extend(terms.iter().cloned()),
        Filter::And(l, r) | Filter::Or(l, r) => {
            query_terms(l, out);
            query_terms(r, out);
        }
        Filter::Optional(inner) => query_terms(inner, out),
        _ => {}
    }
}

/// The documents that could match, read off the TEXT index (by their ids),
/// and whether they are exactly the documents that match — or `None` if the
/// filter has to be tried on every document.
///
/// A word, a stem, a prefix, suffix or infix, and `AND` and `OR` of them,
/// are exact: the TEXT index holds every document's words as they are now
/// (and no stopword, which a pattern does not match, as in Redis). A phrase
/// gives the documents to try: it is about where the words are.
/// Whether `filter` has a word in it that [`candidates`] reads off the TEXT
/// index, and so may give documents as the matches without trying them.
fn has_words(filter: &Filter) -> bool {
    match filter {
        Filter::Text { .. } => true,
        Filter::And(l, r) | Filter::Or(l, r) => has_words(l) || has_words(r),
        _ => false,
    }
}

fn candidates(filter: &Filter, def: &IndexDef) -> Option<(Bits, bool)> {
    let numbers = |fields: &[String]| -> Vec<u16> {
        fields.iter().filter_map(|f| def.text_field(f)).collect()
    };
    let word = |fields: &[String], term: &str| {
        let mut out = Bits::new();
        def.text.read().docs_with(term, &numbers(fields), &mut out);
        out
    };
    let matching = |fields: &[String], pick: &dyn Fn(&str) -> bool| {
        let mut out = Bits::new();
        def.text
            .read()
            .docs_matching(&numbers(fields), pick, &mut out);
        out
    };
    match filter {
        Filter::MatchNone => Some((Bits::new(), true)),
        Filter::Text { fields, term } => Some(match term {
            // A stopword a synonym brings in is in no index.
            TextMatch::Exact(t) | TextMatch::Expanded(t) | TextMatch::Phonetic(t) => {
                (word(fields, t), !def.is_stopword(t))
            }
            TextMatch::Stem(stem) => {
                let term = format!("{}{}", crate::vector::stem::STEM_PREFIX, stem.stem);
                (word(fields, &term), true)
            }
            TextMatch::Prefix(p) => (matching(fields, &|tok| tok.starts_with(p.as_str())), true),
            TextMatch::Suffix(s) => (matching(fields, &|tok| tok.ends_with(s.as_str())), true),
            TextMatch::Infix(s) => (matching(fields, &|tok| tok.contains(s.as_str())), true),
            // Every word of the vocabulary would have to be measured against
            // it; trying the documents costs the same.
            TextMatch::Fuzzy(..) => return None,
        }),
        Filter::Phrase { fields, terms } => {
            // Stopwords hold a place in the phrase but are in no index.
            let mut sets = terms
                .iter()
                .filter(|t| !def.is_stopword(t))
                .map(|t| word(fields, t));
            let mut all = sets.next()?;
            for set in sets {
                all.and_with(&set);
            }
            Some((all, false))
        }
        Filter::And(l, r) => match (candidates(l, def), candidates(r, def)) {
            (Some((mut a, exact_a)), Some((b, exact_b))) => {
                a.and_with(&b);
                Some((a, exact_a && exact_b))
            }
            (Some((a, _)), None) | (None, Some((a, _))) => Some((a, false)),
            (None, None) => None,
        },
        Filter::Or(l, r) => match (candidates(l, def), candidates(r, def)) {
            (Some((mut a, exact_a)), Some((b, exact_b))) => {
                a.or_with(&b);
                Some((a, exact_a && exact_b))
            }
            _ => None,
        },
        _ => None,
    }
}

// ── Answering from postings ──────────────────────────────────────────────────
//
// An index with a TAG or NUMERIC field keeps postings for them (see
// `vector::postings`). A filter made of TAG and NUMERIC clauses, `AND`, `OR`,
// `NOT`, `*` and `~`, is then a set of document ids read off them, exactly
// the documents the filter matches: nothing is read to find them. So is a
// TEXT word, stem or pattern, read off the TEXT index (`vector::text`); a
// phrase narrows the set to the documents its words are in, and the set is
// then one to try the filter on. A clause the postings know nothing of
// (a fuzzy word, a vector range) leaves the documents the rest allows, if
// the rest allows fewer than all: those are tried. Only a filter that
// allows anything the postings cannot narrow is tried on every document.

use crate::vector::postings::{Bits, Postings};

/// What postings say of the documents a filter matches.
enum Cand {
    /// Exactly these.
    Exact(Bits),
    /// Among these: each is to be tried.
    Superset(Bits),
    /// Any of them.
    Unknown,
}

fn resolve(filter: &Filter, def: &IndexDef, p: &Postings) -> Cand {
    let known = |found: Option<Bits>| found.map_or(Cand::Unknown, Cand::Exact);
    match filter {
        Filter::MatchAll | Filter::Optional(_) => Cand::Exact(p.live().clone()),
        Filter::MatchNone => Cand::Exact(Bits::new()),
        Filter::Tag {
            field,
            values,
            prefixes,
            separator,
            case_sensitive,
        } => known(p.tag(field, values, prefixes, *separator, *case_sensitive)),
        Filter::Numeric {
            field,
            lo,
            lo_exclusive,
            hi,
            hi_exclusive,
        } => known(p.range(field, *lo, *lo_exclusive, *hi, *hi_exclusive)),
        Filter::NumericNot { field, value } => known(p.not_equal(field, *value)),
        Filter::Geo {
            field,
            lon,
            lat,
            radius_m,
            ..
        } => known(p.geo_within(field, *lon, *lat, *radius_m)),
        Filter::GeoShape {
            field, verdicts, ..
        } => known(p.shape_matching(field, verdicts)),
        Filter::Text { .. } | Filter::Phrase { .. } => match candidates(filter, def) {
            Some((ids, true)) => Cand::Exact(ids),
            Some((ids, false)) => Cand::Superset(ids),
            None => Cand::Unknown,
        },
        Filter::VectorRange { .. } => Cand::Unknown,
        Filter::And(..) => resolve_and(filter, def, p),
        Filter::Or(l, r) => match (resolve(l, def, p), resolve(r, def, p)) {
            (Cand::Exact(mut a), Cand::Exact(b)) => {
                a.or_with(&b);
                Cand::Exact(a)
            }
            (Cand::Unknown, _) | (_, Cand::Unknown) => Cand::Unknown,
            (Cand::Exact(mut a) | Cand::Superset(mut a), Cand::Exact(b) | Cand::Superset(b)) => {
                a.or_with(&b);
                Cand::Superset(a)
            }
        },
        Filter::Not(inner) => match resolve(inner, def, p) {
            Cand::Exact(b) => {
                let mut all = p.live().clone();
                all.and_not(&b);
                Cand::Exact(all)
            }
            _ => Cand::Unknown,
        },
    }
}

/// The clauses of a chain of `AND`s, `a b c` being `And(And(a, b), c)` or
/// `And(a, And(b, c))`, in their order.
fn and_clauses<'f>(filter: &'f Filter, out: &mut Vec<&'f Filter>) {
    match filter {
        Filter::And(l, r) => {
            and_clauses(l, out);
            and_clauses(r, out);
        }
        other => out.push(other),
    }
}

/// At most how many documents `clause` matches, if postings can also try it
/// on one document at a time ([`keep`]): a TAG clause, a NUMERIC range or
/// `!=`, of a field with postings. Read without reading any set: the sizes
/// of the tags' sets, two binary searches of the sorted values.
fn most(clause: &Filter, p: &Postings) -> Option<usize> {
    match clause {
        Filter::Tag {
            field,
            values,
            prefixes,
            separator,
            case_sensitive,
        } => p.tag_most(field, values, prefixes, *separator, *case_sensitive),
        Filter::Numeric {
            field,
            lo,
            lo_exclusive,
            hi,
            hi_exclusive,
        } => p.range_most(field, *lo, *lo_exclusive, *hi, *hi_exclusive),
        Filter::NumericNot { field, .. } => p.numbers(field).map(|_| p.len()),
        _ => None,
    }
}

/// Keep the documents of `ids` that `clause` (one [`most`] answers for)
/// matches, each tried on its own: true if it could. False, `ids` as they
/// were, where postings cannot try the clause that way; its set is read.
fn keep(clause: &Filter, p: &Postings, ids: &mut Bits) -> bool {
    match clause {
        Filter::Tag {
            field,
            values,
            prefixes,
            separator,
            case_sensitive,
        } => p.keep_tag(field, values, prefixes, *separator, *case_sensitive, ids),
        Filter::Numeric {
            field,
            lo,
            lo_exclusive,
            hi,
            hi_exclusive,
        } => p.keep_range(field, *lo, *lo_exclusive, *hi, *hi_exclusive, ids),
        Filter::NumericNot { field, value } => p.keep_not_equal(field, *value, ids),
        _ => false,
    }
}

/// A set at most 1/`TRY_EACH` the size of the next clause's is narrowed by
/// trying its documents on that clause one at a time, instead of reading
/// the clause's whole set to intersect with it.
const TRY_EACH: usize = 8;

/// What postings say of an `AND` of clauses: the documents every clause
/// matches, exactly if postings know each clause exactly.
///
/// The clauses postings can try one document at a time (TAG, NUMERIC) are
/// taken from the one matching the fewest documents up, which [`most`] says
/// without reading a set. The first one's set is read; each next one either
/// has its set read and intersected, or, when the documents left are far
/// fewer than its set (`@is_hidden:[0 0]`, which every document matches,
/// beside `@subset:{u123}`, which 150 do), tries those documents one by one.
/// Once none is left, the rest are not looked at: an `AND` with a tag no
/// document holds costs that tag's lookup. The other clauses are read as
/// [`resolve`] reads them, first. The documents, and whether they are
/// exactly the matches, are those of intersecting every clause's set in
/// any order.
fn resolve_and(filter: &Filter, def: &IndexDef, p: &Postings) -> Cand {
    let mut clauses = Vec::new();
    and_clauses(filter, &mut clauses);
    let mut tried: Vec<(usize, &Filter)> = Vec::new();
    let mut known: Option<Bits> = None;
    let mut exact = true;
    let mut every_doc = false;
    for clause in clauses {
        if let Some(most) = most(clause, p) {
            tried.push((most, clause));
            continue;
        }
        let ids = match clause {
            // Every document: the others' sets, or the whole of them.
            Filter::MatchAll | Filter::Optional(_) => {
                every_doc = true;
                continue;
            }
            _ => match resolve(clause, def, p) {
                Cand::Exact(ids) => ids,
                Cand::Superset(ids) => {
                    exact = false;
                    ids
                }
                Cand::Unknown => {
                    exact = false;
                    continue;
                }
            },
        };
        match &mut known {
            Some(all) => all.and_with(&ids),
            None => known = Some(ids),
        }
    }
    // Stable: clauses of equal size in the query's order.
    tried.sort_by_key(|&(most, _)| most);
    let mut left = known.as_ref().map(Bits::count);
    for (most, clause) in tried {
        if left == Some(0) {
            break;
        }
        let one_by_one = left.is_some_and(|n| n.saturating_mul(TRY_EACH) <= most);
        let kept = match &mut known {
            Some(ids) if one_by_one => keep(clause, p, ids),
            _ => false,
        };
        if !kept {
            let set = match resolve(clause, def, p) {
                Cand::Exact(set) => set,
                Cand::Superset(set) => {
                    exact = false;
                    set
                }
                Cand::Unknown => {
                    exact = false;
                    continue;
                }
            };
            match &mut known {
                Some(ids) => ids.and_with(&set),
                None => known = Some(set),
            }
        }
        left = known.as_ref().map(Bits::count);
    }
    if every_doc {
        match &mut known {
            Some(ids) => ids.and_with(p.live()),
            None => known = Some(p.live().clone()),
        }
    }
    match known {
        None => Cand::Unknown,
        Some(ids) if exact => Cand::Exact(ids),
        Some(ids) => Cand::Superset(ids),
    }
}

/// The documents a query is to look at, read off the index's postings.
pub(crate) struct Plan {
    pub ids: Bits,
    /// They are exactly the matches; otherwise each is to be tried.
    pub exact: bool,
    /// Some documents of the index have fields with a time to live: what
    /// their postings hold may be behind them (whether they match was tried
    /// on them).
    pub volatile: bool,
    /// [`Postings::given_back`] as the ids were read. Once it has moved, an
    /// id may have been given to another document since: its document is
    /// tried against the filter, as where the ids are not exact.
    ///
    /// [`Postings::given_back`]: crate::vector::postings::Postings::given_back
    pub given_back: u64,
}

/// The documents of `def` that `filter` may match, among `only` if given,
/// from postings: `None` if they cannot narrow it, and every document is to
/// be tried.
pub(crate) fn plan(
    ctx: &Ctx,
    def: &IndexDef,
    filter: &Filter,
    only: Option<&AHashSet<String>>,
    now: &crate::types::QueryClock,
) -> Option<Plan> {
    plan_in(ctx.store, *ctx.selected_db, def, filter, only, now)
}

/// [`plan`], for database `db` of `store`.
fn plan_in(
    store: &crate::store::Store,
    db: usize,
    def: &IndexDef,
    filter: &Filter,
    only: Option<&AHashSet<String>>,
    now: &crate::types::QueryClock,
) -> Option<Plan> {
    // The postings are of the index's own database's documents.
    if !def.keeps_postings() || def.db_index != db {
        return None;
    }
    // A hash with field TTLs can lose a field to a read before the indexes
    // hear of it: such documents are tried, whatever the postings say of
    // them. Which ones they are is read before the postings are. The sweep
    // that brings the postings up to date with such a hash writes to them,
    // or queues the write for whoever takes their lock next, and only then
    // stops watching the hash. Read after the postings, the list could miss
    // a hash whose sweep ran in between, its write queued behind this read:
    // the postings had it as it was, and it was not tried. FT.AGGREGATE then
    // counted a document the filter no longer matched (#347).
    let watched: Vec<String> = crate::field_expiry::watched_keys(store, db)
        .iter()
        .map(|key| crate::key_bytes::text_of(key).into_owned())
        .collect();
    let (mut ids, exact, volatile, given_back) = {
        let p = def.postings.read();
        if !p.enabled() || p.unused {
            return None;
        }
        let given_back = p.given_back();
        let (mut ids, exact) = match resolve(filter, def, &p) {
            Cand::Exact(ids) => (ids, true),
            Cand::Superset(ids) => (ids, false),
            Cand::Unknown => return None,
        };
        if let Some(only) = only {
            let mut named = Bits::new();
            for key in only {
                if let Some(id) = p.id(key) {
                    named.set(id);
                }
            }
            ids.and_with(&named);
        }
        // Trying nearly every document one by one costs more than reading
        // them all in order.
        if !exact && ids.count() * 2 > p.len() {
            return None;
        }
        #[cfg(test)]
        crate::test_hooks::at("plan: postings read");
        let volatile: Vec<(String, u32)> = watched
            .into_iter()
            .filter(|key| only.is_none_or(|only| only.contains(key)))
            .filter_map(|key| p.id(&key).map(|id| (key, id)))
            .collect();
        (ids, exact, volatile, given_back)
    };
    let store = &store[db];
    let any_volatile = !volatile.is_empty();
    // Each of them is set or unset in `ids`: a list is made a bitmap first
    // where that costs less than a binary search (and a move) each.
    if ids.is_list() {
        let below = volatile
            .iter()
            .map(|&(_, id)| id)
            .chain(ids.last())
            .max()
            .map_or(0, |id| id as usize + 1);
        if ids.bitmap_pays(volatile.len(), below) {
            ids.make_bitmap(below);
        }
    }
    for (key, id) in volatile {
        if exact {
            let matches = with_doc(store, def, &key, now, |fields, _| {
                filter::eval(filter, fields)
            });
            if matches == Some(true) {
                ids.set(id);
            } else {
                ids.unset(id);
            }
        } else {
            ids.set(id);
        }
    }
    Some(Plan {
        ids,
        exact,
        volatile: any_volatile,
        given_back,
    })
}

/// The keys of the documents `ids` names, in id order.
pub(crate) fn keys_of(def: &IndexDef, ids: &Bits) -> Vec<Arc<str>> {
    let p = def.postings.peek();
    ids.iter().filter_map(|id| p.key(id).cloned()).collect()
}

/// The keys of `plan`'s ids, and whether they are exactly the matches: not
/// once an id has been given back since the plan read them (see
/// [`Plan::given_back`]), when each is to be tried against the filter.
pub(crate) fn plan_keys(def: &IndexDef, plan: &Plan) -> (Vec<Arc<str>>, bool) {
    let p = def.postings.peek();
    let keys = plan
        .ids
        .iter()
        .filter_map(|id| p.key(id).cloned())
        .collect();
    (keys, plan.exact && p.given_back() == plan.given_back)
}

/// [`plan_keys`], each with the number of its document's last write, with
/// `in_order` in the order the documents were written
/// (`Postings::first_written`), to `deadline`: cut short, the first of those
/// found, and true last. Without, in id order, as [`plan_keys`].
pub(crate) fn plan_keys_for(
    def: &IndexDef,
    plan: &Plan,
    in_order: bool,
    deadline: Option<Instant>,
) -> (Vec<(Arc<str>, u64)>, bool, bool) {
    let p = def.postings.peek();
    let numbered = |id: u32| p.key(id).map(|key| (Arc::clone(key), p.written(id)));
    if !in_order {
        let keys = plan.ids.iter().filter_map(numbered).collect();
        return (keys, plan.exact && p.given_back() == plan.given_back, false);
    }
    let all = plan.ids.count();
    let mut clock = Clock::new(deadline);
    let keys = first_written(&p, &plan.ids, all, all, false, &mut clock)
        .into_iter()
        .filter_map(numbered)
        .collect();
    (
        keys,
        plan.exact && p.given_back() == plan.given_back,
        clock.out,
    )
}

/// Relevance of the document at `key`, whose fields are `fields`, for the
/// query `scoring` was made for: as Redis 8 scores it (see `vector::score`).
pub(crate) fn relevance(
    def: &IndexDef,
    key: &str,
    fields: &Fields,
    scoring: &crate::vector::score::Scoring,
    json: Option<&crate::json_tree::Value>,
) -> f64 {
    scoring.score(def, key, fields, json)
}

/// Every document of the index that the filter accepts, scored by `scorer`
/// (`SCORER`). In no particular order. Stops when `deadline` has passed, and
/// then `timed_out` is true.
pub(crate) fn filter_search_scored(
    ctx: &Ctx,
    def: &IndexDef,
    filter: &Filter,
    only: Option<&AHashSet<String>>,
    deadline: Option<Instant>,
    now: &crate::types::QueryClock,
    scorer: crate::vector::score::Scorer,
) -> FilterHits {
    let scoring = crate::vector::score::Scoring::new(def, filter, scorer);
    let range = filter.vector_range();
    let yields = !filter.yield_names().is_empty();
    let mut out: Vec<Match> = Vec::new();
    let timed_out = filter_each(
        ctx,
        def,
        filter,
        only,
        deadline,
        now,
        |key, fields, json| {
            out.push(Match {
                key: key.to_string(),
                score: relevance(def, key, fields, &scoring, json),
                distance: range.and_then(|clause| filter::range_distance(clause, fields)),
                yields: if yields {
                    filter::yielded(filter, fields)
                } else {
                    Vec::new()
                },
            });
        },
    );
    FilterHits {
        matches: out,
        timed_out,
    }
}

/// Every document of the index that the filter accepts, into `accept`, with
/// its key and fields: [`filter_search_scored`] without the copies, for a caller
/// that keeps only some of them. True if it stopped because `deadline` had
/// passed. `accept` may run under a shard's read lock.
pub(crate) fn filter_each(
    ctx: &Ctx,
    def: &IndexDef,
    filter: &Filter,
    only: Option<&AHashSet<String>>,
    deadline: Option<Instant>,
    now: &crate::types::QueryClock,
    mut accept: impl FnMut(&str, &Fields, Option<&crate::json_tree::Value>),
) -> bool {
    let db = &ctx.store[*ctx.selected_db];
    let mut timed_out = false;

    // From postings, if they narrow the filter: the documents they name, each
    // read only to hand it over, or to try it where they are not exact.
    if let Some(plan) = plan(ctx, def, filter, only, now) {
        let mut seen = 0u32;
        let (keys, exact) = plan_keys(def, &plan);
        for key in keys {
            if deadline_due(deadline, &mut seen) {
                return true;
            }
            with_doc(db, def, &key, now, |fields, json| {
                if exact || filter::eval(filter, fields) {
                    accept(&key, fields, json);
                }
            });
        }
        return false;
    }

    let mut consider = |key: &str, fields: &Fields, json: Option<&crate::json_tree::Value>| {
        if filter::eval(filter, fields) {
            accept(key, fields, json);
        }
    };

    // The keys to look at, if they are known without reading everything: the
    // ones the caller named, or the ones the TEXT index names. Those are the
    // matches if the TEXT index says so, and it is of this database, but for
    // the hashes with field TTLs: a read can drop a field of one before the
    // TEXT index hears of it, and they are tried, as `plan` tries them.
    // Which they are is read before the TEXT index is, for the reason it is
    // read first there; they were not tried, and a TEXT field gone to a read
    // still matched until the sweep came (#364). Only for a filter with a
    // word in it, the only kind the TEXT index answers, and turned into ids
    // under the postings' lock, as `plan` turns them: every query that tried
    // every document copied the whole list too, and every match was looked
    // up in it by key (#371).
    let watched = if has_words(filter) {
        crate::field_expiry::watched_keys(ctx.store, *ctx.selected_db)
            .iter()
            .map(|key| crate::key_bytes::text_of(key).into_owned())
            .collect()
    } else {
        Vec::new()
    };
    // Each key, and whether it is a match on the TEXT index's word.
    let found: Option<Vec<(Arc<str>, bool)>> = {
        // Every write queued so far applied (the TEXT index's part too: see
        // `postings::WithId`), and no id given back while the TEXT index's
        // are turned into keys. The postings, then the TEXT index.
        let p = def.postings.read();
        candidates(filter, def).map(|(ids, exact)| {
            let exact = exact && def.db_index == *ctx.selected_db;
            let mut tried = Bits::new();
            if exact {
                for key in &watched {
                    if let Some(id) = p.id(key) {
                        tried.set(id);
                    }
                }
            }
            ids.iter()
                .filter_map(|id| Some((Arc::clone(p.key(id)?), exact && !tried.get(id))))
                .collect()
        })
    };
    let known: Option<Vec<(Arc<str>, bool)>> = match (only, found) {
        (Some(only), Some(found)) => Some(
            found
                .into_iter()
                .filter(|(k, _)| only.contains(&**k))
                .collect(),
        ),
        (Some(only), None) => Some(
            only.iter()
                .map(|k| (Arc::from(k.as_str()), false))
                .collect(),
        ),
        (None, found) => found,
    };
    match known {
        Some(keys) => {
            let mut seen = 0u32;
            for (key, matches) in &keys {
                let key: &str = key;
                if deadline_due(deadline, &mut seen) {
                    timed_out = true;
                    break;
                }
                if !covers(def, key) {
                    continue;
                }
                with_doc(db, def, key, now, |fields, json| {
                    if *matches || filter::eval(filter, fields) {
                        accept(key, fields, json);
                    }
                });
            }
        }
        None => {
            timed_out = scan_docs(db, deadline, |key, value| {
                if !covers(def, key) {
                    return;
                }
                if let Some(fields) =
                    crate::vector::query_doc_fields(&def.on, &def.fields, value, now)
                {
                    if !crate::vector::matches_filter_doc(def, key, &fields) {
                        return;
                    }
                    let json = fields.json();
                    consider(key, &fields, json);
                }
            });
        }
    }
    // A scan that reached the end is whole, however long it took: only one
    // that stopped early has timed out.
    timed_out
}

/// Whether a nearest-neighbour search leaves out its hit at `key`: the key
/// holds no document of the kind the index covers now (it was deleted or
/// written over, and its vector is still in the index until the write lets
/// go of its shard), or the query is not to see the document's `field`
/// ([`field_hidden`]). One read of the shard, let go before the hash is
/// read.
pub(crate) fn hit_left_out(
    db: &Db,
    on: &crate::vector::IndexOn,
    key: &str,
    field: &str,
    now: &crate::types::QueryClock,
) -> bool {
    let key = crate::key_bytes::bytes_of(key);
    let hash = {
        let shard = crate::store::get_shard(db, &*key).read();
        let Some(value) = shard.get(&*key) else {
            return true;
        };
        if !crate::vector::is_document(on, value) {
            return true;
        }
        if !crate::field_expiry::any_watched() {
            return false;
        }
        match value {
            ValueRef::HashEx(hash) => std::sync::Arc::clone(hash),
            _ => return false,
        }
    };
    hash.read().hides(field, now.get())
}

/// Whether a query is not to see `field` of the document at `key`: a hash
/// field past its deadline and not removed yet, as [`with_doc`] leaves it
/// out. A vector index holds such a field's vector until the removal
/// reindexes the hash, so a nearest-neighbour search asks this of its hits.
/// The shard is let go before the hash is read, as in `with_doc`.
pub(crate) fn field_hidden(
    db: &Db,
    key: &str,
    field: &str,
    now: &crate::types::QueryClock,
) -> bool {
    if !crate::field_expiry::any_watched() {
        return false;
    }
    let key = crate::key_bytes::bytes_of(key);
    let value = crate::store::get_shard(db, &*key)
        .read()
        .get(&*key)
        .and_then(ValueRef::in_memory);
    let Some(KiviDBValue::HashEx(hash)) = value else {
        return false;
    };
    hash.read().hides(field, now.get())
}

/// Run `f` on the document at `key`, if there is one of the kind the index
/// covers: on its fields, and for a JSON document on the document too. `now`
/// is the moment the query judges field deadlines by, read once per query
/// (`types::field_now`), so that it sees every document at the same moment.
pub(crate) fn with_doc<R>(
    db: &Db,
    def: &IndexDef,
    key: &str,
    now: &crate::types::QueryClock,
    f: impl FnOnce(&Fields, Option<&crate::json_tree::Value>) -> R,
) -> Option<R> {
    // Out of the shard, so that its lock is not held while `f` runs. A key
    // whose time to live has ended is no document, though nothing has
    // deleted it yet.
    // A document is named by `key_bytes::text_of` of its key.
    let key = crate::key_bytes::bytes_of(key);
    let value = {
        let map = crate::store::get_shard(db, &*key).read();
        let (value, expires) = map.get_expiring(&*key)?;
        if expires.is_some_and(crate::commands::helpers::is_past) {
            return None;
        }
        // On disk, for an index whose walk has not come to it: it has not met it.
        value.in_memory()?
    };
    match (&def.on, &value) {
        (IndexOn::Hash, KiviDBValue::Hash(hash)) => Some(f(&hash.read(), None)),
        (IndexOn::Hash, KiviDBValue::HashEx(hash)) => {
            let hash = hash.read();
            let shown = hash.shown(now.get());
            // Every field due: no document, as HGETALL shows it empty.
            if shown.is_empty() {
                return None;
            }
            Some(f(&shown, None))
        }
        (IndexOn::Json, KiviDBValue::Json(doc)) => {
            let doc = doc.read();
            Some(f(
                &crate::vector::project_json(&def.fields, &doc),
                Some(&doc),
            ))
        }
        _ => None,
    }
}

// ── The page, from postings ──────────────────────────────────────────────────
//
// A query whose matches the postings know exactly (`Plan::exact`), in an
// order they know too, has its page picked from them: of the 250,000
// documents a broad TAG filter matches, the ten on the page are read, not
// the 250,000. How many match is the size of the set. What the reply shows
// of a document (its fields, score, sort key) is read off the documents of
// the page, as the full path reads it, so the reply is the full path's.
//
// The orders are the full path's:
// * no SORTBY: by relevance, then by key. Without a query word to score,
//   every match scores the same, so: by key.
// * SORTBY a NUMERIC field: by its number (`f64::total_cmp`), then by key;
//   the documents without a number last, by key, either way round.
//
// A key whose time to live has ended is no document, though nothing has
// deleted it yet (`with_doc`): those are found in the keyspace's lists of
// keys with a time to live, while the lists are no longer than the matches
// are many. In a cluster, only the keys of the slots this node serves count.
//
// The full path answers instead whenever this cannot: text to score, a
// vector clause, SORTBY another kind of field, a NUMERIC field holding NaN
// (no place in the postings' order), field TTLs under a numeric order, more
// keys with a time to live than matches, or a document of the page found
// changed since the postings were read.

/// A page of FT.SEARCH picked from postings, and how many documents match.
struct Posted {
    page: Vec<Hit>,
    total: usize,
    timed_out: bool,
}

/// What a page picked from postings is in the order of.
#[derive(Clone, Copy)]
enum PageOrder<'a> {
    /// The order the documents were written in (`Postings::first_written`):
    /// what relevance comes down to when every match scores the same.
    Written,
    /// The number in the NUMERIC field read from `field`, then the order the
    /// documents were written in; descending, the reverse of the two.
    Number { field: &'a str, ascending: bool },
}

/// The deadline of a pick from postings: the clock read every
/// [`DEADLINE_EVERY`] steps, and once past it, past it.
struct Clock {
    deadline: Option<Instant>,
    seen: u32,
    out: bool,
}

impl Clock {
    fn new(deadline: Option<Instant>) -> Self {
        Self {
            deadline,
            seen: 0,
            out: false,
        }
    }

    /// One more step: whether the deadline has passed.
    #[inline]
    fn ran_out(&mut self) -> bool {
        if !self.out && deadline_due(self.deadline, &mut self.seen) {
            self.out = true;
        }
        self.out
    }
}

/// Whether every document `filter` matches has the same relevance, so that
/// without SORTBY the order is the one they were written in (the full
/// path's, for matches that score the same).
/// Scored as `vector::score` scores (Redis 8's way): a word by its
/// frequency; a TAG value by how many documents hold it, against the
/// document's TEXT length, and `*` against that length too; a NUMERIC
/// clause and `NOT` the same for every document. In an index with no TEXT
/// field every length is 0. TFIDF and BM25 (not BM25STD) divide by what
/// differs from document to document.
fn every_match_scores_the_same(
    def: &IndexDef,
    filter: &Filter,
    scorer: crate::vector::score::Scorer,
) -> bool {
    use crate::vector::score::Scorer;
    fn same(filter: &Filter, lengths: bool) -> bool {
        match filter {
            Filter::MatchNone
            | Filter::Numeric { .. }
            | Filter::NumericNot { .. }
            | Filter::GeoShape { .. }
            | Filter::Not(_) => true,
            Filter::MatchAll => !lengths,
            Filter::Tag {
                values, prefixes, ..
            } => !lengths && values.len() == 1 && prefixes.is_empty(),
            Filter::And(l, r) => same(l, lengths) && same(r, lengths),
            _ => false,
        }
    }
    if def.score_field.is_some() && scorer != Scorer::Hamming {
        return false;
    }
    let lengths = def.text_fields().next().is_some();
    match scorer {
        Scorer::DocScore | Scorer::Hamming => true,
        Scorer::Tfidf | Scorer::TfidfDocNorm | Scorer::Bm25 if lengths => false,
        _ => same(filter, lengths),
    }
}

/// Each run of `items` that `level` finds level, in the order its documents
/// were written in `def` (as Redis orders them, by its document ids), or the
/// reverse with `descending`. `items` are in order otherwise, each run by
/// key: documents numbered alike (put in by one walk), and those of an index
/// that numbers none (of vectors alone), stay by key, or by key reversed.
/// Nothing is looked up where no two are level.
pub(crate) fn level_in_written_order<T>(
    def: &IndexDef,
    items: &mut [T],
    key: impl Fn(&T) -> &str,
    level: impl Fn(&T, &T) -> bool,
    descending: bool,
) {
    let mut postings = None;
    let mut start = 0;
    while start < items.len() {
        let mut end = start + 1;
        while end < items.len() && level(&items[start], &items[end]) {
            end += 1;
        }
        if end - start > 1 {
            let run = &mut items[start..end];
            if descending {
                run.reverse();
            }
            if def.gives_ids() {
                let p = postings.get_or_insert_with(|| def.postings.read());
                let written = |item: &T| {
                    let n = p.id(key(item)).map_or(u64::MAX, |id| p.written(id));
                    if descending { !n } else { n }
                };
                // Stable: those numbered alike keep their keys' order.
                run.sort_by_cached_key(written);
            }
        }
        start = end;
    }
}

/// Keys that are no documents, though postings may still hold them: see
/// [`gone_keys`].
struct GoneKeys {
    expired: Vec<crate::store::Key>,
    leaving: Vec<Box<str>>,
}

/// The keys of the selected database whose time to live has ended, which
/// nothing has deleted yet, and those an expiry is taking out. `None` where
/// finding them would look at more than `budget` keys.
fn gone_keys(ctx: &Ctx, mut budget: usize) -> Option<GoneKeys> {
    let db = &ctx.store[*ctx.selected_db];
    // The lists are gone through only as far as a key may be due
    // (`ttl_list`): keys set to live an hour, every document of the index
    // among them, are not looked at. Where more would be looked at than
    // there are matches, reading the documents costs less than going
    // through the lists.
    let mut expired: Vec<crate::store::Key> = Vec::new();
    if db.iter().any(|shard| !shard.holds_no_ttl()) {
        let now = crate::commands::helpers::now_ms();
        for shard in db.iter() {
            if shard.holds_no_ttl() {
                continue;
            }
            let map = shard.read();
            let looks = map.due_looks(now);
            if looks > budget {
                return None;
            }
            budget -= looks;
            expired.extend(map.due(now, usize::MAX).0);
        }
    }
    // And the keys an expiry has taken out of the store and not yet out of
    // the postings (`vector::mark_leaving`). Read after the lists: a key in
    // none of them by then, because an expiry took it, was marked first.
    let leaving = crate::vector::leaving(crate::vector::store_id(ctx.store), *ctx.selected_db);
    Some(GoneKeys { expired, leaving })
}

/// Keep the ids of `ids` that are documents still: not those that left the
/// index since they were read, nor the keys of `gone`, nor, in a cluster,
/// the keys of slots this node does not serve (`served`).
fn keep_present(p: &Postings, ids: &mut Bits, gone: &GoneKeys, served: Option<&[u64]>) {
    ids.and_with(p.live());
    for key in &gone.expired {
        if let Some(id) = p.id(&crate::key_bytes::text_of(key)) {
            ids.unset(id);
        }
    }
    for key in &gone.leaving {
        if let Some(id) = p.id(key) {
            ids.unset(id);
        }
    }
    if let Some(slots) = served {
        let mut kept = Bits::new();
        for id in ids.iter() {
            let slot = p.slot(id) as usize;
            if slots[slot / 64] & (1 << (slot % 64)) != 0 {
                kept.set(id);
            }
        }
        *ids = kept;
    }
}

/// The groups of a `GROUPBY` of one NUMERIC field that only counts
/// (`StreamGroups::counts_by_number`), into `stream` from the numbers the
/// postings hold: 2,000,000 documents are then a walk of two arrays, not
/// 2,000,000 keys looked up and hashes read. Only the matches without a
/// number there are read, for the text they are grouped by. True if it
/// stopped because `deadline` had passed; `None`, and `stream` as it was,
/// where the documents are to be read.
///
/// The postings are held once, for the walk: every document is counted
/// once, whatever is written meanwhile. One written again between the plan
/// and the walk, or the walk and its read, is counted by what it holds then,
/// and is not tried against the filter again: as where the documents are
/// read. No write waits for the walk (see `PostingsLock`).
pub(crate) fn count_by_number(
    ctx: &Ctx,
    def: &IndexDef,
    plan: &Plan,
    stream: &mut crate::commands::aggregate_pipeline::StreamGroups,
    served: Option<&[u64]>,
    deadline: Option<Instant>,
    now: &crate::types::QueryClock,
) -> Option<bool> {
    // A field's time to live may have taken away the number the postings
    // hold.
    if !plan.exact || plan.volatile {
        return None;
    }
    let field = stream.counts_by_number()?.to_string();
    let gone = gone_keys(ctx, plan.ids.count())?;
    let mut ids = plan.ids.clone();
    let mut walk = Clock::new(deadline);
    /// The documents that hold a number: how many, the least number of
    /// their last writes, and the least id.
    struct Counted {
        x: f64,
        members: usize,
        first: u64,
        met: u32,
    }
    let mut groups: Vec<Counted> = Vec::new();
    // By the number's bits, as a group's key is: zero and minus zero are two.
    let mut places: ahash::AHashMap<u64, u32> = ahash::AHashMap::new();
    let mut others: Vec<(Arc<str>, u64, u32)> = Vec::new();
    {
        let p = def.postings.read();
        // An id may have gone to another document since the plan.
        if p.read_all || p.given_back() != plan.given_back {
            return None;
        }
        let numbers = p.numbers(&field)?;
        keep_present(&p, &mut ids, &gone, served);
        for id in ids.iter() {
            if walk.ran_out() {
                break;
            }
            let written = p.written(id);
            let Some(x) = numbers.value(id) else {
                if let Some(key) = p.key(id) {
                    others.push((Arc::clone(key), written, id));
                }
                continue;
            };
            let at = *places.entry(x.to_bits()).or_insert_with(|| {
                groups.push(Counted {
                    x,
                    members: 0,
                    first: written,
                    met: id,
                });
                (groups.len() - 1) as u32
            });
            let group = &mut groups[at as usize];
            group.members += 1;
            group.first = group.first.min(written);
        }
    }
    drop(places);
    #[cfg(test)]
    crate::test_hooks::at("count_by_number: counted");
    for group in groups {
        stream.add_counted(group.x, group.members, group.first, group.met);
    }
    if walk.out {
        return Some(true);
    }
    // A clock of its own: these were counted by the walk's already.
    let mut read = Clock::new(deadline);
    let db = &ctx.store[*ctx.selected_db];
    for (key, written, id) in others {
        if read.ran_out() {
            break;
        }
        with_doc(db, def, &key, now, |fields, _| {
            stream.add(written, id, |name| {
                // What its row would hold, as `ft_aggregate` adds it.
                match fields.get_bytes(name) {
                    Some(v) => Some(crate::key_bytes::text_of(v)),
                    None if name == "__key" => Some((&*key).into()),
                    None => None,
                }
            });
        });
    }
    Some(read.out)
}

/// FT.SEARCH's page and count from postings, reading only the documents of
/// the page: see above. `None` where the full path is to answer.
fn page_from_postings(
    ctx: &Ctx,
    def: &IndexDef,
    filter: &Filter,
    args: &SearchArgs,
    deadline: Option<Instant>,
    now: &crate::types::QueryClock,
) -> Option<Posted> {
    // A distance is no part of the postings.
    if filter.vector_range().is_some() || !filter.yield_names().is_empty() {
        return None;
    }
    let scorer = args
        .scorer
        .unwrap_or_else(crate::vector::score::Scorer::default_scorer);
    if args.withscores
        && def.score_field.is_some()
        && scorer != crate::vector::score::Scorer::Hamming
    {
        return None;
    }
    let (order, numeric) = match &args.sortby {
        // Only the count (LIMIT 0 0): no order to keep.
        None if args.count == 0 || every_match_scores_the_same(def, filter, scorer) => {
            (PageOrder::Written, None)
        }
        None => return None,
        Some((name, ascending)) => {
            let field = def
                .field_by_attribute(name)
                .filter(|f| matches!(f.field_type, FieldType::Numeric))?;
            let order = PageOrder::Number {
                field: &field.name,
                ascending: *ascending,
            };
            (order, Some(field.name.as_str()))
        }
    };
    if def.postings.peek().read_all {
        return None;
    }
    let plan = plan(ctx, def, filter, args.inkeys.as_ref(), now)?;
    // Exactly the matches. Ordered by a number, with the numbers the
    // documents hold, which a field's time to live may have taken away.
    if !plan.exact || (plan.volatile && numeric.is_some()) {
        return None;
    }
    let mut ids = plan.ids;
    let db = &ctx.store[*ctx.selected_db];
    let gone = gone_keys(ctx, ids.count())?;

    // How many of the matches the page needs, in order.
    let need = if args.count == 0 {
        0
    } else {
        args.offset.saturating_add(args.count)
    };
    // The slots this node serves, read before the postings are: nothing
    // reads the slot table with an index's lock held. A deletion of a lost
    // slot's keys takes the postings to unindex its keys, holding what
    // makes a slot come back wait, and that waits holding the slot table
    // (see `ClusterState`, #353).
    let served_slots = ctx
        .cluster
        .enabled
        .then(|| crate::cluster::search::served_slots(ctx.cluster));
    let (picked, total, timed_out) = {
        // What was written since the plan is not among its ids. What was
        // queued is applied: an expiry unmarks a key once its removal is
        // applied or queued.
        let p = def.postings.read();
        // Documents that left the index since the plan was made.
        keep_present(&p, &mut ids, &gone, served_slots.as_deref());
        let total = ids.count();
        let need = need.min(total);
        let mut clock = Clock::new(deadline);
        let first: Vec<(u32, Option<f64>)> = match order {
            PageOrder::Written => first_written(&p, &ids, need, total, false, &mut clock)
                .into_iter()
                .map(|id| (id, None))
                .collect(),
            PageOrder::Number { field, ascending } => {
                first_by_number(&p, field, &ids, need, ascending, &mut clock)?
            }
        };
        let picked: Vec<(Arc<str>, Option<f64>)> = first
            .into_iter()
            .skip(args.offset)
            .filter_map(|(id, number)| Some((Arc::clone(p.key(id)?), number)))
            .collect();
        (picked, total, clock.out)
    };

    // The documents of the page. One that is gone, no longer matches, or
    // holds another number than the postings had was written after they
    // were read: then the full path answers. Scored as the full path scores
    // (a TEXT query, its words read off the TEXT index, comes here too when
    // sorted by a number). Only where the reply shows the scores or a
    // coordinator reads them: otherwise no part of the reply is the score,
    // and working it out cost a postings lookup by key a hit.
    let scored =
        args.withscores || SHARD.with(|s| s.get()) || crate::cluster::search::is_forwarded(ctx);
    let scoring = scored.then(|| crate::vector::score::Scoring::new(def, filter, scorer));
    let mut page = Vec::with_capacity(picked.len());
    for (key, number) in picked {
        let hit = with_doc(db, def, &key, now, |fields, json| {
            if !filter::eval(filter, fields) {
                return None;
            }
            let sort_key = match numeric {
                Some(source) => {
                    let found = sort_key_of(fields, source, true, false);
                    let same = match (&found, number) {
                        (Some(SortKey::Number(x)), Some(n)) => x.to_bits() == n.to_bits(),
                        (None, None) => true,
                        _ => false,
                    };
                    if !same {
                        return None;
                    }
                    found
                }
                None => None,
            };
            Some(Hit {
                key: key.to_string(),
                score: scoring
                    .as_ref()
                    .map_or(0.0, |scoring| relevance(def, &key, fields, scoring, json)),
                extras: Vec::new(),
                sort_key,
            })
        })
        .flatten()?;
        page.push(hit);
    }
    Some(Posted {
        page,
        total,
        timed_out,
    })
}

/// The key of document `id`, from postings `p`.
#[inline]
fn key_of(p: &Postings, id: u32) -> &str {
    p.key(id).map_or("", |key| &**key)
}

/// The first `need` of `ids` (`of` of them) in the order their documents
/// were written, or the last ones, last first, with `descending`
/// (`Postings::first_written`). Cut short when `clock` runs out: then the
/// first of those found.
fn first_written(
    p: &Postings,
    ids: &Bits,
    need: usize,
    of: usize,
    descending: bool,
    clock: &mut Clock,
) -> Vec<u32> {
    p.first_written(ids, need, of, descending, &mut || clock.ran_out())
}

/// The first `need` of `ids` in the order SORTBY gives the NUMERIC field
/// read from `field`: by the number (`f64::total_cmp`), then by the order
/// the documents were written in (as Redis, by its document ids), and
/// descending the reverse of both; those without a number last, in the
/// order they were written in, or its reverse. Each with its number. `None`
/// if a document holds NaN, which has no place in the postings' order. Cut
/// short when `clock` runs out.
fn first_by_number(
    p: &Postings,
    field: &str,
    ids: &Bits,
    need: usize,
    ascending: bool,
    clock: &mut Clock,
) -> Option<Vec<(u32, Option<f64>)>> {
    let numbers = p.numbers(field)?;
    if numbers.any_nan() {
        return None;
    }
    let mut valued = ids.clone();
    valued.and_with(numbers.has());
    let with_number = valued.count();
    let want = need.min(with_number);
    let mut picked: Vec<(f64, u32)> = Vec::with_capacity(want);
    if want > 0 {
        let value = |id: u32| numbers.value(id).unwrap_or(0.0);
        let cmp = |a: &(f64, u32), b: &(f64, u32)| {
            let order =
                a.0.total_cmp(&b.0)
                    .then_with(|| p.written(a.1).cmp(&p.written(b.1)))
                    .then_with(|| key_of(p, a.1).cmp(key_of(p, b.1)));
            if ascending { order } else { order.reverse() }
        };
        // Going through the numbers in order meets the `want` first after
        // about want * ordered / with_number of them; taking the number of
        // each, after with_number. Whichever is fewer.
        let walked = want as u128 * numbers.ordered() as u128 / with_number as u128;
        // Matches bunched up late in the numbers' order make the walk far
        // longer than that: past four times as long, it gives up, and the
        // number of each is taken instead.
        let mut gave_up = false;
        if walked < with_number as u128 {
            let mut budget = (walked * 4).max(4096);
            // Those equal to the last one wanted are taken too: the order
            // they were written in decides which of them are on the page.
            let mut last: Option<u64> = None;
            numbers.walk(ascending, |place, id| {
                if clock.ran_out() || last.is_some_and(|last| last != place) {
                    return false;
                }
                if budget == 0 {
                    gave_up = true;
                    return false;
                }
                budget -= 1;
                if valued.get(id) {
                    picked.push((value(id), id));
                    if picked.len() == want {
                        last = Some(place);
                    }
                }
                true
            });
        }
        if walked >= with_number as u128 || gave_up {
            picked.clear();
            for id in valued.iter() {
                if clock.ran_out() {
                    break;
                }
                picked.push((value(id), id));
            }
            if want < picked.len() {
                picked.select_nth_unstable_by(want, cmp);
                picked.truncate(want);
            }
        }
        picked.sort_unstable_by(cmp);
        picked.truncate(want);
    }
    let mut first: Vec<(u32, Option<f64>)> =
        picked.into_iter().map(|(n, id)| (id, Some(n))).collect();
    if need > with_number && !clock.out {
        let mut rest = ids.clone();
        rest.and_not(numbers.has());
        let of = rest.count();
        let more = first_written(p, &rest, need - with_number, of, !ascending, clock);
        first.extend(more.into_iter().map(|id| (id, None)));
    }
    Some(first)
}

// ── FT.SEARCH arguments ───────────────────────────────────────────────────────

#[derive(Default, Debug)]
struct SearchArgs {
    params: Params,
    nocontent: bool,
    withscores: bool,
    withpayloads: bool,
    withsortkeys: bool,
    /// `RETURN`: (what to read, the name to return it under).
    returns: Option<Vec<(String, String)>>,
    /// `SORTBY`: the name, and whether ascending.
    sortby: Option<(String, bool)>,
    offset: usize,
    count: usize,
    /// `FILTER field min max`.
    numeric_filters: Vec<(String, String, String)>,
    /// `GEOFILTER field lon lat radius unit` (#1004).
    geo_filters: Vec<GeoFilterArg>,
    inkeys: Option<AHashSet<String>>,
    /// `INFIELDS`: the fields (as the schema names them, `AS` if given) the
    /// query's text clauses look in. `None`: every TEXT field.
    infields: Option<Vec<String>>,
    /// `HIGHLIGHT`: the fields (empty: every TEXT field) and the two tags.
    highlight: Option<(Vec<String>, String, String)>,
    /// Command `TIMEOUT` in milliseconds. `None` uses `FT.CONFIG TIMEOUT`.
    timeout_ms: Option<u64>,
    /// `VERBATIM` and `LANGUAGE`: how the query's words are expanded.
    query: filter::QueryOptions,
    /// `SCORER`; `FT.CONFIG DEFAULT_SCORER` if not given.
    scorer: Option<crate::vector::score::Scorer>,
}

/// The fields `INFIELDS` names among FT.SEARCH's arguments from `start`
/// (the ones after the query), if it is given: for `FT.PROFILE`'s plan.
pub(crate) fn infields_arg(cmd: &[&[u8]], start: usize) -> Option<Vec<String>> {
    parse_search_args(cmd, start).ok()?.infields
}

/// A `GEOFILTER` of FT.SEARCH, as read.
#[derive(Debug, Clone)]
struct GeoFilterArg {
    field: String,
    /// `None`: a NaN, which no point is near.
    centre: Option<(f64, f64)>,
    radius_m: f64,
    /// As given, lower case: for `FT.EXPLAIN`.
    unit: String,
}

fn parse_search_args(cmd: &[&[u8]], start: usize) -> Result<SearchArgs, String> {
    let mut args = SearchArgs {
        count: 10,
        ..Default::default()
    };
    let mut i = start;
    let arg = |i: usize, what: &str| -> Result<&str, String> {
        cmd.get(i).map(|a| text(a)).ok_or_else(|| {
            format!("Bad arguments for {what}: expected an argument, but none provided")
        })
    };
    let number = |i: usize, what: &str| -> Result<usize, String> {
        arg(i, what)?
            .parse::<usize>()
            .map_err(|_| format!("Bad arguments for {what}: expected a non-negative integer"))
    };
    while i < cmd.len() {
        let word = text(cmd[i]).to_ascii_uppercase();
        match word.as_str() {
            "NOCONTENT" => {
                args.nocontent = true;
                i += 1;
            }
            "WITHSCORES" => {
                args.withscores = true;
                i += 1;
            }
            "WITHPAYLOADS" => {
                args.withpayloads = true;
                i += 1;
            }
            "WITHSORTKEYS" => {
                args.withsortkeys = true;
                i += 1;
            }
            // The query's words are looked for as they are, not also as
            // their stems.
            "VERBATIM" => {
                args.query.verbatim = true;
                i += 1;
            }
            // How phrases are held together: not applied here.
            "NOSTOPWORDS" | "INORDER" => i += 1,
            "TIMEOUT" => {
                let raw = arg(i + 1, "TIMEOUT")?;
                args.timeout_ms = Some(raw.parse::<u64>().map_err(|_| {
                    "Bad arguments for TIMEOUT: expected a non-negative integer".to_string()
                })?);
                i += 2;
            }
            "LANGUAGE" => {
                let name = arg(i + 1, "LANGUAGE")?;
                args.query.language = Some(
                    crate::vector::stem::Language::parse(name)
                        .ok_or_else(|| "No such language".to_string())?,
                );
                i += 2;
            }
            "SLOP" | "EXPANDER" | "PAYLOAD" => {
                arg(i + 1, &word)?;
                i += 2;
            }
            "SCORER" => {
                let name = arg(i + 1, "SCORER")?;
                args.scorer = Some(
                    crate::vector::score::Scorer::parse(name)
                        .ok_or_else(|| format!("No such scorer {name}"))?,
                );
                i += 2;
            }
            "DIALECT" => {
                let dialect = number(i + 1, "DIALECT")?;
                if !(1..=4).contains(&dialect) {
                    return Err("DIALECT requires a non negative integer >=1 and <= 4".to_string());
                }
                args.query.dialect = dialect as u8;
                i += 2;
            }
            "PARAMS" => {
                let n = number(i + 1, "PARAMS")?;
                if n % 2 != 0 {
                    return Err("Parameters must be specified in PARAM VALUE pairs".into());
                }
                if n > cmd.len().saturating_sub(i + 2) {
                    return Err("Bad arguments for PARAMS: not enough values".into());
                }
                for pair in cmd[i + 2..i + 2 + n].chunks(2) {
                    args.params
                        .insert(text(pair[0]).to_string(), pair[1].to_vec());
                }
                i += 2 + n;
            }
            "LIMIT" => {
                args.offset = number(i + 1, "LIMIT")?;
                args.count = number(i + 2, "LIMIT")?;
                let most =
                    crate::commands::search_tools::config_number("MAXSEARCHRESULTS", 1_000_000)
                        as usize;
                if args.count > most {
                    return Err(format!("LIMIT exceeds maximum of {most}"));
                }
                i += 3;
            }
            "SORTBY" => {
                let field = arg(i + 1, "SORTBY")?.to_string();
                i += 2;
                let mut ascending = true;
                if let Some(direction) = cmd.get(i) {
                    if is(direction, "ASC") {
                        i += 1;
                    } else if is(direction, "DESC") {
                        ascending = false;
                        i += 1;
                    }
                }
                args.sortby = Some((field.trim_start_matches('@').to_string(), ascending));
            }
            "RETURN" => {
                let n = number(i + 1, "RETURN")?;
                if n > cmd.len().saturating_sub(i + 2) {
                    return Err("Bad arguments for RETURN: not enough fields".into());
                }
                let words = &cmd[i + 2..i + 2 + n];
                let mut returns = Vec::new();
                let mut w = 0usize;
                while w < words.len() {
                    let source = text(words[w]).trim_start_matches('@').to_string();
                    w += 1;
                    let mut name = source.clone();
                    if words.get(w).is_some_and(|a| is(a, "AS")) {
                        name = words
                            .get(w + 1)
                            .map(|a| text(a).to_string())
                            .ok_or_else(|| {
                                "Bad arguments for RETURN: AS needs a name".to_string()
                            })?;
                        w += 2;
                    }
                    returns.push((source, name));
                }
                args.returns = Some(returns);
                i += 2 + n;
            }
            "FILTER" => {
                args.numeric_filters.push((
                    arg(i + 1, "FILTER")?.to_string(),
                    arg(i + 2, "FILTER")?.to_string(),
                    arg(i + 3, "FILTER")?.to_string(),
                ));
                i += 4;
            }
            "INKEYS" => {
                let n = number(i + 1, "INKEYS")?;
                if n > cmd.len().saturating_sub(i + 2) {
                    return Err("Bad arguments for INKEYS: not enough keys".into());
                }
                // Named as documents are (`key_bytes::text_of`), so a key
                // that is not plain UTF-8 still finds its document.
                args.inkeys = Some(
                    cmd[i + 2..i + 2 + n]
                        .iter()
                        .map(|a| crate::key_bytes::text_of(a).into_owned())
                        .collect(),
                );
                i += 2 + n;
            }
            "INFIELDS" => {
                let n = number(i + 1, "INFIELDS")?;
                if n > cmd.len().saturating_sub(i + 2) {
                    return Err("Bad arguments for INFIELDS: not enough fields".into());
                }
                // As in Redis: the last `INFIELDS` given is the one that
                // counts, and `INFIELDS 0` leaves every field.
                args.infields = (n > 0).then(|| {
                    cmd[i + 2..i + 2 + n]
                        .iter()
                        .map(|a| text(a).to_string())
                        .collect()
                });
                i += 2 + n;
            }
            "HIGHLIGHT" => {
                i += 1;
                let mut fields = Vec::new();
                let (mut open, mut close) = ("<b>".to_string(), "</b>".to_string());
                loop {
                    if cmd.get(i).is_some_and(|a| is(a, "FIELDS")) {
                        let n = number(i + 1, "HIGHLIGHT FIELDS")?;
                        if n > cmd.len().saturating_sub(i + 2) {
                            return Err("Bad arguments for HIGHLIGHT: not enough fields".into());
                        }
                        fields = cmd[i + 2..i + 2 + n]
                            .iter()
                            .map(|a| text(a).to_string())
                            .collect();
                        i += 2 + n;
                    } else if cmd.get(i).is_some_and(|a| is(a, "TAGS")) {
                        open = arg(i + 1, "HIGHLIGHT TAGS")?.to_string();
                        close = arg(i + 2, "HIGHLIGHT TAGS")?.to_string();
                        i += 3;
                    } else {
                        break;
                    }
                }
                args.highlight = Some((fields, open, close));
            }
            "SUMMARIZE" => {
                // Fields are returned whole. The options are read so that
                // what follows them is.
                i += 1;
                loop {
                    if cmd.get(i).is_some_and(|a| is(a, "FIELDS")) {
                        // No more fields than there are arguments left.
                        let n = number(i + 1, "SUMMARIZE FIELDS")?;
                        if n > cmd.len().saturating_sub(i + 2) {
                            return Err("Bad arguments for SUMMARIZE".into());
                        }
                        i += 2 + n;
                    } else if cmd
                        .get(i)
                        .is_some_and(|a| is(a, "FRAGS") || is(a, "LEN") || is(a, "SEPARATOR"))
                    {
                        arg(i + 1, "SUMMARIZE")?;
                        i += 2;
                    } else {
                        break;
                    }
                }
            }
            // These would change which documents match, and are not
            // implemented. Ignoring them would return the wrong documents.
            "GEOFILTER" => {
                if cmd.len() < i + 6 {
                    return Err("GEOFILTER requires 5 arguments".into());
                }
                let field = arg(i + 1, "GEOFILTER")?.to_string();
                let number = |at: usize, what: &str| -> Result<f64, String> {
                    arg(at, "GEOFILTER")?.parse::<f64>().map_err(|_| {
                        format!("Bad arguments for GEOFILTER {what}: expected a number")
                    })
                };
                let (lon, lat) = (number(i + 2, "<lon>")?, number(i + 3, "<lat>")?);
                let radius = number(i + 4, "<radius>")?;
                // As Redis 8.10 reads it: an infinite radius is no number.
                if !radius.is_finite() {
                    return Err("Bad arguments for GEOFILTER <radius>: expected a number".into());
                }
                let unit = cmd.get(i + 5).map(|a| text(a)).unwrap_or_default();
                let radius_m = crate::geohash::to_meters(radius, unit)
                    .ok_or_else(|| format!("Unknown distance unit {unit}"))?;
                if radius <= 0.0 {
                    return Err("Invalid GeoFilter radius".into());
                }
                let centre = if lon.is_nan() || lat.is_nan() {
                    None
                } else {
                    Some(filter::geo_lon_lat(lon, lat)?)
                };
                args.geo_filters.push(GeoFilterArg {
                    field,
                    centre,
                    radius_m,
                    unit: unit.to_ascii_lowercase(),
                });
                i += 6;
            }
            "EXPLAINSCORE" => {
                return Err(format!("{word} is not supported"));
            }
            _ => {
                return Err(format!(
                    "Unknown argument `{}` at position {i} for <main>",
                    text(cmd[i])
                ));
            }
        }
    }
    Ok(args)
}

// ── FT.SEARCH ─────────────────────────────────────────────────────────────────

/// One row of a result page, before it is written out.
struct Hit {
    key: String,
    score: f64,
    /// Values that come from the query, not the document: the distance,
    /// under the name the query gave it.
    extras: Vec<(String, String)>,
    sort_key: Option<SortKey>,
}

#[derive(Clone)]
enum SortKey {
    Number(f64),
    Text(String),
}

/// A float as Redis prints one: the shortest text that reads back the same.
/// What SORTBY orders a document by: its field `source`, a number if the
/// field is NUMERIC, folded to lower case unless the field is UNF.
fn sort_key_of(fields: &Fields, source: &str, numeric: bool, unf: bool) -> Option<SortKey> {
    let raw = crate::key_bytes::text_of(fields.get_bytes(source)?);
    if numeric {
        raw.trim().parse::<f64>().ok().map(SortKey::Number)
    } else if unf {
        Some(SortKey::Text(raw.to_string()))
    } else {
        Some(SortKey::Text(raw.to_lowercase()))
    }
}

pub(crate) fn number_text(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

pub(crate) fn score_text(value: f64) -> String {
    const INTEGER_BOUND: f64 = (i64::MAX / 2) as f64;
    if value.is_nan() {
        "nan".to_string()
    } else if value == 0.0 && value.is_sign_negative() {
        "-0".to_string()
    } else if !value.is_finite() {
        value.to_string()
    } else if value == value.trunc() && value.abs() <= INTEGER_BOUND {
        format!("{}", value as i64)
    } else {
        let scientific = format!("{value:e}");
        let Some((coefficient, exponent)) = scientific.split_once('e') else {
            return number_text(value);
        };
        let Ok(exponent) = exponent.parse::<i32>() else {
            return number_text(value);
        };
        let digits = coefficient.bytes().filter(u8::is_ascii_digit).count() as i32;
        let k = exponent - (digits - 1);
        let scientific = if k >= 0 {
            exponent >= digits + 7
        } else {
            k <= -7 && exponent.abs() >= 4
        };
        if scientific && exponent != 0 {
            let sign = if exponent >= 0 { "+" } else { "" };
            format!("{coefficient}e{sign}{exponent}")
        } else {
            number_text(value)
        }
    }
}

/// A yielded distance as Redis writes it, and `FT.AGGREGATE`: the double it
/// is, with 12 significant digits, which tell any two `f32`s apart.
pub(crate) fn distance_text(distance: f32) -> String {
    crate::commands::aggregate_pipeline::redis_number_text(f64::from(distance))
}

/// Distances as a hit shows them, by name.
fn shown_distances(yields: Vec<(String, f32)>) -> impl Iterator<Item = (String, String)> {
    yields
        .into_iter()
        .map(|(name, distance)| (name, distance_text(distance)))
}

/// `text`, with each word that is one of `terms` wrapped in the two tags.
fn highlight(
    value: &str,
    terms: &AHashSet<String>,
    open: &str,
    close: &str,
    language: crate::vector::stem::Language,
) -> String {
    use crate::vector::stem;
    let mut out = String::with_capacity(value.len() + 16);
    let mut word = String::new();
    // A word is marked if the query found it by its stem, too.
    let stems = terms.iter().any(|t| stem::is_stem(t));
    let found = |t: &str| {
        terms.contains(t)
            || (stems
                && stem::index_stem(language, t)
                    .is_some_and(|s| terms.contains(&format!("{}{s}", stem::STEM_PREFIX))))
    };
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let token = crate::vector::tokenize_for_vocab(word).next();
        if token.is_some_and(|t| found(&t)) {
            out.push_str(open);
            out.push_str(word);
            out.push_str(close);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        // An escaped character belongs to the word, as the tokenizer has it,
        // and the whole word is wrapped: `<b>users\.u_1</b>`. Redis 8.10
        // wraps `<b>users\</b>.u_1`, which cuts the word; KiviDB differs on
        // purpose here.
        if c == '\\' {
            word.push(c);
            if let Some(escaped) = chars.next() {
                word.push(escaped);
            }
        } else if crate::vector::is_token_separator(c) {
            flush(&mut word, &mut out);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

pub(crate) fn ft_search(ctx: &mut Ctx) -> Option<Vec<u8>> {
    Some(match search(ctx) {
        Ok(reply) => reply,
        Err(e) => crate::cluster::search::refused(&e),
    })
}

fn search(ctx: &mut Ctx) -> Result<Vec<u8>, String> {
    let cmd = &ctx.cmd;
    if cmd.len() < 3 {
        return Err("ERR wrong number of arguments for 'FT.SEARCH' command".into());
    }
    let index_name = text(cmd[1]);
    let query_text =
        std::str::from_utf8(cmd[2]).map_err(|_| "The query must be valid UTF-8".to_string())?;
    let args = parse_search_args(cmd, 3)?;
    let deadline = search_deadline(args.timeout_ms);
    // One moment for the whole query to judge field deadlines by.
    let clock = crate::types::QueryClock::new();
    let now = &clock;

    let def = ctx
        .index_store
        .read()
        .get(index_name)
        .cloned()
        .ok_or_else(|| no_such_index(index_name))?;
    let mut options = args.query;
    options.dialect = crate::commands::search_tools::dialect_or_default(options.dialect);
    // A GEOSHAPE clause measures the index's shapes as the query is read:
    // by `TIMEOUT`, and not on a coordinator, which only hands it on.
    options.deadline = deadline;
    options.skip_shapes = !(SHARD.with(|s| s.get()) || crate::cluster::search::is_forwarded(ctx))
        && crate::cluster::search::coordinates(ctx);
    // Redis orders by a GEO field's geohash; not done here yet (#1004).
    if let Some((name, _)) = &args.sortby
        && def
            .field_by_attribute(name)
            .is_some_and(|f| matches!(f.field_type, FieldType::Geo))
    {
        return Err(format!("SORTBY on GEO field `{name}` is not supported"));
    }
    let mut query = filter::parse_query_with(query_text, &args.params, &def, options)?;
    // Ordered by distance rather than relevance. Judged by the query as it
    // is written: a text clause `INFIELDS` leaves no field to look in still
    // orders by relevance, as in Redis 8.10.
    let by_distance =
        query.knn.is_some() || (query.filter.vector_range().is_some() && !query.filter.has_text());
    if let Some(names) = &args.infields {
        query.filter = query
            .filter
            .in_fields(&filter::text_fields_named(&def, names));
    }
    // Asked by a coordinator, or answering this node's part for one.
    let shard = SHARD.with(|s| s.get()) || crate::cluster::search::is_forwarded(ctx);
    if !shard && crate::cluster::search::coordinates(ctx) {
        let owned: Vec<Vec<u8>> = ctx.cmd.iter().map(|a| a.to_vec()).collect();
        let nearest = query.knn.as_ref().map(|knn| knn.k);
        return coordinate(ctx, owned, &args, by_distance, nearest, deadline);
    }
    let mut filter = query.filter;
    for (name, lo, hi) in &args.numeric_filters {
        let field = def
            .field_by_attribute(name)
            .filter(|f| matches!(f.field_type, FieldType::Numeric))
            .ok_or_else(|| format!("FILTER: `{name}` is not a NUMERIC field of the index"))?;
        let bound = |raw: &str| -> Result<(f64, bool), String> {
            let (raw, exclusive) = match raw.strip_prefix('(') {
                Some(rest) => (rest, true),
                None => (raw, false),
            };
            let value = match raw.to_ascii_lowercase().as_str() {
                "-inf" => f64::NEG_INFINITY,
                "inf" | "+inf" => f64::INFINITY,
                other => other
                    .parse::<f64>()
                    .map_err(|_| format!("FILTER: `{raw}` is not a number"))?,
            };
            Ok((value, exclusive))
        };
        let (lo, lo_exclusive) = bound(lo)?;
        let (hi, hi_exclusive) = bound(hi)?;
        let clause = Filter::Numeric {
            field: field.name.clone(),
            lo,
            lo_exclusive,
            hi,
            hi_exclusive,
        };
        filter = match filter {
            Filter::MatchAll => clause,
            other => Filter::And(Box::new(other), Box::new(clause)),
        };
    }
    // Each `GEOFILTER` narrows the query further; on a field that is not
    // GEO, or with a NaN centre, nothing is near (as in Redis, not an error).
    for GeoFilterArg {
        field: name,
        centre,
        radius_m,
        unit,
    } in &args.geo_filters
    {
        let field = def
            .field_by_attribute(name)
            .filter(|f| matches!(f.field_type, FieldType::Geo));
        let clause = match (field, centre) {
            (Some(field), Some((lon, lat))) => Filter::Geo {
                field: field.name.clone(),
                lon: *lon,
                lat: *lat,
                radius_m: *radius_m,
                json: matches!(def.on, crate::vector::IndexOn::Json),
                unit: unit.clone(),
            },
            _ => Filter::MatchNone,
        };
        filter = match filter {
            Filter::MatchAll => clause,
            other => Filter::And(Box::new(other), Box::new(clause)),
        };
    }

    let db = &ctx.store[*ctx.selected_db];
    let mut terms = AHashSet::new();
    query_terms(&filter, &mut terms);

    // ── The page, from postings, where they know it ─────────────────────────
    let posted = match &query.knn {
        Some(_) => None,
        None => page_from_postings(ctx, &def, &filter, &args, deadline, now),
    };

    // ── Otherwise every match, in the query's own order ─────────────────────
    let mut timed_out = false;
    let mut hits: Vec<Hit> = match &query.knn {
        _ if posted.is_some() => Vec::new(),
        Some(knn) => {
            let field = def
                .fields
                .iter()
                .find(|f| f.name == knn.field)
                .ok_or_else(|| "The vector field is gone from the index".to_string())?;
            let FieldType::Vector { metric, .. } = &field.field_type else {
                return Err("The vector field is gone from the index".into());
            };
            let live = def
                .indexes
                .get(&knn.field)
                .ok_or_else(|| "The vector field has no index".to_string())?;
            let nearest = if matches!(filter, Filter::MatchAll) && args.inkeys.is_none() {
                // The nearest `k` documents whose vector field the query
                // sees. A document leaves its indexes once its shard is let
                // go of, so one just deleted or written over can still be
                // among the nearest; it is left out as one past its
                // deadline is, and more are asked for in its place.
                let (nearest, cut) = crate::commands::vector::nearest_shown(
                    db,
                    &def.on,
                    &knn.field,
                    knn.k,
                    now,
                    deadline,
                    live,
                    &knn.vector,
                    metric,
                    |k| match live {
                        LiveIndex::Flat(index) => {
                            crate::vector::knn_flat(index, &knn.vector, k, metric)
                        }
                        LiveIndex::Hnsw(graph) => {
                            let ef = knn.ef_runtime.unwrap_or(match &field.field_type {
                                FieldType::Vector {
                                    algo: VectorAlgo::Hnsw { ef_runtime, .. },
                                    ..
                                } => *ef_runtime,
                                _ => k.saturating_mul(2),
                            });
                            crate::vector::knn_hnsw(graph, &knn.vector, k, ef, metric)
                        }
                    },
                );
                timed_out = cut;
                nearest
            } else if let Some((nearest, cut)) = crate::commands::vector::knn_planned(
                ctx,
                &def,
                &filter,
                args.inkeys.as_ref(),
                knn,
                field,
                deadline,
                now,
            ) {
                // The documents the filter matches, from postings: see
                // `knn_planned`.
                timed_out = cut;
                nearest
            } else {
                // The filter first, then the nearest among what it left:
                // exact, whatever the index type. Each document the filter
                // accepts is measured as it is found.
                let mut scorer =
                    crate::commands::vector::FilteredKnn::new(live, &knn.vector, knn.k, metric);
                timed_out = filter_each(
                    ctx,
                    &def,
                    &filter,
                    args.inkeys.as_ref(),
                    deadline,
                    now,
                    // Measured only if the query sees the vector field: a
                    // hash's past its deadline is left out of `fields`.
                    |key, fields, json| {
                        if json.is_some() || fields.get(knn.field.as_str()).is_some() {
                            scorer.offer(key);
                        }
                    },
                );
                scorer.nearest()
            };
            let mut nearest = nearest;
            // As near, in the order they were written.
            level_in_written_order(
                &def,
                &mut nearest,
                |found| &found.key,
                |a, b| a.score.to_bits() == b.score.to_bits(),
                false,
            );
            // The distances the filter's own clauses yield, after it.
            let yields = !filter.yield_names().is_empty();
            nearest
                .into_iter()
                .map(|found| {
                    let mut extras = vec![(knn.alias.clone(), distance_text(found.score))];
                    if yields {
                        let more = with_doc(db, &def, &found.key, now, |fields, _| {
                            filter::yielded(&filter, fields)
                        });
                        extras.extend(shown_distances(more.unwrap_or_default()));
                    }
                    Hit {
                        key: found.key,
                        score: f64::from(found.score),
                        extras,
                        sort_key: None,
                    }
                })
                .collect()
        }
        None => {
            // `by_distance` as judged before `INFIELDS` narrowed the query.
            let scorer = args
                .scorer
                .unwrap_or_else(crate::vector::score::Scorer::default_scorer);
            let found = filter_search_scored(
                ctx,
                &def,
                &filter,
                args.inkeys.as_ref(),
                deadline,
                now,
                scorer,
            );
            timed_out = found.timed_out;
            let mut matches = found.matches;
            // A sort cannot stop part-way. Past the deadline it is left
            // out, and what was found comes back in the order it was found.
            if no_time_for(deadline, matches.len()) {
                timed_out = true;
            } else if by_distance {
                // Nearest first; as near, in the order they were written.
                let distance = |m: &Match| m.distance.unwrap_or(f32::MAX);
                matches.sort_by(|a, b| {
                    distance(a)
                        .total_cmp(&distance(b))
                        .then_with(|| a.key.cmp(&b.key))
                });
                level_in_written_order(
                    &def,
                    &mut matches,
                    |m| &m.key,
                    |a, b| distance(a).to_bits() == distance(b).to_bits(),
                    false,
                );
            } else {
                // Most relevant first; as relevant, in the order they were
                // written.
                matches.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.key.cmp(&b.key)));
                level_in_written_order(
                    &def,
                    &mut matches,
                    |m| &m.key,
                    |a, b| a.score.to_bits() == b.score.to_bits(),
                    false,
                );
            }
            matches
                .into_iter()
                .map(|found| Hit {
                    // For a coordinator, what this node's order is by.
                    score: match found.distance {
                        Some(distance) if shard && by_distance => f64::from(distance),
                        _ => found.score,
                    },
                    extras: shown_distances(found.yields).collect(),
                    key: found.key,
                    sort_key: None,
                })
                .collect()
        }
    };
    // In a cluster, only the keys of the slots this node serves: a key part
    // of the way through a migration is not counted twice.
    if ctx.cluster.enabled {
        hits.retain(|hit| {
            crate::cluster::search::serves(ctx.cluster, &*crate::key_bytes::bytes_of(&hit.key))
        });
    }
    let scores_matter = shard
        .then(|| crate::cluster::search::scores_matter(&ctx.cmd))
        .flatten()
        .unwrap_or_else(|| args.withscores || (args.sortby.is_none() && args.count > 0));
    if scores_matter {
        hits.retain(|hit| hit.score != f64::NEG_INFINITY);
    }

    // ── SORTBY ───────────────────────────────────────────────────────────────
    if let Some((name, ascending)) = args.sortby.as_ref().filter(|_| posted.is_none()) {
        let schema_field = def.field_by_attribute(name);
        let numeric = schema_field.is_some_and(|f| matches!(f.field_type, FieldType::Numeric));
        let unf = schema_field.is_some_and(|f| f.options.unf);
        let source = schema_field.map_or(name.as_str(), |f| f.name.as_str());
        // A document read for each hit: as long as the scan, so the deadline
        // is kept here too. Cut short, the hits are not sorted.
        let mut seen = 0u32;
        let mut keyed = true;
        for hit in &mut hits {
            if deadline_due(deadline, &mut seen) {
                timed_out = true;
                keyed = false;
                break;
            }
            // A value the query produced (the distance) or one the document
            // holds.
            hit.sort_key = match hit.extras.iter().find(|(alias, _)| alias == name) {
                Some((_, value)) => value.parse::<f64>().ok().map(SortKey::Number),
                None => with_doc(db, &def, &hit.key, now, |fields, _| {
                    sort_key_of(fields, source, numeric, unf)
                })
                .flatten(),
            };
        }
        if keyed && no_time_for(deadline, hits.len()) {
            timed_out = true;
            keyed = false;
        }
        if keyed {
            hits.sort_by(|a, b| {
                use std::cmp::Ordering;
                let order = match (&a.sort_key, &b.sort_key) {
                    (Some(SortKey::Number(x)), Some(SortKey::Number(y))) => x.total_cmp(y),
                    (Some(SortKey::Text(x)), Some(SortKey::Text(y))) => x.cmp(y),
                    (Some(SortKey::Number(_)), Some(SortKey::Text(_))) => Ordering::Less,
                    (Some(SortKey::Text(_)), Some(SortKey::Number(_))) => Ordering::Greater,
                    // A document without the value comes last, either way round.
                    (Some(_), None) => return Ordering::Less,
                    (None, Some(_)) => return Ordering::Greater,
                    (None, None) => Ordering::Equal,
                };
                let order = if *ascending { order } else { order.reverse() };
                order.then_with(|| a.key.cmp(&b.key))
            });
            // Level values (and those without one), in the order the
            // documents were written, or its reverse.
            level_in_written_order(
                &def,
                &mut hits,
                |hit| &hit.key,
                |a, b| match (&a.sort_key, &b.sort_key) {
                    (Some(SortKey::Number(x)), Some(SortKey::Number(y))) => x.total_cmp(y).is_eq(),
                    (Some(SortKey::Text(x)), Some(SortKey::Text(y))) => x == y,
                    (None, None) => true,
                    _ => false,
                },
                !*ascending,
            );
        }
    }
    // ── The page ─────────────────────────────────────────────────────────────
    let (page, total) = match posted {
        Some(posted) => {
            timed_out = posted.timed_out;
            (posted.page, posted.total)
        }
        None => {
            let total = hits.len();
            let page: Vec<Hit> = hits
                .into_iter()
                .skip(args.offset)
                .take(args.count)
                .collect();
            (page, total)
        }
    };
    // A shard answers with what it found and whether it timed out; the
    // coordinator applies `ON_TIMEOUT`.
    if timed_out && !shard && on_timeout_fails() {
        return Err("Timeout limit was reached".into());
    }
    let nocontent = args.nocontent || args.returns.as_ref().is_some_and(|r| r.is_empty());

    // The fields of one hit, as (name, value).
    let fields_of = |hit: &Hit| -> Vec<(Vec<u8>, Vec<u8>)> {
        let shown = |source: &str, value: &[u8]| -> Vec<u8> {
            let Some((only, open, close)) = &args.highlight else {
                return value.to_vec();
            };
            let field = def.fields.iter().find(|f| f.name == source);
            let wanted = field.is_some_and(|f| matches!(f.field_type, FieldType::Text))
                && (only.is_empty()
                    || only
                        .iter()
                        .any(|name| field.is_some_and(|f| f.attribute() == name)));
            match std::str::from_utf8(value) {
                Ok(value) if wanted => {
                    highlight(value, &terms, open, close, def.language.language).into_bytes()
                }
                _ => value.to_vec(),
            }
        };
        let extras = || -> Vec<(Vec<u8>, Vec<u8>)> {
            hit.extras
                .iter()
                .map(|(alias, value)| (alias.clone().into_bytes(), value.clone().into_bytes()))
                .collect()
        };
        with_doc(db, &def, &hit.key, now, |fields, json| {
            match (&args.returns, json) {
                (Some(returns), _) => returns
                    .iter()
                    .filter_map(|(source, name)| {
                        // A distance goes before a field shown under its
                        // name (`RETURN 3 t AS d`), as in Redis.
                        if let Some((_, value)) = hit
                            .extras
                            .iter()
                            .find(|(alias, _)| alias == source || alias == name)
                        {
                            return Some((name.clone().into_bytes(), value.clone().into_bytes()));
                        }
                        // By the name the schema gives it, or as the document
                        // has it: a hash field's name, a JSON path.
                        let stored = def
                            .field_by_attribute(source)
                            .map_or(source.as_str(), |f| f.name.as_str());
                        match json {
                            // From the document, not from what the index reads
                            // of it: a vector comes back as the array it is.
                            Some(doc) => crate::vector::json_return_value(
                                doc,
                                stored,
                                args.query.dialect,
                                def.fields
                                    .iter()
                                    .any(|f| f.options.sortable && f.name == stored),
                            )
                            .map(|value| (name.clone().into_bytes(), shown(stored, &value))),
                            None => fields
                                .get_bytes(stored)
                                .map(|value| (name.clone().into_bytes(), shown(stored, value))),
                        }
                    })
                    .collect(),
                // A JSON document is returned whole, under `$`.
                (None, Some(doc)) => {
                    let mut out = extras();
                    let whole = crate::vector::json_whole(doc, args.query.dialect);
                    out.push((b"$".to_vec(), whole));
                    out
                }
                (None, None) => {
                    let mut out = extras();
                    let mut stored: Vec<(&[u8], crate::hash_fields::Value<'_>)> =
                        fields.iter().collect();
                    stored.sort_by(|a, b| a.0.cmp(b.0));
                    for (name, value) in stored {
                        if !hit.extras.iter().any(|(alias, _)| alias.as_bytes() == name) {
                            // Highlighted by the schema's name, which is text.
                            let value = match std::str::from_utf8(name) {
                                Ok(text) => shown(text, &value),
                                Err(_) => value.to_vec(),
                            };
                            out.push((name.to_vec(), value));
                        }
                    }
                    out
                }
            }
        })
        .unwrap_or_default()
    };
    let page: Vec<PageHit> = page
        .iter()
        .map(|hit| PageHit {
            key: hit.key.clone(),
            score: hit.score,
            sort_key: hit.sort_key.clone(),
            fields: if nocontent {
                Vec::new()
            } else {
                fields_of(hit)
            },
        })
        .collect();
    let page = encode_page(
        search_shape(ctx).0,
        &page,
        total,
        &args,
        nocontent,
        timed_out,
    );
    // A coordinator that asks for it is told whether this part timed out;
    // one from before there was a timeout gets the page as it expects it.
    if shard && crate::cluster::search::wants_timeout_flag(&ctx.cmd) {
        Ok(crate::cluster::search::encode_search(page, timed_out))
    } else {
        Ok(page)
    }
}

/// A hit of the page, with what is shown of it.
struct PageHit {
    key: String,
    score: f64,
    sort_key: Option<SortKey>,
    /// Names as bytes: a hash's field names are any bytes.
    fields: Vec<(Vec<u8>, Vec<u8>)>,
}

fn resp3_score(value: f64) -> Vec<u8> {
    let text = score_text(value);
    let mut out = Vec::with_capacity(text.len() + 3);
    out.push(b',');
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(b"\r\n");
    out
}

/// The reply to FT.SEARCH for `page`, of `total` matches.
fn encode_page(
    resp: u8,
    page: &[PageHit],
    total: usize,
    args: &SearchArgs,
    nocontent: bool,
    timed_out: bool,
) -> Vec<u8> {
    let sort_key_reply = |hit: &PageHit| match &hit.sort_key {
        Some(SortKey::Number(n)) => resp_bulk_str(&format!("#{}", number_text(*n))),
        Some(SortKey::Text(t)) => resp_bulk_str(&format!("${t}")),
        None => resp_null_for(resp),
    };

    if resp == 3 {
        // RESP3: a map, with one map per result.
        let results: Vec<Vec<u8>> = page
            .iter()
            .map(|hit| {
                let mut entry = vec![
                    resp_simple("id"),
                    resp_bulk(&crate::key_bytes::bytes_of(&hit.key)),
                ];
                if args.withscores {
                    entry.push(resp_simple("score"));
                    entry.push(resp3_score(hit.score));
                }
                if args.withpayloads {
                    entry.push(resp_simple("payload"));
                    entry.push(resp_null_for(3));
                }
                if args.withsortkeys {
                    entry.push(resp_simple("sortkey"));
                    entry.push(sort_key_reply(hit));
                }
                if !nocontent {
                    entry.push(resp_simple("extra_attributes"));
                    entry.push(resp_map_for(
                        3,
                        hit.fields
                            .iter()
                            .flat_map(|(name, value)| [resp_bulk(name), resp_bulk(value)])
                            .collect(),
                    ));
                }
                entry.push(resp_simple("values"));
                entry.push(resp_array(vec![]));
                resp_map_for(3, entry)
            })
            .collect();
        return resp_map_for(
            3,
            vec![
                resp_simple("attributes"),
                resp_array(vec![]),
                resp_simple("format"),
                resp_simple("STRING"),
                resp_simple("results"),
                resp_array(results),
                resp_simple("total_results"),
                resp_integer(total as i64),
                resp_simple("warning"),
                resp_array(if timed_out {
                    vec![resp_simple("Timeout limit was reached")]
                } else {
                    vec![]
                }),
            ],
        );
    }

    // Written into one buffer as it goes, its size guessed from the page,
    // with no buffer for each field's name and value nor for each
    // document's array.
    let per_hit = 1
        + usize::from(args.withscores)
        + usize::from(args.withpayloads)
        + usize::from(args.withsortkeys)
        + usize::from(!nocontent);
    let size: usize = page
        .iter()
        .map(|hit| {
            hit.key.len()
                + 48
                + hit
                    .fields
                    .iter()
                    .map(|(name, value)| name.len() + value.len() + 32)
                    .sum::<usize>()
        })
        .sum();
    let mut out = Vec::with_capacity(size + 32);
    push_header(&mut out, b'*', 1 + page.len() * per_hit);
    out.extend_from_slice(&resp_integer(total as i64));
    let bulk = |out: &mut Vec<u8>, data: &[u8]| {
        push_header(out, b'$', data.len());
        out.extend_from_slice(data);
        out.extend_from_slice(b"\r\n");
    };
    for hit in page {
        bulk(&mut out, &crate::key_bytes::bytes_of(&hit.key));
        if args.withscores {
            out.extend_from_slice(&resp_bulk_str(&score_text(hit.score)));
        }
        if args.withpayloads {
            out.extend_from_slice(&resp_null_bulk());
        }
        if args.withsortkeys {
            out.extend_from_slice(&sort_key_reply(hit));
        }
        if !nocontent {
            push_header(&mut out, b'*', hit.fields.len() * 2);
            for (name, value) in &hit.fields {
                bulk(&mut out, name);
                bulk(&mut out, value);
            }
        }
    }
    out
}

thread_local! {
    /// Set while a coordinator runs its own part of a search.
    static SHARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set while `FT.PROFILE` runs the query it profiles for a connection that
    /// gets the Redis shape, so that the reply inside the profile is Redis's
    /// too. A connection that takes valkey-search's shape does not set it: its
    /// profile is the array valkey-glide converts, with the search's reply in
    /// that shape.
    static PROFILING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Holds `PROFILING` for as long as it lives, however the search ends.
pub(crate) struct Profiling;

impl Profiling {
    pub(crate) fn start() -> Self {
        PROFILING.with(|p| p.set(true));
        Profiling
    }
}

impl Drop for Profiling {
    fn drop(&mut self) {
        PROFILING.with(|p| p.set(false));
    }
}

/// The protocol a reply is written in: a script's own (`redis.setresp`)
/// inside one, the client's otherwise. A shard's part is always RESP2,
/// whatever the script says: the coordinator parses it as such.
#[inline]
pub(crate) fn search_resp(ctx: &Ctx) -> u8 {
    if SHARD.with(|s| s.get()) {
        2
    } else {
        crate::commands::handler::effective_resp_for_reply(ctx)
    }
}

// ── `search-resp3-reply` ─────────────────────────────────────────────────────
//
// Over RESP3 the search commands answer as Redis 8 does: a map. valkey-search
// answers a RESP3 connection with the arrays it answers RESP2 with, and its
// clients (valkey-glide) read nothing else. `auto`, the default, gives a
// connection that named itself a GLIDE client (`CLIENT SETINFO LIB-NAME`) the
// valkey-search shape and every other the Redis one; `redis` and `valkey`
// give every connection that one. RESP2 is the same in each.

const RESP3_AUTO: u8 = 0;
const RESP3_REDIS: u8 = 1;
const RESP3_VALKEY: u8 = 2;

static RESP3_REPLY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(RESP3_AUTO);

/// `search-resp3-reply`: `auto`, `redis` or `valkey`. False for any other.
pub(crate) fn set_resp3_reply(value: &str) -> bool {
    let mode = match value.to_ascii_lowercase().as_str() {
        "auto" => RESP3_AUTO,
        "redis" => RESP3_REDIS,
        "valkey" => RESP3_VALKEY,
        _ => return false,
    };
    RESP3_REPLY.store(mode, std::sync::atomic::Ordering::Relaxed);
    true
}

/// The value of `search-resp3-reply`.
pub(crate) fn resp3_reply() -> &'static str {
    match RESP3_REPLY.load(std::sync::atomic::Ordering::Relaxed) {
        RESP3_REDIS => "redis",
        RESP3_VALKEY => "valkey",
        _ => "auto",
    }
}

/// Whether this reply takes valkey-search's shape: the connection speaks
/// RESP3, outside a script (which has its own protocol) and not as a shard
/// answering its coordinator, and the setting, or the client, asks for it.
/// The one place the decision is made; a RESP2 connection stops at the first
/// test.
#[inline]
pub(crate) fn valkey_shape(ctx: &Ctx) -> bool {
    if ctx.resp & crate::commands::ctx::RESP_VERSION != 3
        || SHARD.with(|s| s.get())
        || PROFILING.with(|p| p.get())
    {
        return false;
    }
    #[cfg(feature = "lua")]
    if crate::commands::lua::script_eval_script_resp().is_some() {
        return false;
    }
    match RESP3_REPLY.load(std::sync::atomic::Ordering::Relaxed) {
        RESP3_REDIS => false,
        RESP3_VALKEY => true,
        _ => ctx.client_registry.get_glide(ctx.client_id),
    }
}

/// The protocol a search reply is written in, and whether it takes
/// valkey-search's details on top of RESP2's layout (a name is a simple
/// string).
#[inline]
pub(crate) fn search_shape(ctx: &Ctx) -> (u8, bool) {
    if valkey_shape(ctx) {
        (2, true)
    } else {
        (search_resp(ctx), false)
    }
}

/// A flat list of names and values with each name, at the even places, a
/// simple string, as valkey-search writes them (a name with a line break
/// stays a bulk string). Unchanged for the Redis shape.
pub(crate) fn simple_names(items: Vec<Vec<u8>>, valkey: bool) -> Vec<Vec<u8>> {
    if !valkey {
        return items;
    }
    items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            if i % 2 == 0
                && item.first() == Some(&b'$')
                && let Some(at) = item.windows(2).position(|w| w == b"\r\n")
            {
                let name = &item[at + 2..item.len() - 2];
                if !name.contains(&b'\r') && !name.contains(&b'\n') {
                    let mut out = vec![b'+'];
                    out.extend_from_slice(name);
                    out.extend_from_slice(b"\r\n");
                    return out;
                }
            }
            item
        })
        .collect()
}

/// A name in a reply: a simple string in valkey-search's replies, a bulk
/// string in Redis's.
#[inline]
pub(crate) fn reply_name(name: &str, valkey: bool) -> Vec<u8> {
    if valkey && !name.contains(['\r', '\n']) {
        resp_simple(name)
    } else {
        resp_bulk_str(name)
    }
}

/// A fixed name in the map of a reply that Redis sends as a RESP3 map: a
/// simple string over RESP3, as Redis writes it, a bulk string over RESP2.
#[inline]
pub(crate) fn map_name(resp: u8, name: &str) -> Vec<u8> {
    if resp >= 3 {
        resp_simple(name)
    } else {
        resp_bulk_str(name)
    }
}

/// FT.SEARCH across the cluster: see `cluster::search`.
fn coordinate(
    ctx: &mut Ctx,
    cmd: Vec<Vec<u8>>,
    args: &SearchArgs,
    by_distance: bool,
    nearest: Option<usize>,
    deadline: Option<Instant>,
) -> Result<Vec<u8>, String> {
    // What every master is asked: the first offset+count of its matches,
    // with what they are ordered by.
    let mut shard_cmd: Vec<Vec<u8>> = cmd[..3.min(cmd.len())].to_vec();
    let mut i = 3;
    while i < cmd.len() {
        let word = cmd[i].to_ascii_uppercase();
        match word.as_slice() {
            b"LIMIT" => i += 3,
            b"WITHSCORES" | b"WITHSORTKEYS" | b"WITHPAYLOADS" => i += 1,
            _ => {
                shard_cmd.push(cmd[i].clone());
                i += 1;
            }
        }
    }
    shard_cmd.push(b"WITHSCORES".to_vec());
    if args.sortby.is_some() {
        shard_cmd.push(b"WITHSORTKEYS".to_vec());
    }
    shard_cmd.push(b"LIMIT".to_vec());
    shard_cmd.push(b"0".to_vec());
    shard_cmd.push(
        args.offset
            .saturating_add(args.count)
            .to_string()
            .into_bytes(),
    );
    crate::cluster::search::ask_for_scores_matter(
        &mut shard_cmd,
        args.withscores || (args.sortby.is_none() && args.count > 0),
    );
    // A query that names no dialect is read in this node's default: every
    // master is told which, so that they all read it the same way.
    if args.query.dialect == 0 {
        shard_cmd.push(b"DIALECT".to_vec());
        shard_cmd.push(
            crate::commands::search_tools::dialect_or_default(0)
                .to_string()
                .into_bytes(),
        );
    }
    crate::cluster::search::ask_for_timeout_flag(&mut shard_cmd);

    // The others' parts, then this node's.
    let Some(before) = crate::cluster::search::begin(ctx, &shard_cmd, deadline)? else {
        return Err("ERR the cluster changed while the search began: try again".into());
    };
    let local = {
        let parts: Vec<&[u8]> = shard_cmd.iter().map(Vec::as_slice).collect();
        // `parts` outlives the call below, and `ctx.cmd` is put back before
        // it is dropped.
        let parts: Vec<&'static [u8]> = unsafe { std::mem::transmute(parts) };
        let saved_cmd = std::mem::replace(&mut ctx.cmd, parts);
        let saved_resp = ctx.resp;
        ctx.resp = (saved_resp & crate::commands::ctx::RESP_NO_TOUCH) | 2;
        /// Clears `SHARD` however the search ends: left set by a panic, it
        /// would make every later search on this thread answer as a shard.
        struct NotAShard;
        impl Drop for NotAShard {
            fn drop(&mut self) {
                SHARD.with(|s| s.set(false));
            }
        }
        SHARD.with(|s| s.set(true));
        let not_a_shard = NotAShard;
        let reply = search(ctx);
        drop(not_a_shard);
        ctx.resp = saved_resp;
        ctx.cmd = saved_cmd;
        crate::cluster::search::parse_reply(&reply?)?
    };
    let mut replies = vec![local];
    replies.extend(crate::cluster::search::fan_out(ctx, before)?);

    let nocontent = args.nocontent || args.returns.as_ref().is_some_and(|r| r.is_empty());
    use crate::cluster::search::Reply;
    let mut total = 0usize;
    let mut hits: Vec<PageHit> = Vec::new();
    // Each hit's place in its master's order: of hits that are level, the
    // one earlier in its master's order first, and of two at the same place,
    // the one whose key sorts first. So each master's order of its own is
    // kept, and the order is the same whichever node coordinates.
    let mut places: Vec<usize> = Vec::new();
    let mut timed_out = false;
    for reply in replies {
        let (reply, shard_timed_out) = crate::cluster::search::decode_search(reply)?;
        timed_out |= shard_timed_out;
        let Reply::Array(items) = reply else {
            return Err("ERR a master answered the search with something else".into());
        };
        let mut items = items.into_iter();
        if let Some(Reply::Int(n)) = items.next() {
            total += n.max(0) as usize;
        }
        let mut place = 0;
        while let Some(key) = items.next() {
            // A master sends the key's bytes (`bytes_of` of its name): it is
            // a name again by `text_of`, as `encode_page` expects. It was
            // decoded lossily, so a key that is not text came back as
            // U+FFFD, and one with a character of the escape's block in it
            // as other bytes.
            let key = match key {
                Reply::Bulk(Some(raw)) => crate::key_bytes::text_of(&raw).into_owned(),
                other => other.text().unwrap_or_default(),
            };
            let score = items
                .next()
                .and_then(|s| s.text())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let sort_key = if args.sortby.is_some() {
                match items.next() {
                    Some(Reply::Bulk(Some(raw))) => {
                        let raw = String::from_utf8_lossy(&raw).into_owned();
                        if let Some(n) = raw.strip_prefix('#') {
                            n.parse::<f64>().ok().map(SortKey::Number)
                        } else {
                            raw.strip_prefix('$').map(|t| SortKey::Text(t.to_string()))
                        }
                    }
                    _ => None,
                }
            } else {
                None
            };
            let fields = if nocontent {
                Vec::new()
            } else {
                match items.next() {
                    Some(Reply::Array(cells)) => cells
                        .chunks(2)
                        .filter_map(|pair| {
                            // A field's name is its bytes, as the master sent it.
                            let name = match pair.first()? {
                                Reply::Bulk(Some(raw)) => raw.clone(),
                                other => other.text()?.into_bytes(),
                            };
                            match pair.get(1)? {
                                Reply::Bulk(Some(value)) => Some((name, value.clone())),
                                other => Some((name, other.text()?.into_bytes())),
                            }
                        })
                        .collect(),
                    _ => Vec::new(),
                }
            };
            hits.push(PageHit {
                key,
                score,
                sort_key,
                fields,
            });
            places.push(place);
            place += 1;
        }
    }

    // One order over all of them, as one node orders its own.
    use std::cmp::Ordering;
    let mut placed: Vec<(usize, PageHit)> = places.into_iter().zip(hits).collect();
    let level = |a: &(usize, PageHit), b: &(usize, PageHit)| {
        a.0.cmp(&b.0).then_with(|| a.1.key.cmp(&b.1.key))
    };
    match &args.sortby {
        Some((_, ascending)) => placed.sort_by(|(pa, a), (pb, b)| {
            let order = match (&a.sort_key, &b.sort_key) {
                (Some(SortKey::Number(x)), Some(SortKey::Number(y))) => x.total_cmp(y),
                (Some(SortKey::Text(x)), Some(SortKey::Text(y))) => x.cmp(y),
                (Some(SortKey::Number(_)), Some(SortKey::Text(_))) => Ordering::Less,
                (Some(SortKey::Text(_)), Some(SortKey::Number(_))) => Ordering::Greater,
                (Some(_), None) => return Ordering::Less,
                (None, Some(_)) => return Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
            let order = if *ascending { order } else { order.reverse() };
            order
                .then_with(|| pa.cmp(pb))
                .then_with(|| a.key.cmp(&b.key))
        }),
        None if by_distance => {
            placed.sort_by(|a, b| a.1.score.total_cmp(&b.1.score).then_with(|| level(a, b)))
        }
        None => placed.sort_by(|a, b| b.1.score.total_cmp(&a.1.score).then_with(|| level(a, b))),
    }
    let mut hits: Vec<PageHit> = placed.into_iter().map(|(_, hit)| hit).collect();
    // KNN k: the k nearest of the cluster, not k from each master.
    if let Some(k) = nearest {
        hits.truncate(k);
        total = total.min(k);
    }
    let page: Vec<PageHit> = hits
        .into_iter()
        .skip(args.offset)
        .take(args.count)
        .collect();
    if timed_out && on_timeout_fails() {
        return Err("Timeout limit was reached".into());
    }
    Ok(encode_page(
        search_shape(ctx).0,
        &page,
        total,
        args,
        nocontent,
        timed_out,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hash whose field went to a read, swept while a query holds the
    /// postings: the sweep's write is queued behind the query, and the hash
    /// is no longer watched by the time the query is done with them. The
    /// query still tries it, and does not take the postings' word for what
    /// it holds (#347).
    #[test]
    fn a_hash_swept_while_a_query_reads_the_postings_is_still_tried() {
        use crate::types::HashInner;
        let store = crate::store::new_store(1);
        let _own = crate::field_expiry::OwnWatches::of(&store);
        let index_store = crate::vector::new_index_store();
        let def = IndexSchema {
            name: "i347".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["d347:".into()],
            fields: vec![SchemaField {
                name: "n".into(),
                field_type: FieldType::Numeric,
                options: FieldOptions::default(),
            }],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def();
        index_store.write().insert("i347".into(), def.clone());
        // Two documents with n = 1; one's n has a time to live, about to end.
        for key in ["d347:a", "d347:b"] {
            let fields: Vec<(String, Arc<[u8]>)> = vec![
                ("n".into(), Arc::from(&b"1"[..])),
                ("o".into(), Arc::from(&b"x"[..])),
            ];
            let mut inner = HashInner::new();
            for (name, value) in &fields {
                inner.fields.insert(name, value);
            }
            if key == "d347:b" {
                inner.expiries.insert("n", crate::types::field_now() + 1);
            }
            crate::store::get_shard(&store[0], key).write().insert(
                key,
                KiviDBValue::HashEx(Arc::new(parking_lot::RwLock::new(inner))),
            );
            let mut p = def.postings.write();
            p.write(key, &fields, true);
            def.postings.done(p);
            crate::field_expiry::track_key(&store, 0, key);
        }
        std::thread::sleep(Duration::from_millis(5));
        // A read drops the field (as HGETALL does); the indexes are not told.
        if let Some(ValueRef::HashEx(hash)) = crate::store::get_shard(&store[0], "d347:b")
            .read()
            .get("d347:b")
        {
            assert_eq!(hash.write().sweep_expired(), 1);
        }
        let filter = Filter::Numeric {
            field: "n".into(),
            lo: f64::NEG_INFINITY,
            lo_exclusive: false,
            hi: 7.0,
            hi_exclusive: true,
        };
        let matches = |plan: &Plan| -> Vec<String> {
            keys_of(&def, &plan.ids)
                .iter()
                .map(|key| key.to_string())
                .collect()
        };
        let plan = plan_in(
            &store,
            0,
            &def,
            &filter,
            None,
            &crate::types::QueryClock::new(),
        )
        .unwrap();
        assert!(plan.exact);
        assert_eq!(matches(&plan), ["d347:a"], "a watched hash is tried");

        // Now the sweep, with the query holding the postings.
        let (s, i) = (Arc::clone(&store), Arc::clone(&index_store));
        crate::test_hooks::set("plan: postings read", move || {
            crate::field_expiry::sweep(&s, &i);
        });
        let plan = plan_in(
            &store,
            0,
            &def,
            &filter,
            None,
            &crate::types::QueryClock::new(),
        )
        .unwrap();
        assert!(
            crate::field_expiry::watched_keys(&store, 0).is_empty(),
            "the sweep ran, and the hash is no longer watched"
        );
        assert_eq!(matches(&plan), ["d347:a"], "the swept hash was tried");
    }

    fn words(cmd: &[&str]) -> Result<Vec<SchemaField>, String> {
        let cmd: Vec<&[u8]> = cmd.iter().map(|w| w.as_bytes()).collect();
        let mut i = 0;
        parse_schema_fields(&cmd, &mut i, true)
    }

    #[test]
    fn score_text_matches_redis_number_formatting() {
        assert_eq!(score_text(f64::from(0.1f32)), "0.10000000149011612");
        assert_eq!(score_text(0.1), "0.1");
        assert_eq!(score_text(0.0001), "0.0001");
        assert_eq!(score_text(f64::from(0.0001f32)), "9.999999747378752e-5");
        assert_eq!(score_text(0.0009999), "9.999e-4");
        assert_eq!(score_text(0.00001), "0.00001");
        assert_eq!(score_text(0.000001), "0.000001");
        assert_eq!(score_text(1e-7), "1e-7");
        assert_eq!(score_text(123456.789), "123456.789");
        assert_eq!(score_text(f64::from(123_456.79_f32)), "1.234567890625e+5");
        assert_eq!(score_text(f64::from(1e-45f32)), "1.401298464324817e-45");
        assert_eq!(score_text(f64::from(3.4e38f32)), "3.3999999521443642e+38");
        assert_eq!(score_text(f64::from(9e18f32)), "9000000202358129000");
        assert_eq!(score_text(f64::from(1e19f32)), "9999999980506448000");
        assert_eq!(score_text(f64::from(1e23f32)), "99999997781963080000000");
        assert_eq!(score_text(f64::from(1e24f32)), "1.0000000138484279e+24");
        assert_eq!(
            score_text(f64::from(1.0000001e23f32)),
            "100000006789162340000000"
        );
        assert_eq!(
            score_text(f64::from(9.999999e23f32)),
            "9.999998697332398e+23"
        );
        assert_eq!(
            score_text(f64::from(1.2345678e23f32)),
            "1.234567802683402e+23"
        );
        assert_eq!(
            score_text(f64::from(1.234_567_9e23_f32)),
            "123456789275539450000000"
        );
        assert_eq!(score_text(0.0), "0");
        assert_eq!(score_text(-0.0), "-0");
        assert_eq!(score_text(f64::INFINITY), "inf");
        assert_eq!(score_text(f64::NEG_INFINITY), "-inf");
        assert_eq!(score_text(f64::NAN), "nan");
    }

    /// The five schemas of the LiteLLM report: each was refused.
    #[test]
    fn field_options_are_read_and_kept() {
        let fields = words(&["f", "TEXT", "WEIGHT", "2.5", "g", "TAG", "SEPARATOR", ";"]).unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].options.weight, 2.5);
        assert_eq!(fields[1].options.separator, ';');

        let fields = words(&[
            "a",
            "TEXT",
            "SORTABLE",
            "b",
            "TAG",
            "CASESENSITIVE",
            "c",
            "NUMERIC",
            "SORTABLE",
            "UNF",
            "d",
            "TEXT",
            "NOSTEM",
            "NOINDEX",
            "PHONETIC",
            "dm:en",
            "WITHSUFFIXTRIE",
        ])
        .unwrap();
        assert_eq!(fields.len(), 4);
        assert!(fields[0].options.sortable && !fields[0].options.unf);
        assert!(fields[1].options.case_sensitive);
        assert!(fields[2].options.sortable && fields[2].options.unf);
        assert!(fields[3].options.nostem && fields[3].options.noindex);
        assert_eq!(fields[3].options.phonetic.as_deref(), Some("dm:en"));

        // As RedisVL writes LiteLLM's semantic-cache schema.
        let fields = words(&[
            "prompt",
            "TEXT",
            "WEIGHT",
            "1",
            "response",
            "TEXT",
            "WEIGHT",
            "1",
            "litellm_cache_key",
            "TAG",
            "SEPARATOR",
            ",",
            "prompt_vector",
            "VECTOR",
            "FLAT",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "3",
            "DISTANCE_METRIC",
            "COSINE",
        ])
        .unwrap();
        assert_eq!(fields.len(), 4);
        assert_eq!(fields[2].options.separator, ',');
        assert!(matches!(
            fields[3].field_type,
            FieldType::Vector { dim: 3, .. }
        ));
    }

    #[test]
    fn as_names_the_attribute() {
        let fields = words(&["$.title", "AS", "title", "TEXT", "n", "NUMERIC"]).unwrap();
        assert_eq!(fields[0].name, "$.title");
        assert_eq!(fields[0].attribute(), "title");
        assert_eq!(fields[1].attribute(), "n");
        assert!(
            words(&["a", "AS", "x", "TEXT", "b", "AS", "x", "TAG"])
                .unwrap_err()
                .contains("Duplicate field")
        );
    }

    /// The report's issue 8: say which option, on which field.
    #[test]
    fn a_misplaced_option_is_named() {
        let err = words(&["k", "TAG", "WEIGHT", "1"]).unwrap_err();
        assert!(
            err.contains("WEIGHT") && err.contains("TAG field `k`") && err.contains("TEXT"),
            "{err}"
        );
        let err = words(&["n", "NUMERIC", "SEPARATOR", ","]).unwrap_err();
        assert!(
            err.contains("SEPARATOR") && err.contains("NUMERIC field `n`"),
            "{err}"
        );
        let err = words(&["k", "TAG", "CASESENSITIVE", "t", "TEXT", "CASESENSITIVE"]).unwrap_err();
        assert!(
            err.contains("CASESENSITIVE") && err.contains("TEXT field `t`"),
            "{err}"
        );

        assert!(words(&["f"]).unwrap_err().contains("does not have a type"));
        assert!(
            words(&["f", "BLOB"])
                .unwrap_err()
                .contains("Invalid field type")
        );
        assert!(
            words(&["f", "TEXT", "WEIGHT"])
                .unwrap_err()
                .contains("WEIGHT")
        );
        assert!(
            words(&["f", "TEXT", "WEIGHT", "heavy"])
                .unwrap_err()
                .contains("heavy")
        );
        assert!(
            words(&["f", "TAG", "SEPARATOR", "ab"])
                .unwrap_err()
                .contains("single")
        );
        // `GEOSHAPE [FLAT | SPHERICAL]`, SPHERICAL by default (#1096).
        let system = |w: &[&str]| match words(w).unwrap()[0].field_type {
            FieldType::GeoShape { flat } => flat,
            ref other => panic!("{other:?}"),
        };
        assert!(!system(&["f", "GEOSHAPE"]));
        assert!(!system(&["f", "GEOSHAPE", "SPHERICAL"]));
        assert!(system(&["f", "GEOSHAPE", "flat", "SORTABLE"]));
        assert!(
            words(&["f", "GEOSHAPE", "FLAT", "SPHERICAL"])
                .unwrap_err()
                .contains("SPHERICAL")
        );
        assert!(words(&["f", "GEO"]).is_ok());
    }

    #[test]
    fn options_are_described_as_they_were_given() {
        let fields = words(&[
            "t",
            "TEXT",
            "WEIGHT",
            "2",
            "NOSTEM",
            "SORTABLE",
            "k",
            "TAG",
            "SEPARATOR",
            "|",
            "CASESENSITIVE",
            "n",
            "NUMERIC",
        ])
        .unwrap();
        assert_eq!(
            fields[0].options.words(&fields[0].field_type),
            ["WEIGHT", "2", "NOSTEM", "SORTABLE"]
        );
        assert_eq!(
            fields[1].options.words(&fields[1].field_type),
            ["SEPARATOR", "|", "CASESENSITIVE"]
        );
        assert!(fields[2].options.words(&fields[2].field_type).is_empty());
        // And read back the same.
        for field in &fields {
            let mut cmd: Vec<String> = vec![field.name.clone(), field.type_name().to_string()];
            cmd.extend(field.options.words(&field.field_type));
            let cmd: Vec<&str> = cmd.iter().map(String::as_str).collect();
            let again = words(&cmd).unwrap();
            assert_eq!(again[0].options, field.options);
        }
    }

    #[test]
    fn highlighting_marks_whole_words() {
        let terms: AHashSet<String> = ["fox".to_string(), "quick".to_string()].into();
        assert_eq!(
            highlight(
                "The Quick brown fox, foxes",
                &terms,
                "<b>",
                "</b>",
                crate::vector::stem::Language::English
            ),
            "The <b>Quick</b> brown <b>fox</b>, foxes"
        );
    }

    #[test]
    fn search_arguments() {
        let parse = |words: &[&str]| {
            let cmd: Vec<&[u8]> = words.iter().map(|w| w.as_bytes()).collect();
            parse_search_args(&cmd, 0)
        };
        let args = parse(&[
            "RETURN",
            "4",
            "a",
            "AS",
            "x",
            "b",
            "SORTBY",
            "n",
            "DESC",
            "LIMIT",
            "5",
            "20",
            "PARAMS",
            "2",
            "p",
            "v",
            "DIALECT",
            "2",
            "WITHSCORES",
            "NOCONTENT",
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            args.returns,
            Some(vec![("a".into(), "x".into()), ("b".into(), "b".into())])
        );
        assert_eq!(args.sortby, Some(("n".into(), false)));
        assert_eq!((args.offset, args.count), (5, 20));
        assert_eq!(args.params["p"], b"v");
        assert!(args.withscores && args.nocontent);
        assert_eq!(parse(&["TIMEOUT", "50"]).unwrap().timeout_ms, Some(50));
        assert_eq!(parse(&["TIMEOUT", "0"]).unwrap().timeout_ms, Some(0));
        assert!(parse(&["TIMEOUT", "soon"]).is_err());
        // `INFIELDS`: the last one counts, and 0 is every field.
        let fields = |words: &[&str]| parse(words).unwrap().infields;
        assert_eq!(fields(&["INFIELDS", "1", "t"]), Some(vec!["t".to_string()]));
        assert_eq!(
            fields(&["INFIELDS", "1", "t", "INFIELDS", "2", "a", "b"]),
            Some(vec!["a".to_string(), "b".to_string()])
        );
        assert_eq!(fields(&["INFIELDS", "0"]), None);
        assert_eq!(fields(&["INFIELDS", "1", "t", "INFIELDS", "0"]), None);

        for bad in [
            &["BOGUS"][..],
            &["LIMIT", "1"],
            &["LIMIT", "a", "b"],
            &["PARAMS", "3", "a", "b", "c"],
            &["PARAMS", "4", "a", "b"],
            &["RETURN", "2", "a"],
            &["DIALECT", "9"],
            &["INFIELDS", "2", "f"],
            &["INFIELDS", "x", "f"],
            &["INFIELDS", "-1", "f"],
            &["INFIELDS"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?} was accepted");
        }
        assert!(
            parse(&["BOGUS"])
                .unwrap_err()
                .contains("Unknown argument `BOGUS`")
        );
    }

    /// Postings of `count` documents `k0` …, their NUMERIC field `n` from
    /// `values` in turn.
    fn numbered(values: &[&str], count: usize) -> Postings {
        let schema = vec![SchemaField {
            name: "n".into(),
            field_type: FieldType::Numeric,
            options: FieldOptions::default(),
        }];
        let mut p = Postings::new(&schema);
        for i in 0..count {
            let value: Arc<[u8]> = Arc::from(values[i % values.len()].as_bytes());
            p.write(&format!("k{i}"), &[("n".to_string(), value)], true);
        }
        // What the postings' thread does once there is enough of it.
        while p.tidy_step() {}
        p
    }

    /// `ids` in the full path's SORTBY order: every one sorted. By the
    /// number, then the order written, both reversed descending; those
    /// without a number last, in the order written or its reverse.
    fn sorted_whole(p: &Postings, ids: &Bits, ascending: bool) -> Vec<u32> {
        use std::cmp::Ordering;
        let numbers = p.numbers("n").unwrap();
        let written = |id: u32| (p.written(id), key_of(p, id));
        let way = |order: Ordering| if ascending { order } else { order.reverse() };
        let mut all: Vec<u32> = ids.iter().collect();
        all.sort_by(|&a, &b| match (numbers.value(a), numbers.value(b)) {
            (Some(x), Some(y)) => way(x.total_cmp(&y).then_with(|| written(a).cmp(&written(b)))),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => way(written(a).cmp(&written(b))),
        });
        all
    }

    #[test]
    fn a_page_from_postings_is_in_the_full_paths_order() {
        // Ties, minus zero beside zero, infinities, and a value that is no
        // number (last, either way round).
        let p = numbered(
            &["3", "-0", "0", "x", "-1.5", "3", "inf", "-inf", "0", "7"],
            300,
        );
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..40 {
            // From all of them to a few: both ways through the numbers.
            let keep = [100, 90, 50, 10, 2][round % 5];
            let mut ids = Bits::new();
            for id in p.live().iter() {
                if next() % 100 < keep {
                    ids.set(id);
                }
            }
            let of = ids.count();
            for ascending in [true, false] {
                let whole = sorted_whole(&p, &ids, ascending);
                let needs = [0, 1, 2, 5, 17, of / 2, of.saturating_sub(1), of];
                for need in needs.into_iter().filter(|&need| need <= of) {
                    let mut clock = Clock::new(None);
                    let first: Vec<u32> =
                        first_by_number(&p, "n", &ids, need, ascending, &mut clock)
                            .unwrap()
                            .into_iter()
                            .map(|(id, _)| id)
                            .collect();
                    assert_eq!(
                        first.as_slice(),
                        &whole[..need],
                        "round {round}, {need} of {of}, ascending {ascending}"
                    );
                    assert!(!clock.out);
                }
            }
            let mut written: Vec<u32> = ids.iter().collect();
            written.sort_by_key(|&id| (p.written(id), key_of(&p, id)));
            let mut last_first = written.clone();
            last_first.reverse();
            for need in [0, 1, 3, of / 5, of / 3, of]
                .into_iter()
                .filter(|&n| n <= of)
            {
                let first = first_written(&p, &ids, need, of, false, &mut Clock::new(None));
                assert_eq!(first.as_slice(), &written[..need], "round {round}");
                let last = first_written(&p, &ids, need, of, true, &mut Clock::new(None));
                assert_eq!(last.as_slice(), &last_first[..need], "round {round}");
            }
        }
        // A NaN anywhere in the field: no order from the postings.
        let p = numbered(&["1", "nan"], 10);
        assert!(first_by_number(&p, "n", p.live(), 3, true, &mut Clock::new(None)).is_none());
    }

    #[test]
    fn a_page_from_postings_stops_at_the_deadline() {
        let p = numbered(&["1", "2", "x"], 5000);
        let Some(past) = Instant::now().checked_sub(Duration::from_secs(1)) else {
            return;
        };
        // The clock is read after 1024 documents: the first of those.
        let mut clock = Clock::new(Some(past));
        let first = first_written(&p, p.live(), 3000, 5000, false, &mut clock);
        assert!(clock.out);
        assert!(first.len() < 3000, "{}", first.len());
        let mut clock = Clock::new(Some(past));
        let first = first_by_number(&p, "n", p.live(), 4000, true, &mut clock).unwrap();
        assert!(clock.out);
        assert!(first.len() < 4000, "{}", first.len());
        // Without a deadline, whole: those with a number, then the others.
        let mut clock = Clock::new(None);
        let first = first_by_number(&p, "n", p.live(), 4000, true, &mut clock).unwrap();
        assert_eq!(first.len(), 4000);
        assert!(first[3333].1.is_some() && first[3334].1.is_none());
        assert!(!clock.out);
    }

    #[test]
    fn a_deadline_already_passed_is_past() {
        assert!(past_deadline(Some(Instant::now() - Duration::from_secs(1))));
        assert!(!past_deadline(None));
        assert!(search_deadline(Some(0)).is_none());
        assert!(search_deadline(Some(50)).is_some());
        // As far off as a TIMEOUT can say: a deadline or none, not a panic.
        let _ = search_deadline(Some(u64::MAX));
    }

    #[test]
    fn the_clock_is_read_every_1024_documents() {
        let deadline = Some(Instant::now() - Duration::from_secs(1));
        let mut seen = 0u32;
        for _ in 0..DEADLINE_EVERY - 1 {
            assert!(!deadline_due(deadline, &mut seen));
        }
        assert!(deadline_due(deadline, &mut seen));
        assert!(!deadline_due(None, &mut 0u32));
        // A sort of fewer items than that always runs; of more, not past it.
        assert!(!no_time_for(deadline, DEADLINE_EVERY as usize - 1));
        assert!(no_time_for(deadline, DEADLINE_EVERY as usize));
        assert!(!no_time_for(None, usize::MAX));
        let later = Some(Instant::now() + Duration::from_secs(60));
        assert!(!no_time_for(later, usize::MAX));
    }

    #[test]
    fn a_missing_index_is_worded_as_valkey_search_words_it() {
        let redis = format!("-{}\r\n", no_such_index("idx:a b"));
        assert_eq!(
            redis,
            "-SEARCH_INDEX_NOT_FOUND Index not found: idx:a b\r\n"
        );
        assert_eq!(
            valkey_missing_index(redis.into_bytes(), 3),
            b"-Index with name 'idx:a b' not found in database 3\r\n"
        );
        // Another reply is returned as it is.
        for other in [
            "-ERR wrong number of arguments for 'FT.INFO' command\r\n",
            "+OK\r\n",
            "-SEARCH_INDEX_NOT_FOUND Index not found: a\r\nb\r\n",
        ] {
            assert_eq!(
                valkey_missing_index(other.as_bytes().to_vec(), 0),
                other.as_bytes()
            );
        }
    }

    #[test]
    fn the_wording_follows_the_setting_except_for_a_forwarded_command_or_a_script() {
        // (setting, glide, forwarded, in a script) -> valkey's words
        for (setting, glide, forwarded, script, want) in [
            (RESP3_AUTO, false, false, false, false),
            (RESP3_AUTO, true, false, false, true),
            (RESP3_REDIS, true, false, false, false),
            (RESP3_VALKEY, false, false, false, true),
            // A node answering its cluster's coordinator speaks Redis's words.
            (RESP3_VALKEY, false, true, false, false),
            (RESP3_AUTO, true, true, false, false),
            // A script reads the Redis text whoever runs it.
            (RESP3_VALKEY, false, false, true, false),
            (RESP3_AUTO, true, false, true, false),
        ] {
            assert_eq!(
                wording_is_valkey(setting, glide, forwarded, script),
                want,
                "{setting} {glide} {forwarded} {script}"
            );
        }
    }

    #[test]
    fn both_wordings_of_a_missing_index_are_known_to_a_coordinator() {
        assert!(is_no_such_index(&no_such_index("idx")));
        assert!(is_no_such_index(
            "Index with name 'idx' not found in database 0\r\n"
        ));
        assert!(is_no_such_index("ERR no such index"));
        assert!(!is_no_such_index("ERR wrong number of arguments"));
    }
}
