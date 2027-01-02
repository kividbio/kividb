pub mod backlog;
pub mod beside;
pub mod doc_keys;
pub mod filter;
pub mod flat;
pub mod flat_int8;
pub mod geo;
pub mod phonetic;
pub mod postings;
pub mod quant;
pub mod score;
pub mod shape;
pub mod simd;
pub mod slots;
pub mod stem;
pub mod text;
pub mod vset_graph;
use crate::cpus::BuilderExt as _;
use crate::store::ValueRef;
use ahash::AHashMap;
use parking_lot::RwLock;
use rand::Rng;
use std::sync::Arc;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize};

/// True while snapshot startup is rebuilding vector / FT live indexes from keys.
/// [`crate::commands::handler::execute_command`] returns `-LOADING` for commands not on the
/// same allowlist as replica bulk-sync (PING, INFO, SHUTDOWN, etc.).
pub static SNAPSHOT_INDEX_REBUILD: AtomicBool = AtomicBool::new(false);

/// Set for the duration of an AOF replay, so [`maybe_index`] and
/// [`maybe_unindex`] do nothing and the indexes are built by a single
/// [`backfill_from_db_progress`] pass once the dataset is whole.
///
/// Replaying an indexed dataset otherwise pays a full HNSW insertion per
/// record — 1.18M of them for glove-25, serially, before the listener is even
/// bound, which is the difference between a ~3 minute start and a ~3 second
/// one. It is also wasted work: a vector indexed by one record and overwritten
/// or deleted by a later one was inserted into the graph for nothing.
///
/// Safe because no write command reads the index to decide its result, so the
/// state the replay produces is identical either way. Reads cannot observe the
/// gap — the replay finishes before any client is accepted.
pub static DEFER_INDEXING: AtomicBool = AtomicBool::new(false);

/// One relaxed load on the write path, in the same shape as `MONITOR_COUNT`.
#[inline]
fn indexing_deferred() -> bool {
    DEFER_INDEXING.load(Relaxed)
}

#[derive(Debug, Clone, PartialEq)]
pub enum DistanceMetric {
    L2,
    Cosine,
    InnerProduct,
}

impl DistanceMetric {
    pub fn metric_from_str(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "L2" => Some(Self::L2),
            "COSINE" => Some(Self::Cosine),
            "IP" | "INNERPRODUCT" => Some(Self::InnerProduct),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum VectorAlgo {
    Flat,
    Hnsw {
        m: usize,
        ef_construction: usize,
        ef_runtime: usize,
    },
}

/// The element type of a vector field's blobs, `TYPE` in `FT.CREATE`.
///
/// Only the blobs are in this type: a hash field's value and a query's
/// vector parameter. The index holds every vector as `f32`, so a FLOAT64
/// field costs what a FLOAT32 one does and FLOAT16 saves nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VectorType {
    #[default]
    Float32,
    Float64,
    Float16,
    BFloat16,
}

impl VectorType {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "FLOAT32" => Some(Self::Float32),
            "FLOAT64" => Some(Self::Float64),
            "FLOAT16" => Some(Self::Float16),
            "BFLOAT16" => Some(Self::BFloat16),
            _ => None,
        }
    }

    /// As `FT.CREATE` and `FT.INFO` spell it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Float32 => "FLOAT32",
            Self::Float64 => "FLOAT64",
            Self::Float16 => "FLOAT16",
            Self::BFloat16 => "BFLOAT16",
        }
    }

    /// Bytes per element.
    pub fn size(self) -> usize {
        match self {
            Self::Float32 => 4,
            Self::Float64 => 8,
            Self::Float16 | Self::BFloat16 => 2,
        }
    }

    /// A blob of `dim` little-endian elements, as `f32`. `None` if it is not
    /// `dim` elements long.
    pub fn decode(self, blob: &[u8], dim: usize) -> Option<Vec<f32>> {
        if blob.len() != dim * self.size() {
            return None;
        }
        Some(match self {
            Self::Float32 => blob
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect(),
            Self::Float64 => blob
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| f64::from_le_bytes(*b) as f32)
                .collect(),
            Self::Float16 => blob
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| crate::commands::json_fpha::f16_bits_to_f32(u16::from_le_bytes(*b)))
                .collect(),
            Self::BFloat16 => blob
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| f32::from_bits(u32::from(u16::from_le_bytes(*b)) << 16))
                .collect(),
        })
    }

    /// [`VectorType::decode`] of `blob` into `out`, the same floats, each
    /// of `out` written, for a blob of `out.len()` elements (see
    /// [`VectorType::fits`]): a FLAT index decodes a vector into its slot.
    pub fn decode_into(self, blob: &[u8], out: &mut [std::mem::MaybeUninit<f32>]) {
        assert!(self.fits(blob, out.len()), "a blob of another length");
        match self {
            Self::Float32 => {
                for (o, b) in out.iter_mut().zip(blob.as_chunks::<4>().0) {
                    o.write(f32::from_le_bytes(*b));
                }
            }
            Self::Float64 => {
                for (o, b) in out.iter_mut().zip(blob.as_chunks::<8>().0) {
                    o.write(f64::from_le_bytes(*b) as f32);
                }
            }
            Self::Float16 => {
                for (o, b) in out.iter_mut().zip(blob.as_chunks::<2>().0) {
                    o.write(crate::commands::json_fpha::f16_bits_to_f32(
                        u16::from_le_bytes(*b),
                    ));
                }
            }
            Self::BFloat16 => {
                for (o, b) in out.iter_mut().zip(blob.as_chunks::<2>().0) {
                    o.write(f32::from_bits(u32::from(u16::from_le_bytes(*b)) << 16));
                }
            }
        }
    }

    /// Whether `blob` is `dim` elements: what [`VectorType::decode`] takes.
    #[inline]
    pub fn fits(self, blob: &[u8], dim: usize) -> bool {
        blob.len() == dim * self.size()
    }

    /// One element as this type's little-endian bytes: a JSON document's
    /// number array is turned into the blob a hash would hold.
    pub fn encode(self, value: f64, out: &mut Vec<u8>) {
        match self {
            Self::Float32 => out.extend_from_slice(&(value as f32).to_le_bytes()),
            Self::Float64 => out.extend_from_slice(&value.to_le_bytes()),
            Self::Float16 => out.extend_from_slice(
                &crate::commands::json_fpha::f32_to_f16_bits(value as f32).to_le_bytes(),
            ),
            Self::BFloat16 => {
                let rounded = crate::commands::json_fpha::f32_to_bf16(value as f32);
                out.extend_from_slice(&((rounded.to_bits() >> 16) as u16).to_le_bytes());
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum FieldType {
    Text,
    Tag,
    Numeric,
    /// A point, `"lon,lat"` (#1004): on JSON, a string or an array of them.
    Geo,
    /// A WKT `POINT` or `POLYGON` (#1096), in the plane (`FLAT`) or on the
    /// sphere (`SPHERICAL`, the default): see `shape`.
    GeoShape {
        flat: bool,
    },
    Vector {
        algo: VectorAlgo,
        dim: usize,
        metric: DistanceMetric,
        data_type: VectorType,
    },
}

#[derive(Debug, Clone)]
pub struct SchemaField {
    /// Where the value is read from: the hash field's name.
    pub name: String,
    pub field_type: FieldType,
    pub options: FieldOptions,
}

impl SchemaField {
    /// The name queries, `RETURN` and `SORTBY` know the field by: the one
    /// given with `AS`, or else its own.
    pub fn attribute(&self) -> &str {
        self.options.alias.as_deref().unwrap_or(&self.name)
    }

    /// The type as `FT.CREATE` and `FT.INFO` spell it.
    pub fn type_name(&self) -> &'static str {
        match self.field_type {
            FieldType::Text => "TEXT",
            FieldType::Tag => "TAG",
            FieldType::Numeric => "NUMERIC",
            FieldType::Geo => "GEO",
            FieldType::GeoShape { .. } => "GEOSHAPE",
            FieldType::Vector { .. } => "VECTOR",
        }
    }
}

/// What may follow a field's type in a schema.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldOptions {
    /// `AS name`.
    pub alias: Option<String>,
    pub sortable: bool,
    /// `SORTABLE UNF`: sort on the value as stored, not a normalised form.
    pub unf: bool,
    /// Not searchable; still returned, and sortable if `SORTABLE`.
    pub noindex: bool,
    /// TEXT: how much a match in this field counts towards the score.
    pub weight: f64,
    pub nostem: bool,
    pub phonetic: Option<String>,
    /// TAG: what separates one tag from the next in a value.
    pub separator: char,
    /// TAG: `Abc` and `abc` are different tags.
    pub case_sensitive: bool,
    pub with_suffix_trie: bool,
    pub index_empty: bool,
    pub index_missing: bool,
}

impl Default for FieldOptions {
    fn default() -> Self {
        Self {
            alias: None,
            sortable: false,
            unf: false,
            noindex: false,
            weight: 1.0,
            nostem: false,
            phonetic: None,
            separator: ',',
            case_sensitive: false,
            with_suffix_trie: false,
            index_empty: false,
            index_missing: false,
        }
    }
}

impl FieldOptions {
    /// Read the options that follow a field's type, from `args[*i]` on, and
    /// stop at the first word that is not one — the next field's name.
    ///
    /// An option is recognised only on a type it applies to. `WEIGHT` after a
    /// TAG field is therefore not consumed, and is reported by the caller as
    /// what it is: an option in the wrong place.
    pub fn consume(
        &mut self,
        field: &str,
        field_type: &FieldType,
        args: &[&[u8]],
        i: &mut usize,
    ) -> Result<(), String> {
        let text = matches!(field_type, FieldType::Text);
        let tag = matches!(field_type, FieldType::Tag);
        let vector = matches!(field_type, FieldType::Vector { .. });
        while let Some(word) = args.get(*i).and_then(|a| std::str::from_utf8(a).ok()) {
            let mut value = |what: &str| -> Result<String, String> {
                let value = args
                    .get(*i + 1)
                    .and_then(|a| std::str::from_utf8(a).ok())
                    .ok_or_else(|| format!("{what} of field `{field}` needs a value"))?;
                *i += 1;
                Ok(value.to_string())
            };
            match word.to_ascii_uppercase().as_str() {
                "SORTABLE" if !vector => {
                    self.sortable = true;
                    if args
                        .get(*i + 1)
                        .is_some_and(|a| a.eq_ignore_ascii_case(b"UNF"))
                    {
                        self.unf = true;
                        *i += 1;
                    }
                }
                "NOINDEX" if !vector => self.noindex = true,
                "INDEXMISSING" => self.index_missing = true,
                "INDEXEMPTY" if text || tag => self.index_empty = true,
                "WITHSUFFIXTRIE" if text || tag => self.with_suffix_trie = true,
                "WEIGHT" if text => {
                    let raw = value("WEIGHT")?;
                    self.weight = raw
                        .parse::<f64>()
                        .ok()
                        .filter(|w| w.is_finite() && *w >= 0.0)
                        .ok_or_else(|| format!("Invalid WEIGHT `{raw}` for field `{field}`"))?;
                }
                "NOSTEM" if text => self.nostem = true,
                "PHONETIC" if text => self.phonetic = Some(value("PHONETIC")?),
                "SEPARATOR" if tag => {
                    let raw = value("SEPARATOR")?;
                    let mut chars = raw.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => self.separator = c,
                        _ => {
                            return Err(format!(
                                "Tag separator of field `{field}` must be a single character"
                            ));
                        }
                    }
                }
                "CASESENSITIVE" if tag => self.case_sensitive = true,
                _ => break,
            }
            *i += 1;
        }
        Ok(())
    }

    /// The options as `FT.CREATE` would be given them — and as `FT.INFO`
    /// lists them, after the type.
    pub fn words(&self, field_type: &FieldType) -> Vec<String> {
        let mut out = Vec::new();
        match field_type {
            FieldType::Text => {
                out.push("WEIGHT".to_string());
                out.push(format_weight(self.weight));
                if self.nostem {
                    out.push("NOSTEM".into());
                }
                if let Some(matcher) = &self.phonetic {
                    out.push("PHONETIC".into());
                    out.push(matcher.clone());
                }
            }
            FieldType::Tag => {
                out.push("SEPARATOR".to_string());
                out.push(self.separator.to_string());
                if self.case_sensitive {
                    out.push("CASESENSITIVE".into());
                }
            }
            FieldType::Numeric
            | FieldType::Geo
            | FieldType::GeoShape { .. }
            | FieldType::Vector { .. } => {}
        }
        if self.with_suffix_trie {
            out.push("WITHSUFFIXTRIE".into());
        }
        if self.index_empty {
            out.push("INDEXEMPTY".into());
        }
        if self.index_missing {
            out.push("INDEXMISSING".into());
        }
        if self.sortable {
            out.push("SORTABLE".into());
            if self.unf {
                out.push("UNF".into());
            }
        }
        if self.noindex {
            out.push("NOINDEX".into());
        }
        out
    }
}

impl IndexDef {
    /// The `FT.CREATE` that makes this definition, for a node that lacks
    /// it: one added to a cluster after the index was created, say (see
    /// `cluster::search` and `cluster::migration`). Synonym groups are not
    /// part of it.
    pub fn create_args(&self) -> Vec<Vec<u8>> {
        let mut a: Vec<String> = vec![
            "FT.CREATE".into(),
            self.name.clone(),
            "ON".into(),
            match self.on {
                IndexOn::Hash => "HASH",
                IndexOn::Json => "JSON",
            }
            .into(),
        ];
        if !self.prefixes.is_empty() {
            a.push("PREFIX".into());
            a.push(self.prefixes.len().to_string());
            a.extend(self.prefixes.iter().cloned());
        }
        a.extend(self.language.words());
        if let Some(words) = &self.stopwords {
            a.push("STOPWORDS".into());
            a.push(words.len().to_string());
            a.extend(words.iter().cloned());
        }
        if self.default_score != 1.0 {
            a.push("SCORE".into());
            a.push(self.default_score.to_string());
        }
        if let Some(field) = &self.score_field {
            a.push("SCORE_FIELD".into());
            a.push(field.clone());
        }
        if self.nofreqs {
            a.push("NOFREQS".into());
        }
        if let Some(filter) = &self.filter {
            a.push("FILTER".into());
            a.push(filter.clone());
        }
        a.push("SCHEMA".into());
        for field in &self.fields {
            a.push(field.name.clone());
            if let Some(alias) = &field.options.alias {
                a.push("AS".into());
                a.push(alias.clone());
            }
            a.push(field.type_name().into());
            if let FieldType::GeoShape { flat } = field.field_type {
                a.push(if flat { "FLAT" } else { "SPHERICAL" }.into());
            }
            if let FieldType::Vector {
                algo,
                dim,
                metric,
                data_type,
            } = &field.field_type
            {
                let mut attrs: Vec<String> = vec![
                    "TYPE".into(),
                    data_type.name().into(),
                    "DIM".into(),
                    dim.to_string(),
                    "DISTANCE_METRIC".into(),
                    match metric {
                        DistanceMetric::L2 => "L2",
                        DistanceMetric::Cosine => "COSINE",
                        DistanceMetric::InnerProduct => "IP",
                    }
                    .into(),
                ];
                match algo {
                    VectorAlgo::Flat => a.push("FLAT".into()),
                    VectorAlgo::Hnsw {
                        m,
                        ef_construction,
                        ef_runtime,
                    } => {
                        a.push("HNSW".into());
                        attrs.extend([
                            "M".into(),
                            m.to_string(),
                            "EF_CONSTRUCTION".into(),
                            ef_construction.to_string(),
                            "EF_RUNTIME".into(),
                            ef_runtime.to_string(),
                        ]);
                    }
                }
                a.push(attrs.len().to_string());
                a.extend(attrs);
            }
            a.extend(field.options.words(&field.field_type));
        }
        a.into_iter().map(String::into_bytes).collect()
    }
}

fn format_weight(weight: f64) -> String {
    if weight.fract() == 0.0 {
        format!("{}", weight as i64)
    } else {
        weight.to_string()
    }
}

/// Words that belong after a field's type, and the types they belong to.
/// Used to explain a schema that has one in the wrong place.
pub fn field_option_owner(word: &str) -> Option<&'static str> {
    match word.to_ascii_uppercase().as_str() {
        "WEIGHT" | "NOSTEM" | "PHONETIC" => Some("TEXT"),
        "SEPARATOR" | "CASESENSITIVE" => Some("TAG"),
        "SORTABLE" | "UNF" | "NOINDEX" => Some("TEXT, TAG and NUMERIC"),
        "WITHSUFFIXTRIE" | "INDEXEMPTY" => Some("TEXT and TAG"),
        "INDEXMISSING" => Some("every type of"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexOn {
    Hash,
    Json,
}

/// Holds the live index data — either FLAT (brute force) or HNSW (graph).
#[derive(Debug, Clone)]
pub enum LiveIndex {
    Flat(Arc<VectorIndex>),
    Hnsw(Arc<HnswIndex>),
}

/// A synonym group: a set of terms that are treated as equivalent during search.
/// Key = group ID (string), Value = set of synonym terms.
pub type SynonymGroups = AHashMap<String, Vec<String>>;

/// What separates one word from the next, in a document and in a query —
/// Redis's default separators. Everything else, `_` included, is part of a
/// word.
#[inline]
pub(crate) fn is_token_separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            ',' | '.'
                | '/'
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | ':'
                | ';'
                | '\\'
                | '~'
                | '!'
                | '@'
                | '#'
                | '$'
                | '%'
                | '^'
                | '&'
                | '*'
                | '-'
                | '='
                | '+'
                | '|'
                | '\''
                | '`'
                | '"'
                | '<'
                | '>'
                | '?'
        )
}

/// The words of a text: split at separators, lower-cased.
///
/// One place that defines "what is a word" — used for indexing, for matching
/// and for spell-checking, so that they always agree.
///
/// It used to split at whitespace only and then drop the punctuation, which
/// made `wi-fi` the word `wifi` and `red,green` the word `redgreen`: a search
/// for `green` found nothing. Punctuation separates words, as in Redis.
///
/// A backslash makes the character after it part of the word, separator or
/// not, and is itself dropped: `users\.u_1` is the one word `users.u_1`, in a
/// document as in a query, as in Redis. LangGraph's store keeps namespaces
/// apart this way; splitting there made a namespace match the ones under it.
pub fn tokenize_for_vocab(text: &str) -> impl Iterator<Item = String> + '_ {
    // Most text has no backslash: it is split as it always was, at the cost
    // tokenizing had before escapes were read. Looking for one is a byte
    // search over the text.
    if text.contains('\\') {
        Words::Escaped(text)
    } else {
        Words::Plain(
            text.split(is_token_separator)
                .filter(|word| !word.is_empty())
                .map(str::to_lowercase),
        )
    }
}

/// The words of a text, for [`tokenize_for_vocab`]. `Plain` is the split a
/// text without a backslash has always had; it keeps the separator test a
/// function the compiler inlines, as a `fn` pointer would not.
enum Words<'a, P> {
    Plain(P),
    /// What is left of a text that has a backslash in it.
    Escaped(&'a str),
}

impl<P: Iterator<Item = String>> Iterator for Words<'_, P> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        match self {
            Words::Plain(words) => words.next(),
            Words::Escaped(rest) => loop {
                // A word starts at the first character that is not a
                // separator, or at a backslash, which escapes what follows.
                let start = rest.find(|c| c == '\\' || !is_token_separator(c))?;
                let text = &rest[start..];
                let mut word = String::new();
                let mut chars = text.char_indices();
                let mut end = text.len();
                while let Some((i, c)) = chars.next() {
                    if c == '\\' {
                        word.extend(chars.next().map(|(_, escaped)| escaped));
                    } else if is_token_separator(c) {
                        end = i;
                        break;
                    } else {
                        word.push(c);
                    }
                }
                *rest = &text[end..];
                if !word.is_empty() {
                    return Some(word.to_lowercase());
                }
            },
        }
    }
}

/// Returns true if the token is a common English stopword that should not
/// be indexed or matched. Stopwords are never added to the inverted index,
/// vocab, or BM25 stats — querying for them returns no results rather than
/// matching everything.
///
/// List matches Redis's default English stopword set.
pub fn is_stopword(tok: &str) -> bool {
    matches!(
        tok,
        "a" | "an"
            | "and"
            | "are"
            | "as"
            | "at"
            | "be"
            | "but"
            | "by"
            | "for"
            | "if"
            | "in"
            | "into"
            | "is"
            | "it"
            | "no"
            | "not"
            | "of"
            | "on"
            | "or"
            | "such"
            | "that"
            | "the"
            | "their"
            | "then"
            | "there"
            | "these"
            | "they"
            | "this"
            | "to"
            | "was"
            | "will"
            | "with"
    )
}

#[derive(Debug, Clone)]
pub struct IndexDef {
    pub name: String,
    /// Which logical database (0-based) this index applies to.
    pub db_index: usize,
    pub on: IndexOn,
    pub prefixes: Vec<String>,
    pub fields: Vec<SchemaField>,
    /// Live index data for each VECTOR field, keyed by field name.
    /// A schema can declare multiple VECTOR fields; each one gets its own
    /// FLAT or HNSW structure here. Non-vector fields (TEXT/TAG/NUMERIC)
    /// are evaluated at scan time and don't appear in this map.
    pub indexes: AHashMap<String, LiveIndex>,
    /// `STOPWORDS n word…` of `FT.CREATE`: the words this index does not
    /// index. `None` is the default list; an empty list is "none at all".
    pub stopwords: Option<Arc<Vec<String>>>,
    pub synonyms: SynonymGroups,
    /// `LANGUAGE` and `LANGUAGE_FIELD`: what TEXT fields are stemmed in.
    pub language: stem::LanguageOptions,
    /// `SCORE`: the score a document has when `SCORE_FIELD` names no field
    /// it holds, and when the index names no field at all.
    pub default_score: f64,
    /// `SCORE_FIELD`: the document field whose number multiplies its
    /// relevance. A document without it scores [`IndexDef::default_score`].
    pub score_field: Option<String>,
    /// `NOFREQS`: a word counts once in a document however often it is in it,
    /// when relevance is worked out. What the TEXT index holds is unchanged.
    pub nofreqs: bool,
    /// `FILTER <expr>`: index-time filter expression restricting which
    /// documents are included in this index.
    pub filter: Option<String>,
    /// Parsed AST of [`IndexDef::filter`]. The inner `None` is a filter that
    /// does not read ([`unreadable_filter`]): it accepts no document.
    pub filter_expr: Option<Arc<Option<crate::commands::expr::Expr>>>,
    /// Keeps [`FILTERED_ANYWHERE`] in sync with the number of live filtered indexes.
    #[allow(dead_code)]
    filter_count: Option<Arc<FilterCount>>,
    /// With `LANGUAGE_FIELD`: the documents whose words were stemmed in a
    /// language other than the index's, and that language. For a write of
    /// some fields of a hash that leaves its language field as it was.
    pub doc_languages: Arc<RwLock<AHashMap<String, stem::Language>>>,
    /// The TEXT fields' inverted and forward index, and their BM25
    /// statistics, in terms of the document ids of [`IndexDef::postings`]
    /// (see [`text`]). Every document of an index with a TEXT field has an
    /// id, whether or not the index has a TAG or NUMERIC field.
    pub text: Arc<RwLock<text::TextIndex>>,
    /// The TAG and NUMERIC postings, and the document ids they are kept in
    /// (see [`postings`]). For an index with no TAG or NUMERIC field, only
    /// the ids, and only if it has a TEXT field.
    pub postings: postings::SharedPostings,
    /// Which keys the documents of an index that gives them no ids
    /// ([`IndexDef::gives_ids`]) are under: how it knows how many it holds
    /// (see [`doc_keys`]).
    pub docs: Arc<doc_keys::DocKeys>,
    /// The documents left out of the index because a field's value could
    /// not be indexed (a GEO field that holds no point, #1004), and the
    /// indexing failures counted, for FT.INFO.
    pub refusals: Arc<Refusals>,
    /// Made with `SKIPINITIALSCAN`: a document its prefixes cover may be one
    /// it has not met (see [`IndexDef::lacks`]). Not kept in a snapshot: a
    /// load indexes every document.
    pub skipped_scan: bool,
    /// Whether the schema has a GEO field: the only kind that refuses a
    /// document. Without one, a write pays one branch for refusals.
    pub has_geo: bool,
    /// Whether the schema has a GEOSHAPE field (#1096), whose values are
    /// parsed before the postings are written (see `index_fields`). On JSON
    /// one refuses a document that holds no string there, as in Redis.
    pub has_shape: bool,
}

/// Documents left out, over every index: while there are none, a write of
/// some fields of a hash looks at no index's refusals
/// (`refused_given_geo`).
static REFUSED_ANYWHERE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Number of live indexes created with `FILTER`: while 0, partial hash
/// writes never inspect `store` for missing filter fields.
static FILTERED_ANYWHERE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Debug)]
struct FilterCount;

impl FilterCount {
    fn new() -> Arc<Self> {
        FILTERED_ANYWHERE.fetch_add(1, std::sync::atomic::Ordering::Release);
        Arc::new(Self)
    }
}

impl Drop for FilterCount {
    fn drop(&mut self) {
        FILTERED_ANYWHERE.fetch_sub(1, std::sync::atomic::Ordering::Release);
    }
}

/// What [`IndexDef::refusals`] keeps. As Redis 8.10 counts them: each write
/// of a document that is refused is a failure, the document's first and
/// every one after, until a write makes it one the index can hold.
#[derive(Debug, Default)]
pub struct Refusals {
    /// By key, why the document is left out.
    keys: parking_lot::Mutex<AHashMap<String, String>>,
    /// How many keys `keys` holds, read without its lock: while it is 0,
    /// [`Refusals::refused`] takes no lock.
    count: std::sync::atomic::AtomicUsize,
    failures: std::sync::atomic::AtomicU64,
    /// The last failure's error and key.
    last: parking_lot::Mutex<Option<(String, String)>>,
    /// Whether a walk of the index has met a document it could not read from disk,
    /// if only for a while: there may be some the index lacks.
    any_unread: std::sync::atomic::AtomicBool,
    /// Those it could not read at all ([`Refusals::unread`]).
    unread: parking_lot::Mutex<ahash::AHashSet<String>>,
}

impl Refusals {
    /// Whether the document at `key` is left out.
    #[inline]
    pub fn refused(&self, key: &str) -> bool {
        // A key's writes are ordered by its write order, so a refusal of
        // this key happened before, or happens after, this read of it.
        if self.count.load(std::sync::atomic::Ordering::Acquire) == 0 {
            return false;
        }
        self.keys.lock().contains_key(key)
    }

    /// Whether no document is left out.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many documents are left out.
    pub fn len(&self) -> usize {
        self.count.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The bytes the keys left out take, for FT.INFO's sizes.
    pub fn bytes(&self) -> usize {
        if self.is_empty() {
            return 0;
        }
        let keys = self.keys.lock();
        keys.capacity() * (std::mem::size_of::<(String, String)>() + 1)
            + keys
                .iter()
                .map(|(k, why)| k.capacity() + why.capacity())
                .sum::<usize>()
    }

    /// A write of the document at `key` whose GEOSHAPE value could not be
    /// read, for `why`: a failure, counted, as Redis 8.10 counts it. The
    /// document stays in the index, without a shape in that field.
    pub fn fail(&self, key: &str, why: String) {
        self.failures
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *self.last.lock() = Some((why, key.to_string()));
    }

    /// A write of only some fields of the document at `key`, which is left
    /// out: refused again, for the reason it was.
    pub fn refuse_again(&self, key: &str) {
        let why = self.keys.lock().get(key).cloned();
        if let Some(why) = why {
            self.refuse(key, why);
        }
    }

    /// A write of the document at `key` was refused, for `why`.
    pub fn refuse(&self, key: &str, why: String) {
        if self
            .keys
            .lock()
            .insert(key.to_string(), why.clone())
            .is_none()
        {
            self.count
                .fetch_add(1, std::sync::atomic::Ordering::Release);
            REFUSED_ANYWHERE.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        self.failures
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *self.last.lock() = Some((why, key.to_string()));
    }

    /// The document at `key` could not be read from disk when the index was made,
    /// for `why`: a failure, and one the index has not met until its next write
    /// ([`IndexDef::lacks`]).
    fn unread(&self, key: &str, why: String) {
        self.unread.lock().insert(key.to_string());
        self.fail(key, why);
    }

    /// Whether the document at `key` was [`Refusals::unread`], which it is no
    /// longer.
    fn read_at_last(&self, key: &str) -> bool {
        self.any_unread.load(std::sync::atomic::Ordering::Acquire) && self.unread.lock().remove(key)
    }

    /// The document at `key` is indexed, or gone: no longer left out.
    pub fn admit(&self, key: &str) {
        if self.is_empty() {
            return;
        }
        if self.keys.lock().remove(key).is_some() {
            self.count
                .fetch_sub(1, std::sync::atomic::Ordering::Release);
            REFUSED_ANYWHERE.fetch_sub(1, std::sync::atomic::Ordering::Release);
        }
    }

    /// The failures counted, and the last one's error and key.
    pub fn report(&self) -> (u64, Option<(String, String)>) {
        (
            self.failures.load(std::sync::atomic::Ordering::Relaxed),
            self.last.lock().clone(),
        )
    }
}

impl Drop for Refusals {
    /// The index is gone: its documents are no longer left out anywhere.
    fn drop(&mut self) {
        let n = *self.count.get_mut();
        if n > 0 {
            REFUSED_ANYWHERE.fetch_sub(n, std::sync::atomic::Ordering::Release);
        }
    }
}

impl IndexDef {
    /// The indexed TEXT fields, in the schema's order: a field's place among
    /// them is its number in [`IndexDef::text`].
    pub fn text_fields(&self) -> impl Iterator<Item = &SchemaField> {
        self.fields
            .iter()
            .filter(|f| matches!(f.field_type, FieldType::Text) && !f.options.noindex)
    }

    /// The number of TEXT field `name` in [`IndexDef::text`]: `None` if it
    /// is not an indexed TEXT field.
    pub fn text_field(&self, name: &str) -> Option<u16> {
        self.text_fields()
            .position(|f| f.name == name)
            .map(|i| i as u16)
    }

    /// By TEXT field number: what an occurrence of a word there counts, its
    /// `WEIGHT`, truncated, and at least 1 (RediSearch's frequencies are
    /// whole numbers).
    pub fn text_units(&self) -> Vec<u32> {
        self.text_fields()
            .map(|f| (f.options.weight as u32).max(1))
            .collect()
    }

    /// Whether the index gives its documents ids: it has a TEXT, TAG or
    /// NUMERIC field.
    #[inline]
    pub fn gives_ids(&self) -> bool {
        self.fields.iter().any(|f| match f.field_type {
            FieldType::Tag | FieldType::Numeric | FieldType::Geo | FieldType::GeoShape { .. } => {
                true
            }
            FieldType::Text => !f.options.noindex,
            _ => false,
        })
    }

    /// Whether there may be documents the index has not met ([`IndexDef::lacks`]).
    #[inline]
    pub fn may_lack(&self) -> bool {
        self.skipped_scan
            || self
                .refusals
                .any_unread
                .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Whether the document at `key` is one the index has not met: there
    /// before an `FT.CREATE ... SKIPINITIALSCAN`, or not to be read from disk
    /// when the index was made, and not written since. No
    /// query finds it, and its first write indexes the whole of it. A
    /// document whose write is queued counts as not met until the queue is
    /// applied ([`postings::PostingsLock::read`] applies it).
    #[inline]
    pub fn lacks(&self, key: &str) -> bool {
        self.may_lack()
            && if self.gives_ids() {
                self.postings.peek().id(key).is_none()
            } else {
                !self.docs.contains(key)
            }
    }

    /// How many documents the index holds: the ids it has given out, or
    /// the keys it has kept ([`IndexDef::docs`]). With `served`, those in
    /// the cluster hash slots it has a bit for
    /// (`cluster::search::served_slots`).
    pub fn count_docs(&self, served: Option<&[u64]>) -> usize {
        if !self.gives_ids() {
            return match served {
                None => self.docs.len(),
                Some(served) => self.docs.len_in(served),
            };
        }
        let postings = self.postings.read();
        match served {
            None => postings.len(),
            Some(served) => postings
                .live()
                .iter()
                .filter(|&id| {
                    let slot = postings.slot(id) as usize;
                    served[slot / 64] & (1 << (slot % 64)) != 0
                })
                .count(),
        }
    }

    /// Make what the TEXT fields numbered in `changes` of document `doc` hold
    /// the words given, stopwords already left out, each followed by its stem
    /// if it has one (`stem::index_words`): the inverted index, the
    /// vocabulary and the BM25 statistics become what they would be had the
    /// document always held them.
    pub fn write_text(&self, doc: u32, changes: &[(u16, Vec<String>)]) {
        if changes.is_empty() {
            return;
        }
        let units = self.text_units();
        self.text.write().set(doc, changes, |f| {
            units.get(f as usize).copied().unwrap_or(1)
        });
    }

    /// The TEXT index's part of a write, run by the postings with the
    /// document's id, under their lock (see [`postings::WithId`]): what
    /// [`IndexDef::write_text`] does with `changes`, after the fields
    /// numbered in `restemmed` (with whether they stem) are stemmed again
    /// in `language` from the words they hold. `None` if there is nothing
    /// to do.
    fn text_write(
        &self,
        mut changes: Vec<(u16, Vec<String>)>,
        restemmed: Vec<(u16, bool, bool)>,
        language: stem::Language,
    ) -> Option<postings::WithId> {
        if changes.is_empty() && restemmed.is_empty() {
            return None;
        }
        let text = Arc::clone(&self.text);
        let units = self.text_units();
        Some(Box::new(move |_, doc| {
            let mut text = text.write();
            for (number, stems, phonetic) in restemmed {
                if let Some(tokens) = restem(&text, doc, number, stems, phonetic, language) {
                    changes.push((number, tokens));
                }
            }
            if !changes.is_empty() {
                text.set(doc, &changes, |f| {
                    units.get(f as usize).copied().unwrap_or(1)
                });
            }
        }))
    }

    /// The TEXT index's part of a removal: take out everything the
    /// document's TEXT fields put in, by the postings, under their lock,
    /// before its id is given back (see [`postings::WithId`]).
    fn text_removal(&self) -> Option<postings::WithId> {
        self.text_fields().next()?;
        let text = Arc::clone(&self.text);
        let units = self.text_units();
        Some(Box::new(move |_, doc| {
            text.write()
                .remove(doc, |f| units.get(f as usize).copied().unwrap_or(1));
        }))
    }

    /// The document at `key` is gone: forget the language it was in.
    fn forget_language(&self, key: &str) {
        if self.language.field.is_some() {
            self.doc_languages.write().remove(key);
        }
    }

    /// The language the words of the document at `key` are stemmed in, for a
    /// write of `fields` (all of the document's if `whole`): the one its
    /// language field names, or for a write that leaves that field as it
    /// was, the one it had. Kept for the next write.
    fn doc_language(
        &self,
        key: &str,
        fields: &[(String, Arc<[u8]>)],
        whole: bool,
    ) -> stem::Language {
        let Some(name) = &self.language.field else {
            return self.language.language;
        };
        let given = fields.iter().find(|(n, _)| n == name).map(|(_, v)| &**v);
        if given.is_none() && !whole {
            return self
                .doc_languages
                .read()
                .get(key)
                .copied()
                .unwrap_or(self.language.language);
        }
        let language = self.language.of(given);
        let mut languages = self.doc_languages.write();
        if language == self.language.language {
            languages.remove(key);
        } else {
            languages.insert(key.to_string(), language);
        }
        language
    }

    /// The language of the document at `key`, whose fields are all of `doc`.
    fn language_of(&self, key: &str, doc: &Fields) -> stem::Language {
        let Some(name) = &self.language.field else {
            return self.language.language;
        };
        let language = self.language.of(doc.get_bytes(name.as_str()));
        let mut languages = self.doc_languages.write();
        if language == self.language.language {
            languages.remove(key);
        } else {
            languages.insert(key.to_string(), language);
        }
        language
    }

    /// Whether the index has a TAG, NUMERIC or GEOSHAPE field: whether it
    /// keeps postings a query reads (see [`postings`]).
    #[inline]
    pub fn keeps_postings(&self) -> bool {
        self.fields.iter().any(|f| {
            matches!(
                f.field_type,
                FieldType::Tag | FieldType::Numeric | FieldType::GeoShape { .. }
            )
        })
    }

    /// Whether a write's values may keep its document out of the index: a
    /// GEO field's, or on JSON a GEOSHAPE field's (see `refusal`).
    #[inline]
    pub fn refuses(&self) -> bool {
        self.has_geo || (self.has_shape && matches!(self.on, IndexOn::Json))
    }

    /// Whether `key` is under one of the index's prefixes.
    #[inline]
    pub fn covers(&self, key: &[u8]) -> bool {
        self.prefixes.is_empty() || self.prefixes.iter().any(|p| key.starts_with(p.as_bytes()))
    }

    /// Whether `token` is one of this index's stopwords.
    pub fn is_stopword(&self, token: &str) -> bool {
        match &self.stopwords {
            Some(words) => words.iter().any(|w| w == token),
            None => is_stopword(token),
        }
    }

    /// The field queries know as `attribute` — by the name given with `AS`,
    /// or its own if it has none.
    pub fn field_by_attribute(&self, attribute: &str) -> Option<&SchemaField> {
        self.fields.iter().find(|f| f.attribute() == attribute)
    }

    /// All VECTOR fields declared in the schema, in declaration order.
    /// Use this when you need to iterate over every vector field — for
    /// indexing, unindexing, info dumps, and so on.
    pub fn vector_fields(&self) -> impl Iterator<Item = &SchemaField> {
        self.fields
            .iter()
            .filter(|f| matches!(f.field_type, FieldType::Vector { .. }))
    }

    /// Look up a specific VECTOR field by name. Returns None if there's no
    /// such field, or if the field exists but isn't a VECTOR type.
    pub fn vector_field_by_name(&self, name: &str) -> Option<&SchemaField> {
        self.fields
            .iter()
            .find(|f| f.name == name && matches!(f.field_type, FieldType::Vector { .. }))
    }

    /// Deprecated. Returns the first VECTOR field. Kept temporarily for
    /// callsites that haven't been ported to multi-vector. New code should
    /// use `vector_fields()` or `vector_field_by_name()`.
    #[deprecated(note = "use vector_fields() or vector_field_by_name() instead")]
    pub fn vector_field(&self) -> Option<&SchemaField> {
        self.vector_fields().next()
    }
}
/// The search indexes of a store, and their aliases, by name.
pub type IndexStore = Arc<Indexes>;

/// How many stores of this process may have an index: those whose
/// [`Indexes::none`] is false. What the store asks, with a shard held,
/// before it notes a document that left ([`documents_left`]): with no index
/// anywhere there is nothing to take it out of, and a write pays nothing.
/// Raised with `any`, before anything is added: a write that finds none has
/// the shard before the walk of a new index reads it, and the walk finds
/// what the write left there.
static STORES_INDEXED: AtomicUsize = AtomicUsize::new(0);

/// Whether no store has an index ([`STORES_INDEXED`]).
#[inline]
pub(crate) fn none_anywhere() -> bool {
    STORES_INDEXED.load(Acquire) == 0
}

/// `any` becomes true, counted in [`STORES_INDEXED`]. With `map` held to
/// change.
fn raise(any: &AtomicBool) {
    if !any.swap(true, std::sync::atomic::Ordering::SeqCst) {
        STORES_INDEXED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// [`IndexStore`]: the indexes behind their lock, and whether there may be
/// any, which a write can ask without the lock ([`Indexes::none`]).
///
/// Every `HSET` used to ask the lock whether it had an index to bring up to
/// date, twice (`handler::atomic_under_its_shard`, [`maybe_index`]). A
/// shared lock taken is a write to the lock's cache line, and every worker
/// took the one lock, so that line went from core to core with each write
/// of a hash: `HSET` at pipeline 16 lost 10% of its rate on 14 workers, as
/// much or as little as where the allocator put the lock decided (#544).
/// With no index, as nearly always, a write now loads a line that nothing
/// writes to.
///
/// [`Indexes::write`] makes [`Indexes::none`] false while it holds the
/// lock, and true again before it lets go if the map is empty then. A
/// write that finds it true is ordered before the holder of the lock as
/// one that took the shared lock before it would be: what the holder does
/// to the keyspace after taking the lock (a new index's backfill, under
/// the shards' locks) sees that write's key.
///
/// That orders the write's question before the holder, not the write. A
/// hash write that finds no index takes its key's order shared, beside the
/// other writes of the key (`handler::atomic_under_its_shard`), and brings
/// the indexes up to date after it has let go of the shard: one that asked
/// before an `FT.CREATE` added its index, and wrote after the walk had read
/// the key, indexed its own fields beside another such write, and the index
/// could keep the earlier one's (#570). So the first index is added with
/// [`Indexes::write_to_add`], which makes `none` false and waits out every
/// write that holds a key's order before it adds anything; and a hash write
/// that took its key's order shared asks again once it holds it
/// (`handler::ask_again_for_an_index`), and takes it whole if the answer has
/// changed.
#[derive(Default)]
pub struct Indexes {
    /// Whether the map may have anything in it. On a cache line of its own.
    any: OwnLine,
    map: RwLock<AHashMap<String, IndexDef>>,
    /// How many [`Indexes::write_to_add`] are waiting out the writes that
    /// found no index: `any` stays true while there are any. Changed, and
    /// read, with `map` held to change.
    raising: AtomicUsize,
    /// The drops of indexes that ran here lately, in a cluster, oldest first:
    /// when, of what, and the drop's id. Taken last.
    dropped: parking_lot::Mutex<std::collections::VecDeque<(std::time::Instant, String, u64)>>,
}

/// For how long a drop that ran here is held against a definition from a node
/// that has not heard of it: longer than another master takes to hear.
const DROP_HOLDS: std::time::Duration = std::time::Duration::from_secs(20);
/// The same for [`DROP_UNKNOWN`], of which nobody can say that it has heard.
const DROP_UNKNOWN_HOLDS: std::time::Duration = std::time::Duration::from_secs(2);
/// For how long a node can say that it has heard of a drop. A node that heard
/// of it later holds it for longer, by the time it was under way.
const DROP_KEPT: std::time::Duration = std::time::Duration::from_secs(60);
const DROPS_MOST: usize = 10_000;
/// How many drops of one index are held against a definition, and how many a
/// node says it has heard of.
const DROPS_HELD: usize = 32;
const DROPS_SAID: usize = 64;
/// The id of a drop that came without one (from an earlier release).
pub const DROP_UNKNOWN: u64 = 0;

#[derive(Default)]
#[repr(align(128))]
struct OwnLine(AtomicBool);

impl Indexes {
    /// The drop `id` of `name` (`FT.DROPINDEX`) runs here: the same id on every
    /// master. See [`Self::dropped_unheard`].
    pub fn note_dropped(&self, name: &str, id: u64) {
        let mut dropped = self.dropped.lock();
        while dropped.len() >= DROPS_MOST
            || dropped
                .front()
                .is_some_and(|(at, _, _)| at.elapsed() >= DROP_KEPT)
        {
            dropped.pop_front();
        }
        dropped.push_back((std::time::Instant::now(), name.to_string(), id));
    }

    /// The drops of `name` that ran here lately. Read with the indexes held: an
    /// index of that name there is was created after them.
    pub fn drops_of(&self, name: &str) -> Vec<u64> {
        self.dropped
            .lock()
            .iter()
            .rev()
            .filter(|(_, other, id)| other == name && *id != DROP_UNKNOWN)
            .take(DROPS_SAID)
            .map(|(_, _, id)| *id)
            .collect()
    }

    /// Whether a drop of `name` ran here lately that is not one of `heard`.
    /// Another master gives this node the definition of an index it lacks
    /// (`cluster::ddl::give`), and says which drops it has heard of
    /// ([`Self::drops_of`]). If it has heard of them all, its index was created
    /// after them; if not, it may be the one dropped. Asked, and `note_dropped`
    /// told, with the indexes held to change, so that the one or the other is
    /// first.
    pub fn dropped_unheard(&self, name: &str, heard: &[u64]) -> bool {
        self.dropped
            .lock()
            .iter()
            .rev()
            .filter(|(_, other, _)| other == name)
            .take(DROPS_HELD)
            .any(|(at, _, id)| match *id {
                DROP_UNKNOWN => at.elapsed() < DROP_UNKNOWN_HOLDS,
                id => at.elapsed() < DROP_HOLDS && !heard.contains(&id),
            })
    }

    /// The indexes, shared.
    #[inline]
    pub fn read(&self) -> parking_lot::RwLockReadGuard<'_, AHashMap<String, IndexDef>> {
        self.map.read()
    }

    /// The indexes, to change.
    pub fn write(&self) -> IndexesWriteGuard<'_> {
        let map = self.map.write();
        raise(&self.any.0);
        IndexesWriteGuard {
            map,
            any: &self.any.0,
            raising: &self.raising,
        }
    }

    /// The indexes, to add one to: [`Indexes::write`], and, when there is
    /// none, once every write that may have found none has finished (#570).
    ///
    /// `none` is made false first, and stays false; then each key's write
    /// order is taken whole and let go of (`write_order::barrier`), with the
    /// lock let go of meanwhile, since a write that holds an order may be
    /// waiting to read the indexes. A write that held an order shared then
    /// has finished, before anything was added: it falls before the new
    /// index, whose walk finds what it wrote. One that takes an order after
    /// the barrier has passed it finds `none` false, and takes it whole.
    ///
    /// Not with the command gate held alone (a transaction, or a script run
    /// alone): no other command runs then, and every one that runs after
    /// asks after it.
    ///
    /// Refused ([`FIRST_INDEX_BESIDE_OTHERS`]) in a script that runs beside
    /// others (`tag_locks`): other commands run meanwhile, and the barrier
    /// cannot, since the script holds its keys' order. With an index there
    /// already, nothing has to be waited out, and it is not refused.
    pub fn write_to_add(&self) -> Result<IndexesWriteGuard<'_>, &'static str> {
        let mut map = self.map.write();
        let first = map.is_empty() && !crate::command_gate::alone_on_this_thread();
        if first && (crate::tag_locks::beside_others() || crate::write_order::holds_stripes()) {
            return Err(FIRST_INDEX_BESIDE_OTHERS);
        }
        raise(&self.any.0);
        if first {
            self.raising.fetch_add(1, Relaxed);
            drop(map);
            crate::write_order::barrier();
            map = self.map.write();
            self.raising.fetch_sub(1, Relaxed);
        }
        Ok(IndexesWriteGuard {
            map,
            any: &self.any.0,
            raising: &self.raising,
        })
    }

    /// Whether there is no index, nor alias, without taking the lock: what
    /// a write asks before it looks for indexes to bring up to date.
    #[inline]
    pub fn none(&self) -> bool {
        !self.any.0.load(Acquire)
    }
}

/// [`Indexes::write_to_add`]'s refusal.
pub const FIRST_INDEX_BESIDE_OTHERS: &str = "ERR the first search index cannot be created \
     from a script that runs beside other scripts (lua-parallel-scripts): create it outside \
     the script";

/// [`Indexes::write`]'s hold of the lock.
pub struct IndexesWriteGuard<'a> {
    map: parking_lot::RwLockWriteGuard<'a, AHashMap<String, IndexDef>>,
    any: &'a AtomicBool,
    raising: &'a AtomicUsize,
}

impl std::ops::Deref for IndexesWriteGuard<'_> {
    type Target = AHashMap<String, IndexDef>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl std::ops::DerefMut for IndexesWriteGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.map
    }
}

impl Drop for IndexesWriteGuard<'_> {
    fn drop(&mut self) {
        // Before the lock is let go of (`map` is dropped after this).
        let any = !self.map.is_empty() || self.raising.load(Relaxed) > 0;
        if self.any.swap(any, std::sync::atomic::Ordering::SeqCst) && !any {
            STORES_INDEXED.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

impl Drop for Indexes {
    fn drop(&mut self) {
        if *self.any.0.get_mut() {
            STORES_INDEXED.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

// ── Aliases ──────────────────────────────────────────────────────────────────
//
// An alias is an entry in the index store whose key is the alias and whose
// `name` is the index it stands for. The entry carries no schema and no index
// data — it is a name, resolved to the real index before a command runs (see
// `commands::vector::handle`).
//
// Aliases used to be full copies of the index definition. The copy shared the
// index's data through `Arc`s but was indexed into as if it were a second
// index, so every document counted twice toward the corpus statistics BM25
// scores with; it kept its own stale schema after `FT.ALTER`; it held the old
// graph alive after a compaction replaced it; it was listed by `FT._LIST` and
// survived `FT.DROPINDEX`; and it was written to snapshots as a second index
// of the same name, so the alias itself did not survive a restart.

/// Whether the entry stored under `key` is an alias rather than an index.
#[inline]
pub fn is_alias(key: &str, def: &IndexDef) -> bool {
    key != def.name
}

/// The names of the indexes, without their aliases.
pub fn index_names(index_store: &IndexStore) -> Vec<String> {
    index_store
        .read()
        .iter()
        .filter(|(name, def)| !is_alias(name, def))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The index `name` refers to — itself, or the index it is an alias of.
pub fn resolve_index_name(store: &AHashMap<String, IndexDef>, name: &str) -> Option<String> {
    let def = store.get(name)?;
    // An alias whose index has since gone resolves to nothing.
    store.contains_key(&def.name).then(|| def.name.clone())
}

/// The index `name` is an alias of — `None` if it is an index itself, or
/// nothing at all. Allocation-free for the common case of a real index name.
pub fn alias_target(store: &AHashMap<String, IndexDef>, name: &str) -> Option<String> {
    let def = store.get(name)?;
    (is_alias(name, def) && store.contains_key(&def.name)).then(|| def.name.clone())
}

/// The aliases of `index`, sorted.
pub fn index_aliases(store: &AHashMap<String, IndexDef>, index: &str) -> Vec<String> {
    let mut aliases: Vec<String> = store
        .iter()
        .filter(|(key, def)| def.name == index && is_alias(key, def))
        .map(|(key, _)| key.clone())
        .collect();
    aliases.sort_unstable();
    aliases
}

/// Point `alias` at `index`, replacing whatever `alias` pointed at before.
/// The caller has checked that `index` exists and that `alias` is not itself
/// an index.
pub fn set_alias(store: &mut AHashMap<String, IndexDef>, alias: &str, index: &IndexDef) {
    let marker = IndexSchema {
        name: index.name.clone(),
        db_index: index.db_index,
        on: index.on.clone(),
        prefixes: Vec::new(),
        fields: Vec::new(),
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
    store.insert(alias.to_string(), marker);
}

/// Remove `index` and every alias of it. False if there is no such index.
pub fn remove_index(store: &mut AHashMap<String, IndexDef>, index: &str) -> bool {
    if store.get(index).is_none_or(|def| is_alias(index, def)) {
        return false;
    }
    store.retain(|_, def| def.name != index);
    true
}

pub fn new_index_store() -> IndexStore {
    Arc::new(Indexes::default())
}

/// Drop every search index, including HNSW/FLAT graphs, inverted indexes,
/// vocab, and aliases. Redis Stack does this on `FLUSHALL`; KiviDB stores
/// indexes outside the key HashMaps, so flushing keys alone leaves the
/// graphs resident (the 1.36 GB "empty after vector bench" case).
pub fn drop_all_indexes(index_store: &IndexStore) -> usize {
    let mut g = index_store.write();
    let n = g.len();
    *g = AHashMap::new();
    n
}

/// Drop indexes whose schema was created in `db_index`. Used by `FLUSHDB`.
pub fn drop_indexes_for_db(index_store: &IndexStore, db_index: usize) -> usize {
    let mut g = index_store.write();
    let before = g.len();
    g.retain(|_, def| def.db_index != db_index);
    before - g.len()
}

/// Lightweight, serialisation-friendly description of an index.
/// Contains only the schema (name, db, prefixes, field types) — no live graph
/// data. On snapshot load, convert to a full `IndexDef` via `into_def()` and
/// then call `backfill_from_db` to rebuild all live indexes from the key data.
#[derive(Debug, Clone)]
pub struct IndexSchema {
    pub name: String,
    pub db_index: usize,
    pub on: IndexOn,
    pub prefixes: Vec<String>,
    pub fields: Vec<SchemaField>,
    /// Aliases that resolve to this index (`FT.ALIASADD`).
    pub aliases: Vec<String>,
    /// See [`IndexDef::stopwords`].
    pub stopwords: Option<Vec<String>>,
    /// The index's synonym groups (`FT.SYNUPDATE`).
    pub synonyms: SynonymGroups,
    /// See [`IndexDef::language`].
    pub language: stem::LanguageOptions,
    /// See [`IndexDef::default_score`].
    pub default_score: f64,
    /// See [`IndexDef::score_field`].
    pub score_field: Option<String>,
    /// See [`IndexDef::nofreqs`].
    pub nofreqs: bool,
    /// See [`IndexDef::filter`].
    pub filter: Option<String>,
}

impl IndexSchema {
    /// Build a full `IndexDef` with empty live indexes.
    /// Call `backfill_from_db` afterwards to populate them.
    pub fn into_def(self) -> IndexDef {
        let mut indexes: AHashMap<String, LiveIndex> = AHashMap::new();
        for f in &self.fields {
            if let FieldType::Vector { algo, .. } = &f.field_type {
                let live = match algo {
                    VectorAlgo::Flat => LiveIndex::Flat(VectorIndex::new_shared()),
                    VectorAlgo::Hnsw {
                        m, ef_construction, ..
                    } => LiveIndex::Hnsw(Arc::new(HnswIndex::new(*m, *ef_construction))),
                };
                indexes.insert(f.name.clone(), live);
            }
        }
        let postings = postings::PostingsLock::new(postings::Postings::new_for(
            &self.fields,
            matches!(self.on, IndexOn::Json),
        ));
        let has_geo = self
            .fields
            .iter()
            .any(|f| matches!(f.field_type, FieldType::Geo));
        let has_shape = self
            .fields
            .iter()
            .any(|f| matches!(f.field_type, FieldType::GeoShape { .. }));
        let filter_expr = self
            .filter
            .as_deref()
            .map(|s| Arc::new(crate::commands::expr::parse_stored(s).ok()));
        let filter_count = filter_expr.as_ref().map(|_| FilterCount::new());
        IndexDef {
            skipped_scan: false,
            has_geo,
            has_shape,
            name: self.name,
            db_index: self.db_index,
            on: self.on,
            prefixes: self.prefixes,
            fields: self.fields,
            indexes,
            stopwords: self.stopwords.map(Arc::new),
            synonyms: self.synonyms,
            language: self.language,
            default_score: self.default_score,
            score_field: self.score_field,
            nofreqs: self.nofreqs,
            filter: self.filter,
            filter_expr,
            filter_count,
            doc_languages: Arc::new(RwLock::new(AHashMap::new())),
            text: Arc::new(RwLock::new(text::TextIndex::new())),
            postings,
            docs: Arc::default(),
            refusals: Arc::default(),
        }
    }
}

/// Why the GEOSHAPE fields among `fields` of a JSON document keep it out
/// of the index, if they do: a value that is no string (`shape::json_bytes`).
fn json_shape_refusal(fields: &[SchemaField], doc: &Fields, json: bool) -> Option<String> {
    if !json {
        return None;
    }
    fields
        .iter()
        .filter(|f| matches!(f.field_type, FieldType::GeoShape { .. }))
        .find_map(|f| shape::json_refusal(doc.get_bytes(&f.name)?))
}

/// The shapes the GEOSHAPE fields among `fields` hold in document `key`,
/// whose fields are `doc`, each parsed (`None` where it holds none, or one
/// that cannot be read, which is counted as a failure). Parsed outside any
/// lock of the index, for the postings to take as they are.
fn doc_shapes(
    def: &IndexDef,
    fields: &[SchemaField],
    key: &str,
    doc: &Fields,
) -> Vec<(String, Option<Arc<shape::Kept>>)> {
    fields
        .iter()
        .filter_map(|f| match f.field_type {
            FieldType::GeoShape { flat } => Some((
                f.name.clone(),
                keep_shape(def, f, key, doc.get_bytes(&f.name), flat),
            )),
            _ => None,
        })
        .collect()
}

/// [`shape::keep`] of a GEOSHAPE field's value, a failure counted if it
/// cannot be read. Nothing is kept for a `NOINDEX` field.
fn keep_shape(
    def: &IndexDef,
    field: &SchemaField,
    key: &str,
    raw: Option<&[u8]>,
    flat: bool,
) -> Option<Arc<shape::Kept>> {
    let raw = raw?;
    if field.options.noindex {
        return None;
    }
    match shape::keep(raw, flat) {
        Ok(kept) => Some(kept),
        Err(why) => {
            def.refusals.fail(
                key,
                format!("SEARCH_VALUE_BAD Error indexing geoshape: {why}"),
            );
            None
        }
    }
}

/// Index the words of some TEXT fields of every document the index covers —
/// for fields added to an index that already has documents (`FT.ALTER`).
/// Without it a query for a word in the new field finds only documents
/// written after the field was added.
pub fn backfill_text_fields(db: &crate::store::Db, def: &IndexDef, fields: &[String]) {
    walk_documents(db, def, |key, inner| {
        // A document the index left out stays out.
        if def.refusals.refused(key) || !matches_filter_doc(def, key, &inner) {
            return;
        }
        let language = def.language_of(key, &inner);
        let mut changes = Vec::new();
        for field in fields {
            let Some(text) = inner
                .get_bytes(field)
                .and_then(|b| std::str::from_utf8(b).ok())
            else {
                continue;
            };
            let Some(schema) = def.fields.iter().find(|f| &f.name == field) else {
                continue;
            };
            let Some(number) = def.text_field(field) else {
                continue;
            };
            changes.push((number, stem::index_words(def, schema, language, text)));
        }
        if !changes.is_empty() {
            let doc = def.postings.write().ensure(key);
            def.write_text(doc, &changes);
        }
    });
}

/// Index, whole, the documents that `before`, the definition of an index
/// made with `SKIPINITIALSCAN`, had not met ([`IndexDef::lacks`]), in `def`,
/// the same index with the fields an `FT.ALTER` added.
pub fn index_unmet(db: &crate::store::Db, before: &IndexDef, def: &IndexDef) {
    walk_documents(db, def, |key, inner| {
        if before.lacks(key) {
            index_whole(def, key, &inner);
        }
    });
}

/// Index the document at `key`, all of it.
fn index_whole(def: &IndexDef, key: &str, inner: &DocFields<'_>) {
    let fields: Vec<(String, Arc<[u8]>)> = inner
        .iter()
        .filter_map(|(name, value)| {
            let name = std::str::from_utf8(name).ok()?;
            Some((name.to_owned(), Arc::from(&*value)))
        })
        .collect();
    index_fields(def, key, &fields, Write::Whole, &[]);
}

/// Start keeping postings for TAG and NUMERIC fields added to an index
/// (`FT.ALTER`), and fill them in from the documents it covers — all of its
/// postings, which is as cheap as only the new ones. With `scan` false
/// (`SKIPINITIALSCAN`), documents are only given ids, so that `NOT` and `*`
/// still know every document, and the index how many it holds: with no
/// field `added`, for an index that gave its documents no ids until now.
/// `before`: the definition before, of an index made with `SKIPINITIALSCAN`;
/// without a scan, the documents it had not met ([`IndexDef::lacks`]) are
/// given none.
pub fn backfill_postings(
    db: &crate::store::Db,
    def: &IndexDef,
    added: &[SchemaField],
    scan: bool,
    before: Option<&IndexDef>,
) {
    def.postings.write().add_fields(added);
    let json = matches!(def.on, IndexOn::Json);
    walk_documents(db, def, |key, inner| {
        if !matches_filter_doc(def, key, &inner) {
            return;
        }
        // A GEO field added whose value is no point: the document leaves the
        // index, as one written with it would (see `index_fields`).
        if scan {
            let refused = added
                .iter()
                .filter(|f| matches!(f.field_type, FieldType::Geo))
                .find_map(|f| geo::points(inner.get_bytes(&f.name)?, json).err())
                .or_else(|| json_shape_refusal(added, &inner, json));
            if let Some(why) = refused {
                unindex_from(def, key);
                def.refusals.refuse(key, why);
                return;
            }
        }
        // A document the index left out stays out: no postings, and no id
        // for `*` to find it by, with SKIPINITIALSCAN too.
        if def.refusals.refused(key) {
            return;
        }
        if !scan && before.is_some_and(|before| before.lacks(key)) {
            return;
        }
        // Parsed before the postings' lock is taken.
        let shapes = if scan {
            doc_shapes(def, added, key, &inner)
        } else {
            Vec::new()
        };
        let mut postings = def.postings.write();
        if scan {
            let id = postings.write_doc(key, &inner);
            for (field, kept) in shapes {
                postings.set_shape(&field, id, kept);
            }
        } else {
            postings.ensure(key);
        }
        def.postings.done(postings);
    });
}

/// Each document of `def` in `db` (its database), with its fields as the
/// index reads them: for a walk that indexes them (an index's backfill).
///
/// A key at a time, its write order held (`write_order::lock_key_for_walk`)
/// while its value is read, under its shard's lock, and `visit` indexes it:
/// a write to the key falls before the read, and the walk indexes what it
/// wrote, or after `visit`, and indexes the key itself (#275). The walk
/// used to read the whole shard under one read lock, and a write that
/// changes a hash or a JSON document in place, under the value's own lock,
/// does not wait for that: the walk could index what the key held before a
/// write that had already indexed what it holds now, and the index kept the
/// older value until the key's next write. (The order is the writes' own:
/// held, before #271, by the writes something reads the stream of.)
///
/// The keys of a shard are listed first, under its read lock, and each is
/// looked up again: a write to the key takes its order before its shard's
/// lock, so the walk cannot hold the shard while it waits for an order.
///
/// Nothing is walked while a replay defers indexing ([`DEFER_INDEXING`]):
/// the walk after the replay indexes every document as the keys are then.
/// A walk in the replay (of an `FT.CREATE`, `FT.ALTER` or `SWAPDB` in the
/// log) indexed the documents of that moment, and the replay skips taking
/// out the ones a later command of the log deleted: the index went on
/// counting them (#590).
pub fn walk_documents(
    db: &crate::store::Db,
    def: &IndexDef,
    visit: impl FnMut(&str, DocFields<'_>),
) {
    if indexing_deferred() {
        return;
    }
    // The documents the walk puts in come after those written before it,
    // in the order of their keys (see `postings::Postings::begin_walk`).
    let numbered = def.gives_ids();
    if numbered {
        def.postings.write().begin_walk();
    }
    walk_keys(db, def, visit);
    if numbered {
        let mut postings = def.postings.write();
        postings.end_walk();
        def.postings.done(postings);
    }
}

/// Whether an index on `on` holds values of this kind.
fn holds(on: &IndexOn, kind: crate::store::Kind) -> bool {
    match on {
        IndexOn::Hash => {
            matches!(kind, crate::store::Kind::Hash | crate::store::Kind::HashEx)
        }
        IndexOn::Json => kind == crate::store::Kind::Json,
    }
}

/// Whether the documents on disk that `indexes` cover, each in the database it is
/// given with, fit in memory under `maxmemory`: an index keeps those it covers
/// there, and its walk reads them back. The error of the command that would have
/// it do so. Asked by a client's command only: a replica and a replay do as was
/// done.
pub fn documents_fit(indexes: &[(&crate::store::Db, &IndexDef)]) -> Result<(), String> {
    let limit = crate::RUNTIME_MAXMEMORY.load(std::sync::atomic::Ordering::Relaxed);
    if limit == 0 || !crate::store::promote::on() {
        return Ok(());
    }
    // First: what goes to disk meanwhile is counted twice, not left out.
    let used = crate::memory_use::counted();
    let mut needed = 0;
    for (n, (db, _)) in indexes.iter().enumerate() {
        let same = |other: &crate::store::Db| std::ptr::eq(other, *db);
        // Each database once, for all its indexes: a document two of them cover
        // is one.
        if indexes[..n].iter().any(|(before, _)| same(before)) {
            continue;
        }
        let its = indexes.iter().filter(|(other, _)| same(other));
        let its: Vec<&IndexDef> = its.map(|(_, def)| *def).collect();
        for shard in db.iter() {
            let map = shard.read();
            let past = |key: &[u8]| {
                let found = map.expires(key);
                found.is_some_and(crate::commands::helpers::is_past)
            };
            for (key, value) in map.iter() {
                if let crate::store::ValueRef::OnDisk(disk) = value {
                    let at = disk.at();
                    let covers = |def: &&IndexDef| holds(&def.on, at.kind) && def.covers(key);
                    if its.iter().any(covers) && !past(key) {
                        // A hash takes about half as much again as its record.
                        needed += match at.kind {
                            crate::store::Kind::Json => at.in_memory as usize,
                            _ => at.len as usize / 2 * 3,
                        };
                    }
                }
            }
        }
    }
    // And again: what came back meanwhile may have been counted by neither.
    let used = used.max(crate::memory_use::counted());
    if needed == 0 || used.saturating_add(needed) <= limit {
        return Ok(());
    }
    Err(format!(
        "OOM the documents of the index are kept in memory: those on disk would take about \
         {needed} bytes more than are in use, past 'maxmemory'"
    ))
}

/// How often the walk of an index asks again for a document that could not be read
/// from disk.
const READS_AGAIN: u32 = 5;

/// [`walk_documents`]'s walk.
fn walk_keys(db: &crate::store::Db, def: &IndexDef, mut visit: impl FnMut(&str, DocFields<'_>)) {
    let mut unread: Vec<crate::store::Key> = Vec::new();
    // Whether it was looked at: not if it could not be read from disk.
    let mut look_at = |key: &crate::store::Key| -> std::io::Result<()> {
        let shard = crate::store::get_shard(db, key);
        let _order = crate::write_order::lock_key_for_walk(def.db_index, key);
        // It stays in memory from here on: the index is there already, which
        // covers it (`store::demote`).
        if crate::store::promote::on() {
            let on_disk = match shard.read().look(key) {
                Some((crate::store::ValueRef::OnDisk(disk), _)) => Some(disk.at().kind),
                _ => None,
            };
            match on_disk {
                Some(kind) if holds(&def.on, kind) => {
                    let read = crate::store::promote::read_back(db, def.db_index, key);
                    if read.is_err() {
                        // Before the key's order is let go of: a write of some of
                        // its fields is to index the whole of it.
                        let any = &def.refusals.any_unread;
                        any.store(true, std::sync::atomic::Ordering::Release);
                    }
                    read?;
                }
                // No document: it stays there.
                Some(_) => return Ok(()),
                None => {}
            }
        }
        let map = shard.read();
        let read = || {
            let value = map.peek(key)?;
            doc_fields(&def.on, &def.fields, value)
        };
        if let Some(inner) = read() {
            crate::aof::failpoint("index-walk-read");
            let name = crate::key_bytes::text_of(key);
            visit(&name, inner);
            // One that a walk before this could not read: `visit` may index some
            // of its fields only.
            if def.refusals.read_at_last(&name)
                && let Some(inner) = read()
            {
                index_whole(def, &name, &inner);
            }
        }
        Ok(())
    };
    for shard in db.iter() {
        // The keys themselves, for their order and for reading them; the
        // visit is given the document's name (`key_bytes::text_of`).
        let keys: Vec<crate::store::Key> = shard
            .read()
            .keys()
            .filter(|key| def.covers(key))
            .map(crate::store::Key::new)
            .collect();
        for key in keys {
            if look_at(&key).is_err() {
                unread.push(key);
            }
        }
    }
    // Again, all of them after a while, a few times.
    for tried in 1..=READS_AGAIN {
        if unread.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20 << tried));
        unread.retain(|key| match look_at(key) {
            Ok(()) => false,
            Err(e) if tried == READS_AGAIN => {
                // Left out, and `FT.INFO` says so.
                let why = format!("the document could not be read from disk: {e}");
                let name = crate::key_bytes::text_of(key);
                crate::log_warn!("Search index {}: {name}: {why}", def.name);
                def.refusals.unread(&name, why);
                false
            }
            Err(_) => true,
        });
    }
}

/// Build every index again from the documents of its database: after
/// `SWAPDB`, which swaps what two databases hold under the indexes of each.
///
/// It replaces indexes that are there, and never adds the first one: a
/// write that asks finds an index all along, and takes its key's order
/// whole, so the walks below meet it key by key (`walk_documents`), and
/// nothing has to be waited out first ([`Indexes::write_to_add`]).
pub fn rebuild_indexes(index_store: &IndexStore, store: &crate::store::Store) {
    let rebuilt: Vec<IndexDef> = {
        let mut indexes = index_store.write();
        let names: Vec<String> = indexes
            .iter()
            .filter(|(name, def)| !is_alias(name, def))
            .map(|(name, _)| name.clone())
            .collect();
        let mut rebuilt = Vec::with_capacity(names.len());
        for name in names {
            let def = &indexes[&name];
            let fresh = IndexSchema {
                name: def.name.clone(),
                db_index: def.db_index,
                on: def.on.clone(),
                prefixes: def.prefixes.clone(),
                fields: def.fields.clone(),
                aliases: Vec::new(),
                stopwords: def.stopwords.as_deref().cloned(),
                synonyms: def.synonyms.clone(),
                language: def.language.clone(),
                default_score: def.default_score,
                score_field: def.score_field.clone(),
                nofreqs: def.nofreqs,
                filter: def.filter.clone(),
            }
            .into_def();
            indexes.insert(name, fresh.clone());
            rebuilt.push(fresh);
        }
        rebuilt
    };
    for def in rebuilt {
        if let Some(db) = store.get(def.db_index) {
            backfill_from_db(db, &def);
        }
    }
}

/// Backfill an `IndexDef` by scanning all matching keys in `db`.
/// This is the DB-access core shared by `backfill_index` (called on FT.CREATE)
/// and snapshot restoration (called on startup after keys are loaded).
pub fn backfill_from_db(db: &crate::store::Db, def: &IndexDef) {
    backfill_from_db_progress(db, def, false, false);
}

/// Like [`backfill_from_db`], but logs progress every [`BACKFILL_PROGRESS_KEYS`] matching keys
/// when `log_progress` is true (used after KDB snapshot restore).
///
/// When `keep_loaded_hnsw` is true (startup only), an HNSW graph that already holds vectors
/// (loaded from the snapshot's `KIVIHN1` section) is brought up to date with the keys rather
/// than built again (see `loaded` below). FLAT fields and TEXT / inverted-index work run as
/// for any backfill.
const BACKFILL_PROGRESS_KEYS: usize = 50_000;

pub fn backfill_from_db_progress(
    db: &crate::store::Db,
    def: &IndexDef,
    log_progress: bool,
    keep_loaded_hnsw: bool,
) {
    struct VecFieldWork {
        name: String,
        dim: usize,
        data_type: VectorType,
        metric: DistanceMetric,
        live: LiveIndex,
        /// The graph came with the snapshot. It is the graph as it was at
        /// the checkpoint, and the keys are as they are now: the writes
        /// replayed from the AOF since (whose indexing a replay defers) are
        /// in the keys only. So a vector the graph holds as the key holds it
        /// is left where it is, one it lacks or holds otherwise is inserted,
        /// and after the walk a node whose key no longer holds a vector is
        /// deleted. The graph used to be taken as it was, and the vectors
        /// written after the checkpoint were in no graph after a restart.
        ///
        /// Decided once, before the walk — asked per key, the first vector
        /// this walk inserts would make the graph look loaded, which left a
        /// graph rebuilt after an AOF replay holding one vector.
        loaded: bool,
    }
    let mut vec_work: Vec<VecFieldWork> = Vec::new();
    for vf in def.vector_fields() {
        let (dim, data_type, metric) = match &vf.field_type {
            FieldType::Vector {
                dim,
                data_type,
                metric,
                ..
            } => (*dim, *data_type, metric.clone()),
            _ => continue,
        };
        let live = match def.indexes.get(&vf.name) {
            Some(LiveIndex::Flat(a)) => LiveIndex::Flat(Arc::clone(a)),
            Some(LiveIndex::Hnsw(a)) => LiveIndex::Hnsw(Arc::clone(a)),
            None => continue,
        };
        let loaded = keep_loaded_hnsw
            && matches!(&live, LiveIndex::Hnsw(idx) if idx.live_count.load(Relaxed) > 0);
        vec_work.push(VecFieldWork {
            name: vf.name.clone(),
            dim,
            data_type,
            metric,
            live,
            loaded,
        });
    }

    let text_fields: Vec<&SchemaField> = def.text_fields().collect();
    let gives_ids = def.gives_ids();
    let geo_fields: Vec<&SchemaField> = def
        .fields
        .iter()
        .filter(|f| matches!(f.field_type, FieldType::Geo))
        .collect();
    let json = matches!(def.on, IndexOn::Json);

    let mut keys_matched: usize = 0;

    // Ordered against writes to each key: see `walk_documents`. `FT.CREATE`
    // registers the index before this walk, so a write the walk has passed
    // indexes itself.
    walk_documents(db, def, |key, inner| {
        keys_matched += 1;
        if log_progress && keys_matched.is_multiple_of(BACKFILL_PROGRESS_KEYS) {
            log_verbose!(
                "Index backfill `{}`: processed ~{} matching keys…",
                def.name,
                keys_matched
            );
        }
        if !matches_filter_doc(def, key, &inner) {
            return;
        }
        // A GEO field whose value is no point: the document is left out, as
        // one written with it is (see `index_fields`).
        if let Some(why) = geo_fields
            .iter()
            .find_map(|f| geo::points(inner.get_bytes(&f.name)?, json).err())
            .or_else(|| json_shape_refusal(&def.fields, &inner, json))
        {
            def.refusals.refuse(key, why);
            return;
        }
        // A GEOSHAPE field's values, parsed before the postings' lock is
        // taken.
        let shapes = if def.has_shape {
            doc_shapes(def, &def.fields, key, &inner)
        } else {
            Vec::new()
        };
        let doc = if gives_ids {
            let mut postings = def.postings.write();
            let doc = postings.write_doc(key, &inner);
            for (field, kept) in shapes {
                postings.set_shape(&field, doc, kept);
            }
            def.postings.done(postings);
            doc
        } else {
            def.docs.add(key);
            postings::NO_DOC
        };

        for w in &vec_work {
            let raw_bytes = match inner.get_bytes(&w.name) {
                Some(b) => b,
                None => continue,
            };
            if !w.data_type.fits(raw_bytes, w.dim) {
                continue;
            }
            let idx = match &w.live {
                LiveIndex::Flat(idx) => {
                    // Decoded into its slot.
                    idx.insert_with(key, w.dim, doc, |slot| {
                        w.data_type.decode_into(raw_bytes, slot)
                    });
                    continue;
                }
                LiveIndex::Hnsw(idx) => idx,
            };
            let Some(vec) = w.data_type.decode(raw_bytes, w.dim) else {
                continue;
            };
            if w.loaded && holds_vector(idx, key, &vec, &w.metric) {
                continue;
            }
            // Linked by the helpers, as a write's is: the walk holds the
            // key's order, so what it read is the key's latest.
            backlog::write(idx, key, vec, &w.metric, doc);
        }

        if text_fields.is_empty() {
            return;
        }
        let language = def.language_of(key, &inner);
        let mut changes = Vec::new();
        for (number, field) in text_fields.iter().enumerate() {
            if let Some(raw) = inner.get_bytes(&field.name)
                && let Ok(s) = std::str::from_utf8(raw)
            {
                changes.push((number as u16, stem::index_words(def, field, language, s)));
            }
        }
        def.write_text(doc, &changes);
    });

    // A loaded graph's nodes whose keys were deleted since the checkpoint, or
    // no longer hold a vector in the field. Each is looked at under its
    // key's shard lock, so that a write to the key made meanwhile (by a
    // master's stream) is either seen here or indexed after this deletes.
    for w in vec_work.iter().filter(|w| w.loaded) {
        let LiveIndex::Hnsw(idx) = &w.live else {
            continue;
        };
        let keys: Vec<String> = idx.key_to_id.read().keys().cloned().collect();
        for key in keys {
            // A document's key is kept as text (`key_bytes::text_of`).
            let raw = crate::key_bytes::bytes_of(&key);
            let map = crate::store::get_shard(db, &*raw).read();
            // A document left out (a GEO field that holds no point, written
            // after the checkpoint) holds nothing the index keeps.
            let holds = def.covers(&raw)
                && !def.refusals.refused(&key)
                && map
                    .peek(&*raw)
                    .and_then(|value| doc_fields(&def.on, &def.fields, value))
                    .and_then(|inner| {
                        if !matches_filter_doc(def, &key, &inner) {
                            return None;
                        }
                        inner
                            .get_bytes(&w.name)
                            .map(|raw| w.data_type.decode(raw, w.dim).is_some())
                    })
                    .unwrap_or(false);
            if !holds {
                unindex_vector(&w.live, &key);
            }
        }
    }
}

/// Whether `index` holds `vector` for `key`, as an insert of it would have
/// stored it (a cosine vector at unit length, by the same arithmetic).
fn holds_vector(index: &HnswIndex, key: &str, vector: &[f32], metric: &DistanceMetric) -> bool {
    if let Some(same) = index
        .backlog
        .with_waiting(key, |w| *w.vector == *as_stored(metric, vector.to_vec()))
    {
        return same;
    }
    let Some(id) = index.key_to_id.read().get(key).copied() else {
        return false;
    };
    let nodes = index.nodes.read();
    let Some(held) = index.vector_of(&nodes, id, key) else {
        return false;
    };
    if matches!(metric, DistanceMetric::Cosine) {
        held == normalize_to_unit(vector.to_vec()).as_slice()
    } else {
        held == vector
    }
}

// ── Compaction request channel ────────────────────────────────────────────────
//
// HNSW deletes leave tombstones. When the tombstone ratio crosses a threshold
// we want to rebuild the graph in the background. Rather than spawning a
// task per deletion (or doing the rebuild inline on the request path), we
// send a `CompactionRequest` on a sync_channel. A dedicated background OS
// thread drains the channel and rebuilds one index at a time.
//
// This is the same pattern used for AOF and replica client — a long-lived
// thread with an mpsc channel, no shared lock contention with the fast path.

#[derive(Debug, Clone)]
pub struct CompactionRequest {
    pub index_name: String,
    /// The specific VECTOR field whose graph to rebuild. Multi-vector
    /// indexes track tombstones per field, so compaction is per field too.
    pub field_name: String,
}
/// Sender side of the compaction channel. Cloned into every server worker
/// via Ctx; calls to `try_send` from the fast path never block.
pub type CompactionTx = std::sync::mpsc::SyncSender<CompactionRequest>;

/// Receiver side, owned by the dedicated compaction thread.
pub type CompactionRx = std::sync::mpsc::Receiver<CompactionRequest>;

/// Channel capacity. Small on purpose: if more than this number of compactions
/// are pending, the system is so overwhelmed that dropping additional requests
/// (the `try_send` Err path) is the right behaviour — they'll be re-queued
/// next time the threshold is crossed.
pub const COMPACTION_CHANNEL_CAPACITY: usize = 32;

pub fn new_compaction_channel() -> (CompactionTx, CompactionRx) {
    std::sync::mpsc::sync_channel(COMPACTION_CHANNEL_CAPACITY)
}

/// Tombstone ratio above which we trigger background compaction.
/// 0.20 = 20% of slots are ghosts — chosen as a balance between rebuild
/// frequency (CPU) and recall degradation. hnswlib uses 0.5 by default;
/// we're more aggressive because rebuild is a tokio task, not a stop-the-world.
pub const COMPACTION_THRESHOLD: f64 = 0.20;

/// Minimum tombstone count before we even consider compacting.
/// Without this, a 10-vector index with 3 deletes (30% ratio) would compact
/// constantly. We want to amortize over real workloads.
pub const COMPACTION_MIN_TOMBSTONES: usize = 64;

// ── Dictionary store ──────────────────────────────────────────────────────────
//
// Named global dictionaries for FT.DICTADD/DEL/DUMP and FT.SPELLCHECK.
// Key = dictionary name (String), Value = set of words in that dict.
// Global — not tied to any index, shared across all connections.
//
// We use AHashSet<String> per dict for O(1) membership checks during
// spell-check. The outer Arc<RwLock<...>> is the same pattern as IndexStore.

pub type DictStore = Arc<RwLock<AHashMap<String, ahash::AHashSet<String>>>>;

/// The dictionaries (`FT.DICTADD`) that go with each index store, so that
/// what saves and loads an index store's indexes can save and load its
/// dictionaries too. By the store's address; a server has one of each.
static DICT_STORES: RwLock<Vec<(usize, DictStore)>> = RwLock::new(Vec::new());

pub fn register_dict_store(index_store: &IndexStore, dicts: &DictStore) {
    let id = Arc::as_ptr(index_store) as usize;
    let mut stores = DICT_STORES.write();
    stores.retain(|(other, _)| *other != id);
    stores.push((id, Arc::clone(dicts)));
}

pub fn dict_store_for(index_store: &IndexStore) -> Option<DictStore> {
    let id = Arc::as_ptr(index_store) as usize;
    DICT_STORES
        .read()
        .iter()
        .find(|(other, _)| *other == id)
        .map(|(_, dicts)| Arc::clone(dicts))
}

/// Put back the dictionaries a snapshot held.
pub fn restore_dictionaries(index_store: &IndexStore, dictionaries: Vec<(String, Vec<String>)>) {
    if dictionaries.is_empty() {
        return;
    }
    let Some(dicts) = dict_store_for(index_store) else {
        return;
    };
    let mut dicts = dicts.write();
    for (name, terms) in dictionaries {
        dicts.entry(name).or_default().extend(terms);
    }
}

pub fn new_dict_store() -> DictStore {
    Arc::new(RwLock::new(AHashMap::new()))
}

/// Drop FT.DICTADD dictionaries. They are not Redis keys either.
pub fn drop_all_dicts(dict_store: &DictStore) {
    let mut g = dict_store.write();
    *g = AHashMap::new();
}

/// A FLAT index's vectors: see [`flat`].
pub use flat::VectorIndex;

/// One node in the HNSW graph: its key, its document id, and its links
/// above layer 0. Its vector, its layer-0 links and whether it is live are
/// kept apart, in the graph's slots at its id ([`slots::Slots`]): those are
/// what a search reads for every node it meets, and there they are found
/// from the id alone.
///
/// A node's key and vector do not change while it is in the graph.
/// Deleting it, or filling its slot again for a new node, happens under the
/// graph's write lock. Its links have a lock of their own (`upper`), so that
/// inserts link themselves into different parts of the graph at the same
/// time, as hnswlib's do; layer 0's are read without it.
#[derive(Debug)]
pub struct HnswNode {
    pub key: String,
    /// The node's lock, held to change its links at any layer. It guards
    /// the lists above layer 0: `upper[l - 1]` is layer `l`'s.
    upper: parking_lot::Mutex<Vec<Vec<u32>>>,
    /// The top layer the node is in.
    level: usize,
    /// The id its document has in the index's postings, or
    /// [`postings::NO_DOC`] until it is looked up: a node made by a
    /// compaction, or read from a snapshot, learns it the first time a
    /// filtered search asks (see [`knn_hnsw_admitting`]). A document keeps
    /// its id for as long as it is in the index, and leaving the index
    /// deletes its node first, so a node never names another's.
    pub doc: AtomicU32,
}

impl HnswNode {
    fn new(key: String, level: usize, upper: Vec<Vec<u32>>, doc: u32) -> Self {
        Self {
            key,
            upper: parking_lot::Mutex::new(upper),
            level,
            doc: AtomicU32::new(doc),
        }
    }

    /// The node of a slot that holds none (deleted, or never filled).
    fn empty() -> Self {
        Self::new(String::new(), 0, Vec::new(), postings::NO_DOC)
    }

    /// How many layers the node is in.
    pub fn layer_count(&self) -> usize {
        self.level + 1
    }
}

/// The nodes of a graph, by id. Appending takes only a shared reference, and
/// ids never move, so an insert adds its node under the graph's read lock.
pub type HnswNodes = boxcar::Vec<HnswNode>;

/// The graph held for reading.
type NodesGuard<'a> = parking_lot::RwLockReadGuard<'a, HnswNodes>;

/// The HNSW graph index.
#[derive(Debug, Default)]
pub struct HnswIndex {
    /// Searches and inserts hold this for reading. Deleting a node, and
    /// filling a deleted node's slot again, take it for writing: a reader
    /// may still hold the id. Vectors are read only while it is held.
    pub nodes: RwLock<HnswNodes>,
    /// The vectors, layer-0 links and live flags, by id: made with the
    /// first vector, which sets the dimension.
    slots: std::sync::OnceLock<slots::Slots>,
    pub key_to_id: RwLock<AHashMap<String, usize>>,
    pub entry_point: RwLock<Option<usize>>, // node id of current entry point
    pub m: usize,                           // max neighbours per layer (except L0)
    pub m0: usize,                          // max neighbours at layer 0 (= 2*M); see `slack`
    pub ef_construction: usize,
    pub ml: f64, // level multiplier = 1/ln(M)

    /// Number of nodes currently in `nodes` that are live (not tombstoned).
    /// We maintain this explicitly so `FT.INFO` and the compaction threshold
    /// check don't have to walk the whole Vec.
    pub live_count: AtomicUsize,

    /// Number of deleted slots in `nodes` not filled again yet.
    /// Invariant: nodes.count() == live_count + tombstone_count (at rest).
    pub tombstone_count: AtomicUsize,

    /// True while a background compaction is already scheduled/running for
    /// this index. Prevents piling up duplicate compaction tasks on a
    /// write-heavy delete stream.
    pub compaction_in_progress: AtomicBool,

    /// Deleted slots, which the next inserts fill before the graph grows.
    free: parking_lot::Mutex<Vec<u32>>,

    /// Bumped each time a slot is filled again. A search holds ids across
    /// the moments it lets its read lock go; if this moved meanwhile, an id
    /// it kept may name another node now, and it measures its results again
    /// before it answers.
    reused: AtomicU64,

    /// Vectors written and not linked into the graph yet: the helper
    /// threads link them, and a search measures each meanwhile (see
    /// [`backlog`]).
    pub(crate) backlog: backlog::Backlog,

    /// The graph a compaction is building to replace this one, once it has
    /// begun: every write to this graph is made to it too (see
    /// [`compact_hnsw`]). Kept after the swap, for writes that found this
    /// graph before it.
    shadow: parking_lot::Mutex<Option<Arc<HnswIndex>>>,

    /// Keys written to this graph while it is a compaction's copy in the
    /// making: the copy leaves them as those writes left them.
    touched: parking_lot::Mutex<Option<ahash::AHashSet<String>>>,

    /// How the slots lay out the vectors: f32 for FT.SEARCH, a vector set's
    /// own quantization for its graph (`quant::Encoding`).
    pub(crate) encoding: quant::Encoding,

    /// A vector set's graph: the keys whose vectors have been linked since
    /// the set last looked (see `vset_graph`); None for every other graph.
    pub(crate) linked: Option<parking_lot::Mutex<Vec<Arc<str>>>>,
}

impl HnswIndex {
    pub fn new(m: usize, ef_construction: usize) -> Self {
        Self {
            encoding: quant::Encoding::F32,
            linked: None,
            backlog: backlog::Backlog::default(),
            shadow: parking_lot::Mutex::new(None),
            touched: parking_lot::Mutex::new(None),
            nodes: RwLock::new(HnswNodes::new()),
            slots: std::sync::OnceLock::new(),
            key_to_id: RwLock::new(AHashMap::new()),
            entry_point: RwLock::new(None),
            m,
            m0: m * 2,
            ef_construction,
            ml: 1.0 / (m as f64).ln(),
            live_count: AtomicUsize::new(0),
            tombstone_count: AtomicUsize::new(0),
            compaction_in_progress: AtomicBool::new(false),
            free: parking_lot::Mutex::new(Vec::new()),
            reused: AtomicU64::new(0),
        }
    }

    /// Reconstruct an `HnswIndex` from a serialised snapshot: for each slot
    /// in order, `None` for a deleted one, or the node's key, vector (as the
    /// graph held it) and links by layer. The graph topology is preserved
    /// exactly — no backfill or re-insertion is needed. Deleted slots are
    /// filled again by the next inserts.
    pub fn restore(
        m: usize,
        ef_construction: usize,
        nodes: Vec<Option<RestoredNode>>,
        entry_point: Option<usize>,
    ) -> Self {
        let mut index = Self::new(m, ef_construction);
        let dim = nodes.iter().flatten().map(|n| n.vector.len()).next();
        let slots = dim.map(|dim| {
            index
                .slots
                .get_or_init(|| slots::Slots::new(dim, index.m0 + slack(index.m0)))
        });
        let count = nodes.len();
        {
            let graph = index.nodes.get_mut();
            let mut key_to_id = index.key_to_id.write();
            let mut free = index.free.lock();
            for (id, entry) in nodes.into_iter().enumerate() {
                if let Some(slots) = slots {
                    slots.reserve(id);
                }
                let node = match (entry, slots) {
                    (Some(n), Some(slots)) if n.vector.len() == slots.dim() => {
                        let mut layers = n.neighbors.into_iter().map(|list| {
                            list.into_iter()
                                .filter(|&nb| nb < count && nb != id)
                                .map(|nb| nb as u32)
                                .collect::<Vec<u32>>()
                        });
                        let layer0 = layers.next().unwrap_or_default();
                        let upper: Vec<Vec<u32>> = layers.collect();
                        // SAFETY: the graph is not shared yet.
                        unsafe { slots.write_vector(id, &n.vector) };
                        slots.write_links(id, layer0);
                        slots.flag(id).store(1, Release);
                        key_to_id.insert(n.key.clone(), id);
                        index.live_count.fetch_add(1, Relaxed);
                        HnswNode::new(n.key, upper.len(), upper, postings::NO_DOC)
                    }
                    _ => {
                        free.push(id as u32);
                        index.tombstone_count.fetch_add(1, Relaxed);
                        HnswNode::empty()
                    }
                };
                graph.push(node);
            }
            // The lowest ids are filled first.
            free.reverse();
        }
        let entry_point = match entry_point {
            Some(id) if index.is_live(id) => Some(id),
            _ => index.key_to_id.read().values().next().copied(),
        };
        *index.entry_point.write() = entry_point;
        index
    }

    /// The slots, once the first vector has made them.
    #[inline]
    pub fn slots(&self) -> Option<&slots::Slots> {
        self.slots.get()
    }

    /// Whether slot `id` holds a live node.
    #[inline]
    pub fn is_live(&self, id: usize) -> bool {
        self.slots.get().is_some_and(|s| s.has(id) && s.is_live(id))
    }

    /// The vector of node `id` if it is live. The caller holds the graph
    /// for reading (see [`HnswIndex::nodes`]).
    #[inline]
    pub fn vector(&self, id: usize) -> Option<&[f32]> {
        let s = self.slots.get()?;
        (s.has(id) && s.is_live(id)).then(|| s.vector(id))
    }

    /// The vector of node `id` if it is live and is `key`'s: a slot found
    /// through `key_to_id` may have been filled again for another key
    /// between the lookup and the read lock.
    #[inline]
    pub fn vector_of<'a>(
        &'a self,
        nodes: &'a HnswNodes,
        id: usize,
        key: &str,
    ) -> Option<&'a [f32]> {
        let v = self.vector(id)?;
        nodes.get(id).filter(|n| n.key == key).map(|_| v)
    }

    /// The links of node `id` at `layer`, appended to `out`. The caller
    /// holds the graph for reading.
    pub fn links(&self, nodes: &HnswNodes, id: usize, layer: usize, out: &mut Vec<u32>) {
        if layer == 0 {
            if let Some(s) = self.slots.get()
                && s.has(id)
            {
                s.read_links(id, out);
            }
        } else if let Some(node) = nodes.get(id)
            && let Some(list) = node.upper.lock().get(layer - 1)
        {
            out.extend_from_slice(list);
        }
    }

    /// The links of node `id` at `layer` as a snapshot keeps them, appended
    /// to `out`: only to nodes below `count`, and to live ones. A snapshot
    /// keeps no deleted node, so each link to one is kept as a link to one
    /// of its stand-ins (see [`SavedLinks`]): the first that is not `id`
    /// and not linked yet, or none. A graph read back walks where this one
    /// walks through deleted nodes (see [`HnswIndex::delete`]), with no
    /// more links than this one has. `saved` is kept across the nodes of
    /// one graph written. The caller holds the graph for reading.
    pub fn saved_links(
        &self,
        nodes: &HnswNodes,
        id: usize,
        layer: usize,
        count: usize,
        saved: &mut SavedLinks,
        out: &mut Vec<u32>,
    ) {
        let start = out.len();
        let mut raw = std::mem::take(&mut saved.raw);
        raw.clear();
        self.links(nodes, id, layer, &mut raw);
        let usable = |x: u32| (x as usize) < count && x as usize != id;
        let Some(slots) = self.slots() else {
            saved.raw = raw;
            return;
        };
        saved.read_live(slots, count);
        if layer == 0 && saved.at_zero.len() < count {
            saved.at_zero.resize(count, UNSEEN);
        }
        let mut dead = std::mem::take(&mut saved.dead);
        dead.clear();
        for &x in raw.iter().filter(|&&x| usable(x)) {
            if saved.is_live(x) {
                out.push(x);
            } else {
                // Asked for ahead: the entries of the deleted nodes a node
                // links to lie anywhere, and are read one after the other.
                if layer == 0 {
                    slots::prefetch(saved.at_zero[x as usize..].as_ptr().cast());
                }
                dead.push(x);
            }
        }
        let mut ats = std::mem::take(&mut saved.ats);
        ats.clear();
        for &d in &dead {
            let (from, len) = saved.stand_ins(self, nodes, d, layer, count);
            slots::prefetch(saved.all[from as usize..].as_ptr().cast());
            ats.push((from, len));
        }
        for &(from, len) in &ats {
            if let Some(&x) = saved.all[from as usize..(from + len) as usize]
                .iter()
                .find(|&&x| x as usize != id && !out[start..].contains(&x))
            {
                out.push(x);
            }
        }
        saved.raw = raw;
        saved.dead = dead;
        saved.ats = ats;
    }

    /// The compaction's new graph this graph's writes are made to as well,
    /// if one is being built.
    fn shadow(&self) -> Option<Arc<HnswIndex>> {
        self.shadow.lock().clone()
    }

    /// `vector` (as the graph stores it; None: the key's vector is gone)
    /// written to this graph as a compaction's copy in the making: the key
    /// is marked under its lock first, and what the copy then finds for it
    /// is left alone. The write goes through this graph's backlog as any
    /// other does, so a write made during a compaction links its vector
    /// once in the write at most, not into both graphs.
    fn mirror(
        self: &Arc<Self>,
        key: &str,
        vector: Option<Arc<[f32]>>,
        metric: &DistanceMetric,
        doc: u32,
    ) {
        {
            let _key = self.backlog.lock_key(key);
            if let Some(touched) = self.touched.lock().as_mut() {
                touched.insert(key.to_string());
            }
        }
        match vector {
            Some(v) => backlog::write_one(self, key, v, metric, doc),
            None => self.unlink(key),
        }
    }

    /// Take `key` out of the graph, and a vector of its waiting in the
    /// backlog once the graph no longer holds the key.
    fn unlink(&self, key: &str) {
        let _key = self.backlog.lock_key(key);
        let seen = self.backlog.ticket(key);
        let node_id = self.key_to_id.write().remove(key);
        if let Some(node_id) = node_id {
            let mut nodes = self.nodes.write();
            if nodes.get(node_id).is_some_and(|n| n.key == key) {
                self.delete(&mut nodes, node_id);
            }
        }
        #[cfg(test)]
        crate::test_hooks::at("unlink: deleted");
        self.backlog.forget(key, seen);
    }

    /// Bytes the slots take: the vectors, layer-0 links and flags.
    pub fn slot_bytes(&self) -> usize {
        self.slots.get().map_or(0, |s| s.bytes())
    }

    /// Delete node `id`: it leaves the results, and its slot is kept for the
    /// next insert. Under the graph's write lock.
    ///
    /// Its vector, level and links stay until the slot is filled again (or
    /// a compaction rebuilds the graph): a search walks through it as
    /// through any node and never returns it. Nodes whose links lead
    /// through deleted ones, as those inserted beside a group of documents
    /// that later leave, are reached that way.
    fn delete(&self, nodes: &mut HnswNodes, id: usize) {
        if !self.is_live(id) {
            return;
        }
        let Some(s) = self.slots.get() else { return };
        s.flag(id).store(0, Release);
        if let Some(node) = nodes.get_mut(id) {
            node.key = String::new();
            *node.doc.get_mut() = postings::NO_DOC;
        }
        self.free.lock().push(id as u32);
        self.tombstone_count.fetch_add(1, Relaxed);
        self.live_count.fetch_sub(1, Relaxed);
    }

    /// Draw a random top layer for a new node.
    /// Uses the same formula as the original HNSW paper.
    pub fn random_level(&self) -> usize {
        let mut rng = rand::thread_rng();
        let f: f64 = rng.r#gen::<f64>();
        (-f.ln() * self.ml).floor() as usize
    }

    /// Ratio of tombstones to total slots. Returns 0.0 for empty indexes.
    /// Cheap: two atomic loads.
    pub fn tombstone_ratio(&self) -> f64 {
        use std::sync::atomic::Ordering::Relaxed;
        let tomb = self.tombstone_count.load(Relaxed);
        let live = self.live_count.load(Relaxed);
        let total = tomb + live;
        if total == 0 {
            0.0
        } else {
            tomb as f64 / total as f64
        }
    }
}

/// Deleted nodes [`SavedLinks`] looks through from each deleted node.
const LOOKED_THROUGH: usize = 256;

/// Stand-ins kept for each deleted node: enough that a node linking to it,
/// which may be one of them, and its other links leave one over.
const STAND_INS: usize = 8;

/// What [`HnswIndex::saved_links`] finds for the deleted nodes of one graph
/// written, by layer: each one's stand-ins, the first live nodes met from
/// it at that layer, at most [`STAND_INS`] (see `look_through`). Each
/// deleted node is looked through once a layer, however many links lead to
/// it, so a snapshot's cost grows with the deleted nodes, not with the
/// links to them.
#[derive(Default)]
pub struct SavedLinks {
    /// Where in `all` the stand-ins of each deleted node at layer 0 are, by
    /// id: the first and how many, or `UNSEEN`. A slot each, made once a
    /// graph written meets a link to a deleted node: an array index where
    /// each live node's links are written.
    at_zero: Vec<(u32, u32)>,
    /// The same above layer 0, by layer and id: few nodes have those layers.
    above: AHashMap<(u32, u32), (u32, u32)>,
    /// Which of the nodes below the count written are live, a bit each,
    /// read from the slots once a graph: a node is deleted only under the
    /// graph's write lock, which the writer of a snapshot holds off, so a
    /// node live here stays so. A bit is in the cache where the slots'
    /// flags, read a link at a time, are not.
    live: Vec<u64>,
    all: Vec<u32>,
    raw: Vec<u32>,
    dead: Vec<u32>,
    ats: Vec<(u32, u32)>,
    seen: ahash::AHashSet<u32>,
    queue: std::collections::VecDeque<u32>,
    next: Vec<u32>,
}

/// A deleted node at layer 0 not looked through yet ([`SavedLinks`]).
const UNSEEN: (u32, u32) = (u32::MAX, 0);

impl SavedLinks {
    /// Whether node `x` (below the count written) is live: see `live`.
    #[inline]
    fn is_live(&self, x: u32) -> bool {
        self.live
            .get(x as usize / 64)
            .is_some_and(|w| (w >> (x % 64)) & 1 == 1)
    }

    /// `live` for the nodes below `count`, made the first time.
    fn read_live(&mut self, slots: &slots::Slots, count: usize) {
        if !self.live.is_empty() || count == 0 {
            return;
        }
        self.live = vec![0; count.div_ceil(64)];
        for id in (0..count).filter(|&id| slots.has(id) && slots.is_live(id)) {
            self.live[id / 64] |= 1 << (id % 64);
        }
    }

    /// Where in `all` the stand-ins of deleted node `dead` at `layer` are,
    /// among the nodes below `count` (`dead` is one of them): the first and
    /// how many.
    fn stand_ins(
        &mut self,
        index: &HnswIndex,
        nodes: &HnswNodes,
        dead: u32,
        layer: usize,
        count: usize,
    ) -> (u32, u32) {
        if layer == 0 {
            if self.at_zero.len() < count {
                self.at_zero.resize(count, UNSEEN);
            }
            match self.at_zero[dead as usize] {
                UNSEEN => {
                    let at = self.look_through(index, nodes, dead, layer, count);
                    self.at_zero[dead as usize] = at;
                    at
                }
                at => at,
            }
        } else {
            let key = (layer as u32, dead);
            match self.above.get(&key) {
                Some(&at) => at,
                None => {
                    let at = self.look_through(index, nodes, dead, layer, count);
                    self.above.insert(key, at);
                    at
                }
            }
        }
    }

    /// The first [`STAND_INS`] live nodes met from `dead`, put in `all`:
    /// its own live links in the order it keeps them (nearest first, as an
    /// insert writes them), then, breadth first, those of the deleted nodes
    /// it links to, until [`LOOKED_THROUGH`] deleted nodes are looked
    /// through. No vector is read: under the graph's read lock, which a
    /// write waits on, a snapshot reads only the links. Most deleted nodes
    /// have enough live links of their own, and are done with no walk.
    fn look_through(
        &mut self,
        index: &HnswIndex,
        nodes: &HnswNodes,
        dead: u32,
        layer: usize,
        count: usize,
    ) -> (u32, u32) {
        let from = self.all.len();
        let enough = |all: &Vec<u32>| all.len() - from >= STAND_INS;
        self.next.clear();
        index.links(nodes, dead as usize, layer, &mut self.next);
        self.queue.clear();
        for &x in &self.next {
            if x as usize >= count || x == dead || self.all[from..].contains(&x) {
                continue;
            }
            if self.is_live(x) {
                self.all.push(x);
                if enough(&self.all) {
                    return (from as u32, STAND_INS as u32);
                }
            } else if !self.queue.contains(&x) {
                self.queue.push_back(x);
            }
        }
        if self.queue.is_empty() {
            return (from as u32, (self.all.len() - from) as u32);
        }
        // Too few: on through the deleted nodes it links to.
        self.seen.clear();
        self.seen.insert(dead);
        self.seen.extend(self.next.iter().copied());
        let mut looked = 1;
        'walk: while let Some(d) = self.queue.pop_front() {
            looked += 1;
            if looked > LOOKED_THROUGH {
                break;
            }
            self.next.clear();
            index.links(nodes, d as usize, layer, &mut self.next);
            for &x in &self.next {
                if x as usize >= count || !self.seen.insert(x) {
                    continue;
                }
                if self.is_live(x) {
                    self.all.push(x);
                    if enough(&self.all) {
                        break 'walk;
                    }
                } else {
                    self.queue.push_back(x);
                }
            }
        }
        // A walk that went far leaves a large table, which each `clear`
        // would sweep whole.
        if self.seen.capacity() > 4 * LOOKED_THROUGH {
            self.seen = ahash::AHashSet::new();
        }
        (from as u32, (self.all.len() - from) as u32)
    }
}

/// A node as a snapshot holds it: see [`HnswIndex::restore`].
pub struct RestoredNode {
    pub key: String,
    pub vector: Vec<f32>,
    /// Links by layer, layer 0 first.
    pub neighbors: Vec<Vec<usize>>,
}

/// Install index definitions carried by a KDB image (short write lock).
///
/// HNSW graphs saved in a snapshot are spliced straight into the `IndexDef`, so the
/// backfill that follows skips those fields entirely and the graph's precision
/// is the one that was saved rather than one rebuilt from scratch.
///
/// Lives here rather than beside the startup code because both readers of a KDB
/// image need it: `dump.kdb` at boot, and the AOF preamble during replay.
pub fn register_index_schemas(
    index_store: &IndexStore,
    schemas: &[IndexSchema],
    hnsw_graphs: &std::collections::HashMap<
        String,
        std::collections::HashMap<String, Arc<HnswIndex>>,
    >,
) {
    if schemas.is_empty() {
        return;
    }
    // Possibly the first index: see `Indexes::write_to_add` (#570). Never
    // from a script, so never refused.
    let mut idx = index_store
        .write_to_add()
        .unwrap_or_else(|_| index_store.write());
    for schema in schemas {
        let mut def = schema.clone().into_def();
        if let Some(field_graphs) = hnsw_graphs.get(&def.name) {
            for (field_name, hnsw_arc) in field_graphs {
                if let Some(live) = def.indexes.get_mut(field_name) {
                    *live = LiveIndex::Hnsw(Arc::clone(hnsw_arc));
                }
            }
        }
        for alias in &schema.aliases {
            if !idx.contains_key(alias) {
                set_alias(&mut idx, alias, &def);
            }
        }
        idx.insert(schema.name.clone(), def);
    }
}

/// The order of the documents of each index, from a snapshot (its document
/// order section): index name, then the documents' keys, first written
/// first. The walk that puts them in gives them that order. After
/// [`register_index_schemas`].
pub fn restore_document_orders(index_store: &IndexStore, orders: Vec<(String, postings::KeyList)>) {
    if orders.is_empty() {
        return;
    }
    let idx = index_store.read();
    for (name, keys) in orders {
        if let Some(def) = idx.get(&name)
            && !is_alias(&name, def)
            && def.gives_ids()
        {
            def.postings.write().set_loaded_order(keys);
        }
    }
}

// ── Documents ─────────────────────────────────────────────────────────────────
//
// An index is `ON HASH` or `ON JSON`. Everything that reads a document for
// an index — indexing it, matching a query against it, sorting by one of its
// fields — reads the same thing: the document's fields by the name the
// schema reads them under, as bytes. For a hash that is the hash. For a JSON
// document it is what the schema's paths select, written as a hash would
// hold it: a string as it is, a number as text, an array of strings as one
// value with the field's separator between them, an array of numbers under
// a VECTOR field as little-endian floats.

/// A document's fields, as its index reads them.
pub type Fields = crate::types::HashFields;

/// [`Fields`] of one document: a hash's own, locked for reading, or the
/// projection of a JSON document.
pub enum DocFields<'a> {
    Hash(parking_lot::RwLockReadGuard<'a, Fields>),
    /// A hash some of whose fields have a TTL.
    HashEx(parking_lot::RwLockReadGuard<'a, crate::types::HashInner>),
    /// What a query is shown of a hash with fields past their deadline and
    /// not removed yet ([`query_doc_fields`]).
    Shown(Fields),
    Json {
        fields: Fields,
        doc: parking_lot::RwLockReadGuard<'a, crate::json_tree::Value>,
    },
}

impl DocFields<'_> {
    /// The document itself, for a JSON document.
    pub fn json(&self) -> Option<&crate::json_tree::Value> {
        match self {
            DocFields::Json { doc, .. } => Some(doc),
            _ => None,
        }
    }
}

impl std::ops::Deref for DocFields<'_> {
    type Target = Fields;
    fn deref(&self) -> &Fields {
        match self {
            DocFields::Hash(fields) => fields,
            DocFields::HashEx(hash) => &hash.fields,
            DocFields::Shown(fields) => fields,
            DocFields::Json { fields, .. } => fields,
        }
    }
}

/// Whether `value` is the kind of document an index `ON on` covers.
pub fn is_document(on: &IndexOn, value: crate::store::ValueRef<'_>) -> bool {
    matches!(
        (on, value),
        (IndexOn::Hash, crate::store::ValueRef::Hash(_))
            | (IndexOn::Hash, crate::store::ValueRef::HashEx(_))
            | (IndexOn::Json, crate::store::ValueRef::Json(_))
    )
}

/// The fields of `value` as an index `ON on` with this schema reads them.
/// `None` if it is not a document of that kind.
pub fn doc_fields<'a>(
    on: &IndexOn,
    schema: &[SchemaField],
    value: crate::store::ValueRef<'a>,
) -> Option<DocFields<'a>> {
    match (on, value) {
        (IndexOn::Hash, crate::store::ValueRef::Hash(hash)) => Some(DocFields::Hash(hash.read())),
        // A hash is no less a document for one of its fields having a TTL:
        // it used to drop out of every query the moment one was given one.
        (IndexOn::Hash, crate::store::ValueRef::HashEx(hash)) => {
            Some(DocFields::HashEx(hash.read()))
        }
        (IndexOn::Json, crate::store::ValueRef::Json(doc)) => {
            let doc = doc.read();
            Some(DocFields::Json {
                fields: project_json(schema, &doc),
                doc,
            })
        }
        _ => None,
    }
}

/// [`doc_fields`] as a query reads them: a hash's fields past their
/// deadline left out (`HashInner::shown`), as HGET leaves them out. Only for
/// what a query matches and shows. What writes an index reads every stored
/// field with [`doc_fields`]: the index follows the stored hash, and the
/// field's removal reindexes it.
pub fn query_doc_fields<'a>(
    on: &IndexOn,
    schema: &[SchemaField],
    value: crate::store::ValueRef<'a>,
    now: &crate::types::QueryClock,
) -> Option<DocFields<'a>> {
    match doc_fields(on, schema, value)? {
        DocFields::HashEx(hash) => {
            let shown = match hash.shown(now.get()) {
                // Every field due: no document, as HGETALL shows it empty.
                // A hash emptied by removal is no key at all.
                std::borrow::Cow::Owned(fields) if fields.is_empty() => return None,
                std::borrow::Cow::Owned(fields) => Some(fields),
                std::borrow::Cow::Borrowed(_) => None,
            };
            Some(shown.map_or(DocFields::HashEx(hash), DocFields::Shown))
        }
        doc => Some(doc),
    }
}

/// A schema field's JSONPath, parsed. Paths are few and documents many, so
/// each thread remembers the ones it has parsed.
fn json_path(path: &str) -> Option<Arc<crate::commands::json_path::Query>> {
    use crate::commands::json_path::Query;
    thread_local! {
        static PARSED: std::cell::RefCell<AHashMap<String, Option<Arc<Query>>>> =
            std::cell::RefCell::new(AHashMap::new());
    }
    PARSED.with(|parsed| {
        let mut parsed = parsed.borrow_mut();
        if let Some(query) = parsed.get(path) {
            return query.clone();
        }
        if parsed.len() >= 1024 {
            parsed.clear();
        }
        let query = Query::parse(path).ok().map(Arc::new);
        parsed.insert(path.to_string(), query.clone());
        query
    })
}

/// What a JSON document holds for each field of `schema`, keyed by the
/// field's path.
pub fn project_json(schema: &[SchemaField], doc: &crate::json_tree::Value) -> Fields {
    // A table from the start: a vector field is longer than a block takes,
    // and a block would be filled only to be moved.
    let mut fields = Fields::table_with_capacity(schema.len());
    for field in schema {
        let Some(query) = json_path(&field.name) else {
            continue;
        };
        let values = query.values(doc);
        if let Some(bytes) = json_field_bytes(field, &values) {
            fields.insert_owned(field.name.clone(), bytes);
        }
    }
    fields
}

/// The strings among `values`, with those inside arrays.
fn json_strings<'a>(
    values: &'a [std::borrow::Cow<'a, crate::json_tree::Value>],
    booleans: bool,
) -> Vec<std::borrow::Cow<'a, str>> {
    use crate::json_tree::Value;
    use std::borrow::Cow;
    let mut out = Vec::new();
    let mut take = |value: &'a Value| match value {
        Value::String(s) => out.push(Cow::Borrowed(s.as_str())),
        Value::Bool(b) if booleans => out.push(Cow::Borrowed(if *b { "true" } else { "false" })),
        _ => {}
    };
    for value in values {
        match value.as_ref() {
            // A packed array holds numbers only, none of which is taken.
            Value::Array(items) => items.items().unwrap_or_default().iter().for_each(&mut take),
            other => take(other),
        }
    }
    out
}

fn json_field_bytes(
    field: &SchemaField,
    values: &[std::borrow::Cow<'_, crate::json_tree::Value>],
) -> Option<Arc<[u8]>> {
    use crate::json_tree::{Array, Value};
    let first = values.first()?;
    match &field.field_type {
        FieldType::Text => {
            let words = json_strings(values, false);
            (!words.is_empty()).then(|| Arc::from(words.join(" ").into_bytes()))
        }
        FieldType::Tag => {
            let tags = json_strings(values, true);
            let separator = field.options.separator.to_string();
            (!tags.is_empty()).then(|| Arc::from(tags.join(&separator).into_bytes()))
        }
        FieldType::Numeric => {
            // The first number the path selects.
            let number = values.iter().find_map(|value| match value.as_ref() {
                Value::Number(n) => Some(n.clone()),
                Value::Array(Array::Items(items)) => items.iter().find_map(|item| match item {
                    Value::Number(n) => Some(n.clone()),
                    _ => None,
                }),
                Value::Array(Array::Packed(packed)) => {
                    (!packed.is_empty()).then(|| packed.number(0))
                }
                _ => None,
            })?;
            Some(Arc::from(number.to_string().into_bytes()))
        }
        FieldType::Geo => geo::json_bytes(values),
        FieldType::GeoShape { .. } => shape::json_bytes(values),
        // The blob a hash would hold, in the field's type, so that one
        // decoder reads both.
        FieldType::Vector { dim, data_type, .. } => {
            let Value::Array(items) = first.as_ref() else {
                return None;
            };
            if items.len() != *dim {
                return None;
            }
            let mut bytes = Vec::with_capacity(dim * data_type.size());
            match items {
                // Read from the buffer: no node is made for an element.
                Array::Packed(packed) => {
                    for at in 0..packed.len() {
                        data_type.encode(packed.f64_at(at), &mut bytes);
                    }
                }
                Array::Items(items) => {
                    for item in items {
                        data_type.encode(item.as_f64()?, &mut bytes);
                    }
                }
            }
            Some(Arc::from(bytes))
        }
    }
}

/// The number at `path` in a JSON document, as `SCORE_FIELD` reads it.
pub(crate) fn json_score_field_number(path: &str, doc: &crate::json_tree::Value) -> Option<f64> {
    let query = json_path(path)?;
    let values = query.values(doc);
    let crate::json_tree::Value::Number(number) = values.first()?.as_ref() else {
        return None;
    };
    number.as_f64()
}

/// What `FT.SEARCH … RETURN` shows for `path` of a JSON document: a string
/// as it is, anything else as JSON. `None` if the path selects nothing.
///
/// From dialect 3 on, every value the path finds, as a JSON array; but for a
/// `SORTABLE` field, the one it is sorted by.
pub fn json_return_value(
    doc: &crate::json_tree::Value,
    path: &str,
    dialect: u8,
    sortable: bool,
) -> Option<Vec<u8>> {
    use crate::commands::json::json_bytes;
    use crate::json_tree::Value;
    let query = json_path(path)?;
    let values = query.values(doc);
    let first = values.first()?;
    if dialect >= 3 && !sortable {
        let mut all = b"[".to_vec();
        for (i, value) in values.iter().enumerate() {
            if i > 0 {
                all.push(b',');
            }
            all.extend_from_slice(&json_bytes(value));
        }
        all.push(b']');
        return Some(all);
    }
    Some(match first.as_ref() {
        Value::String(s) => s.clone().into_bytes(),
        // As Redis gives a boolean.
        Value::Bool(b) => vec![b'0' + u8::from(*b)],
        other => json_bytes(other),
    })
}

/// A JSON document as `$`: itself, and from dialect 3 on in an array, as
/// every value a path finds is.
pub fn json_whole(doc: &crate::json_tree::Value, dialect: u8) -> Vec<u8> {
    let whole = crate::commands::json::json_bytes(doc);
    if dialect < 3 {
        return whole;
    }
    [&b"["[..], &whole, b"]"].concat()
}

/// A JSON document was written: bring the `ON JSON` indexes of database
/// `db` that cover its key up to date with it.
pub fn maybe_index_json(
    index_store: &IndexStore,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    doc: &crate::json_tree::Value,
) {
    let key = key.as_ref();
    if index_store.none() {
        return;
    }
    if indexing_deferred() {
        note_replayed(index_store, db, key, IndexOn::Json, |_| true);
        return;
    }
    let store = index_store.read();
    for (name, def) in store.iter() {
        if is_alias(name, def)
            || !matches!(def.on, IndexOn::Json)
            || def.db_index != db
            || !def.covers(key)
        {
            continue;
        }
        let fields = schema_names(project_json(&def.fields, doc));
        index_fields(
            def,
            &crate::key_bytes::text_of(key),
            &fields,
            Write::Whole,
            &[],
        );
    }
}

/// [`maybe_index_json`] for whatever is at `key` now, if it is a JSON
/// document and any index is `ON JSON`.
/// A hash was put under `key` whole (`RESTORE`, and so `MIGRATE` and slot
/// migration): the `ON HASH` indexes that cover it are brought up to date
/// with all of its fields. A restored hash used to be in no index, so that a
/// key moved to another node of a cluster could not be found there.
pub fn reindex_json_key(
    index_store: &IndexStore,
    store: &crate::store::Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
) {
    let key = key.as_ref();
    if index_store.none()
        || !index_store
            .read()
            .values()
            .any(|def| matches!(def.on, IndexOn::Json))
    {
        return;
    }
    if indexing_deferred() {
        note_replayed(index_store, db, key, IndexOn::Json, |_| true);
        return;
    }
    let Some(db_ref) = store.get(db) else {
        return;
    };
    let value = crate::store::get_shard(db_ref, key)
        .read()
        .get(key)
        .and_then(ValueRef::in_memory);
    if let Some(crate::types::KiviDBValue::Json(doc)) = value {
        maybe_index_json(index_store, db, key, &doc.read());
    }
}

/// Bring every index of database `db` that covers `key` up to date with what
/// is there now, whatever it is: for a command that changed a document
/// other than by writing fields of it (`HDEL`, `HINCRBY`, a field that
/// expired), or put one under a key (`RENAME`, `COPY`, `MOVE`, `RESTORE`).
/// A key that holds no document of an index any more leaves it.
///
/// With [`Write::Refresh`], a vector already in the graph is left there: the
/// write did not touch it, and inserting it again would cost an insertion.
pub fn reindex_key(
    index_store: &IndexStore,
    store: &crate::store::Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    how: Write,
) {
    reindex_key_naming(index_store, store, db, key.as_ref(), how, &[]);
}

/// [`reindex_key`] after a command that wrote the fields `named` of the hash
/// (`HDEL`, `HINCRBY`, a field that expired): one of an index's makes the
/// document the last written in its order (see [`moves`]).
pub fn reindex_key_naming(
    index_store: &IndexStore,
    store: &crate::store::Store,
    db: usize,
    key: &[u8],
    how: Write,
    named: &[&[u8]],
) {
    if index_store.none() {
        return;
    }
    if indexing_deferred() {
        // A key that holds nothing now (the old name of a `RENAME`) was
        // not written.
        let there = store
            .get(db)
            .is_some_and(|d| crate::store::get_shard(d, key).read().is_there(key));
        if there {
            note_replayed(index_store, db, key, IndexOn::Hash, |def| {
                moves(def, &[], how, named)
            });
            note_replayed(index_store, db, key, IndexOn::Json, |_| how == Write::Whole);
        }
        return;
    }
    let indexes = index_store.read();
    if !indexes
        .iter()
        .any(|(name, def)| !is_alias(name, def) && def.db_index == db && def.covers(key))
    {
        return;
    }
    let Some(db_ref) = store.get(db) else {
        return;
    };
    let value = {
        let map = crate::store::get_shard(db_ref, key).read();
        match map.look(key) {
            // An index was made that covers it, and its walk is on the way: it
            // reads the value back and indexes it.
            Some((ValueRef::OnDisk(_), _)) => return,
            found => found.map(|(value, _)| value.to_value()),
        }
    };
    for (name, def) in indexes.iter() {
        if is_alias(name, def) || def.db_index != db || !def.covers(key) {
            continue;
        }
        match (&def.on, &value) {
            (IndexOn::Hash, Some(crate::types::KiviDBValue::Hash(hash))) => {
                let pairs: Vec<(String, Arc<[u8]>)> = hash
                    .read()
                    .iter()
                    .filter_map(|(field, value)| {
                        Some((
                            std::str::from_utf8(field).ok()?.to_owned(),
                            value.to_shared(),
                        ))
                    })
                    .collect();
                index_fields(def, &crate::key_bytes::text_of(key), &pairs, how, named);
            }
            (IndexOn::Hash, Some(crate::types::KiviDBValue::HashEx(hash))) => {
                let pairs: Vec<(String, Arc<[u8]>)> = hash
                    .read()
                    .fields
                    .iter()
                    .filter_map(|(field, value)| {
                        Some((
                            std::str::from_utf8(field).ok()?.to_owned(),
                            value.to_shared(),
                        ))
                    })
                    .collect();
                index_fields(def, &crate::key_bytes::text_of(key), &pairs, how, named);
            }
            (IndexOn::Json, Some(crate::types::KiviDBValue::Json(doc))) => {
                let fields = schema_names(project_json(&def.fields, &doc.read()));
                index_fields(def, &crate::key_bytes::text_of(key), &fields, how, named);
            }
            _ => unindex_from(def, &crate::key_bytes::text_of(key)),
        }
    }
}

/// How a write is applied to an index (see [`index_fields`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    /// The fields given were written; the document's others are as they
    /// were (`HSET`).
    Fields,
    /// The fields given are all the document has: a field of the schema not
    /// among them is one it does not hold (a new hash, a JSON document, a
    /// value put under the key whole).
    Whole,
    /// [`Write::Whole`], but a vector the graph already holds for the key is
    /// left there (see [`reindex_key`]).
    Refresh,
}

/// Some fields of a hash in database `db` were written: bring the `ON HASH`
/// indexes of that database that cover its key up to date with them. `how`
/// is [`Write::Whole`] for a hash the write created.
#[cfg(test)]
pub fn maybe_index(
    index_store: &IndexStore,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    fields: &[(String, Arc<[u8]>)],
    how: Write,
) {
    maybe_index_in(index_store, None, db, key, fields, how);
}

fn read_hash_fields(
    store: &crate::store::Store,
    db: usize,
    key: &[u8],
) -> Option<Vec<(String, Arc<[u8]>)>> {
    let db_ref = store.get(db)?;
    let value = crate::store::get_shard(db_ref, key)
        .read()
        .get(key)
        .and_then(ValueRef::in_memory)?;
    match value {
        crate::types::KiviDBValue::Hash(hash) => Some(
            hash.read()
                .iter()
                .filter_map(|(field, value)| {
                    Some((
                        std::str::from_utf8(field).ok()?.to_owned(),
                        value.to_shared(),
                    ))
                })
                .collect(),
        ),
        crate::types::KiviDBValue::HashEx(hash) => Some(
            hash.read()
                .fields
                .iter()
                .filter_map(|(field, value)| {
                    Some((
                        std::str::from_utf8(field).ok()?.to_owned(),
                        value.to_shared(),
                    ))
                })
                .collect(),
        ),
        _ => None,
    }
}

/// The fields a write gave, each with the last value it gave it, which is the one
/// the hash has (`HSET k f 1 f 2`): if it named one more than once, else `None`.
fn last_of_each(fields: &[(String, Arc<[u8]>)]) -> Option<Vec<(String, Arc<[u8]>)>> {
    let again = if fields.len() <= 16 {
        let mut pairs = fields.iter().enumerate();
        pairs.any(|(n, (name, _))| fields[..n].iter().any(|(before, _)| before == name))
    } else {
        let mut seen = ahash::AHashSet::with_capacity(fields.len());
        fields.iter().any(|(name, _)| !seen.insert(name.as_str()))
    };
    if !again {
        return None;
    }
    let mut at: AHashMap<&str, usize> = AHashMap::with_capacity(fields.len());
    let mut out: Vec<(String, Arc<[u8]>)> = Vec::with_capacity(fields.len());
    for (name, value) in fields {
        match at.get(name.as_str()) {
            Some(&n) => out[n].1 = Arc::clone(value),
            None => {
                at.insert(name, out.len());
                out.push((name.clone(), Arc::clone(value)));
            }
        }
    }
    Some(out)
}

fn maybe_index_in(
    index_store: &IndexStore,
    db_store: Option<&crate::store::Store>,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    fields: &[(String, Arc<[u8]>)],
    how: Write,
) {
    let key = key.as_ref();
    if index_store.none() {
        return;
    }
    if indexing_deferred() {
        note_replayed(index_store, db, key, IndexOn::Hash, |def| {
            moves(def, fields, how, &[])
        });
        return;
    }
    let store = index_store.read();
    let key_text = crate::key_bytes::text_of(key);
    let mut full_fields: Option<Vec<(String, Arc<[u8]>)>> = None;
    let mut full_loaded = false;
    let last = std::cell::OnceCell::new();

    for (name, def) in store.iter() {
        if is_alias(name, def)
            || !matches!(def.on, IndexOn::Hash)
            || def.db_index != db
            || !def.covers(key)
        {
            continue;
        }
        let fields = last
            .get_or_init(|| last_of_each(fields))
            .as_deref()
            .unwrap_or(fields);
        // Some fields of a document the index has not met: all of them are
        // indexed, not only those written.
        if how == Write::Fields
            && def.lacks(&key_text)
            && let Some(s) = db_store
        {
            if !full_loaded {
                full_fields = read_hash_fields(s, db, key);
                full_loaded = true;
            }
            if let Some(all_fields) = &full_fields {
                index_fields(def, &key_text, all_fields, Write::Whole, &[]);
                continue;
            }
        }
        if def.filter_expr.is_some()
            && how == Write::Fields
            && FILTERED_ANYWHERE.load(std::sync::atomic::Ordering::Acquire) > 0
            && let Some(s) = db_store
        {
            if !full_loaded {
                full_fields = read_hash_fields(s, db, key);
                full_loaded = true;
            }
            if let Some(all_fields) = &full_fields {
                let wrote_vector = def.fields.iter().any(|f| {
                    matches!(f.field_type, FieldType::Vector { .. })
                        && fields.iter().any(|(n, _)| n == &f.name)
                });
                let named: Vec<&[u8]> = fields.iter().map(|(n, _)| n.as_bytes()).collect();
                let eff_how = if wrote_vector {
                    Write::Whole
                } else {
                    Write::Refresh
                };
                index_fields(def, &key_text, all_fields, eff_how, &named);
                continue;
            }
        }
        index_fields(def, &key_text, fields, how, &[]);
    }
}

thread_local! {
    /// The numbers the document under the old name of a `RENAME` had, by
    /// its indexes' postings ([`renaming`]), for [`renamed`] to give the
    /// document under the new name. Set and taken by one command on its
    /// thread.
    static RENAMING: std::cell::RefCell<Vec<(postings::SharedPostings, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A `RENAME` is about to take the document at `from` (database `db`) out:
/// the number it has in each index is kept for [`renamed`]. Called by the
/// command, which holds the order of both keys, before it moves the value.
pub fn renaming(index_store: &IndexStore, db: usize, from: &[u8]) {
    RENAMING.with(|numbers| numbers.borrow_mut().clear());
    if indexing_deferred() || index_store.none() {
        return;
    }
    let text = crate::key_bytes::text_of(from);
    let store = index_store.read();
    let mut numbers = Vec::new();
    for (name, def) in store.iter() {
        if is_alias(name, def) || def.db_index != db || !def.gives_ids() || !def.covers(from) {
            continue;
        }
        if let Some(number) = def.postings.read().number_of(&text) {
            numbers.push((Arc::clone(&def.postings), number));
        }
    }
    RENAMING.with(|kept| *kept.borrow_mut() = numbers);
}

/// `from` was renamed to `to` in database `db` (`RENAME`): each index of
/// the new key gives its document the number the old key's had there
/// ([`renaming`]), so that it keeps its place in the index's order; in a
/// replay that puts indexing off, the walk after it does so.
pub fn renamed(index_store: &IndexStore, db: usize, from: &[u8], to: &[u8]) {
    let numbers = RENAMING.with(|kept| std::mem::take(&mut *kept.borrow_mut()));
    if index_store.none() {
        return;
    }
    let (from, to_text) = (
        crate::key_bytes::text_of(from),
        crate::key_bytes::text_of(to),
    );
    let deferred = indexing_deferred();
    let store = index_store.read();
    for (name, def) in store.iter() {
        if is_alias(name, def) || def.db_index != db || !def.gives_ids() || !def.covers(to) {
            continue;
        }
        if deferred {
            let mut postings = def.postings.write();
            postings.replayed_rename(&from, &to_text);
            def.postings.done(postings);
        } else if let Some((_, number)) = numbers
            .iter()
            .find(|(postings, _)| Arc::ptr_eq(postings, &def.postings))
        {
            let mut postings = def.postings.write();
            postings.carry(&to_text, *number);
            def.postings.done(postings);
        }
    }
}

/// Whether a write makes the document the last written in `def`'s order of
/// its documents (see `postings::KeyOrder`), as in Redis: one put under its
/// key whole, or one that names a field of the index (`fields` written, or
/// `named` by the command), even with the value it had. A write of other
/// fields of a hash leaves it where it is.
fn moves(def: &IndexDef, fields: &[(String, Arc<[u8]>)], how: Write, named: &[&[u8]]) -> bool {
    match how {
        Write::Whole => true,
        Write::Fields => fields
            .iter()
            .any(|(name, _)| def.fields.iter().any(|f| f.name == *name)),
        Write::Refresh => named
            .iter()
            .any(|name| def.fields.iter().any(|f| f.name.as_bytes() == *name)),
    }
}

/// A replay that puts indexing off wrote the document at `key` (of an index
/// `on`): each index of it that the write `moves` in notes it, for the walk
/// after the replay to put the documents in in the order of their writes.
fn note_replayed(
    index_store: &IndexStore,
    db: usize,
    key: &[u8],
    on: IndexOn,
    moves: impl Fn(&IndexDef) -> bool,
) {
    let store = index_store.read();
    for (name, def) in store.iter() {
        if is_alias(name, def)
            || def.on != on
            || def.db_index != db
            || !def.gives_ids()
            || !def.covers(key)
            || !moves(def)
        {
            continue;
        }
        def.postings
            .write()
            .replayed(&crate::key_bytes::text_of(key));
    }
}

/// The fields of a JSON document's projection, by the names the schema
/// gives them, which are text.
fn schema_names(projected: Fields) -> Vec<(String, Arc<[u8]>)> {
    projected
        .into_iter()
        .filter_map(|(name, value)| Some((String::from_utf8(name).ok()?, value)))
        .collect()
}

/// Whether an `ON HASH` index of database `db` left the document at `key`
/// out, and `pairs` write one of that index's GEO fields.
fn refused_given_geo(
    index_store: &IndexStore,
    db: usize,
    key: &[u8],
    pairs: &[[&[u8]; 2]],
) -> bool {
    if REFUSED_ANYWHERE.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return false;
    }
    let indexes = index_store.read();
    let text = crate::key_bytes::text_of(key);
    indexes.iter().any(|(name, def)| {
        def.has_geo
            && !def.refusals.is_empty()
            && !is_alias(name, def)
            && def.db_index == db
            && def.covers(key)
            && def.refusals.refused(&text)
            && def
                .fields
                .iter()
                .filter(|f| matches!(f.field_type, FieldType::Geo))
                .any(|f| pairs.iter().any(|[field, _]| *field == f.name.as_bytes()))
    })
}

/// [`maybe_index`] of a command's own `[field, value]` pairs (`HSET`,
/// `HSETEX`, `HIMPORT SET`), each field its bytes: copied only when an index
/// may cover the key. A schema names its fields in UTF-8, so a field whose
/// name is not UTF-8 is no field of any index, and is not passed on.
pub fn maybe_index_pairs(
    index_store: &IndexStore,
    store: &crate::store::Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    pairs: &[[&[u8]; 2]],
    how: Write,
) {
    if index_store.none() {
        return;
    }
    // A document an index left out (a GEO field that held no point), given
    // a value for that field: it may be one the index can hold now, and
    // then all its fields are to be indexed, not only those written. So the
    // whole document is read, for every index of its key.
    if how == Write::Fields && refused_given_geo(index_store, db, key.as_ref(), pairs) {
        reindex_key(index_store, store, db, key, Write::Whole);
        return;
    }
    let fields: Vec<(String, Arc<[u8]>)> = pairs
        .iter()
        .filter_map(|[field, value]| {
            let name = std::str::from_utf8(field).ok()?;
            Some((name.to_owned(), Arc::from(*value)))
        })
        .collect();
    maybe_index_in(index_store, Some(store), db, key, &fields, how);
}

/// Index `fields` of the document at `key` in `def`: the words of its TEXT
/// fields, its TAG and NUMERIC values, and its vectors. `named`: the fields
/// a [`Write::Refresh`] names (see [`moves`]).
fn index_fields(
    def: &IndexDef,
    key: &str,
    fields: &[(String, Arc<[u8]>)],
    how: Write,
    named: &[&[u8]],
) {
    #[cfg(test)]
    crate::test_hooks::at("index_fields: fields read");
    let whole = how != Write::Fields;

    if !matches_filter_pairs(def, key, fields) {
        unindex_from(def, key);
        return;
    }

    // ── A document the index cannot hold ────────────────────────────────────
    //
    // A GEO field whose value is no point keeps the whole document out, as
    // in Redis: it is taken out of everything and counted as a failure. A
    // document left out stays out until a write makes it whole again; a
    // write of its other fields alone is refused again, and counted
    // (`maybe_index_pairs` indexes the whole document when a write gives it
    // a GEO field's value). The check is general: a NUMERIC field could be
    // made to refuse its document the same way.
    if def.refuses() {
        if let Some(why) = refusal(def, fields) {
            unindex_from(def, key);
            def.refusals.refuse(key, why);
            return;
        }
        if def.refusals.refused(key) {
            if !whole {
                def.refusals.refuse_again(key);
                return;
            }
            def.refusals.admit(key);
        }
    }

    // ── The words of the TEXT fields written ────────────────────────────────
    //
    // Each TEXT field written replaces what it held before: its words,
    // stopwords left out, with their stems (see `IndexDef::write_text`).
    // Read before any lock is taken.
    let mut changes: Vec<(u16, Vec<String>)> = Vec::new();
    let mut restemmed: Vec<(u16, bool, bool)> = Vec::new();
    let mut language = def.language.language;
    if def.text_fields().next().is_some() {
        let before = (def.language.field.is_some() && !whole).then(|| {
            def.doc_languages
                .read()
                .get(key)
                .copied()
                .unwrap_or(def.language.language)
        });
        language = def.doc_language(key, fields, whole);
        for (number, f) in def.text_fields().enumerate() {
            let number = number as u16;
            let Some((_, raw)) = fields.iter().find(|(n, _)| n == &f.name) else {
                if whole {
                    changes.push((number, Vec::new()));
                } else if before.is_some_and(|before| before != language) {
                    // The document's language changed and this field did
                    // not: its words are stemmed again in the new one.
                    restemmed.push((number, !f.options.nostem, f.options.phonetic.is_some()));
                }
                continue;
            };
            let tokens: Vec<String> = match std::str::from_utf8(raw) {
                Ok(s) => stem::index_words(def, f, language, s),
                Err(_) => Vec::new(),
            };
            changes.push((number, tokens));
        }
    }

    // ── Document id, TAG and NUMERIC postings ───────────────────────────────
    //
    // Every document of the index is given an id, whatever it holds: `*`
    // and `NOT` are in terms of all of them, and the TEXT index is too. A
    // write that finds a query reading them is queued, not kept waiting (see
    // `postings`): its vector then learns its id when a filtered search
    // first asks. Its words (inverted index, vocabulary, BM25 statistics) go
    // with it: the postings write them with the id they give it, under their
    // lock, at once or when the queue is applied (see `postings::WithId`).
    let doc = if def.gives_ids() {
        let mut words = def.text_write(changes, restemmed, language);
        if def.has_shape {
            words = with_shapes(def, key, fields, words);
        }
        let moves = moves(def, fields, how, named);
        def.postings.write_fields(key, fields, whole, moves, words)
    } else {
        def.docs.add(key);
        postings::NO_DOC
    };

    {
        // ── Update live vector indexes ────────────────────────────────────────
        //
        // Walk every VECTOR field in this index's schema. Each one may have
        // a value in the incoming HSET fields; insert into that field's
        // LiveIndex. Fields without a value in this HSET are simply skipped.
        for f in &def.fields {
            let (dim, data_type, metric) = match &f.field_type {
                FieldType::Vector {
                    dim,
                    data_type,
                    metric,
                    ..
                } => (*dim, *data_type, metric.clone()),
                _ => continue,
            };
            let Some(live) = def.indexes.get(&f.name) else {
                continue;
            };
            let given = fields.iter().find(|(n, _)| n == &f.name);
            let blob = given.map(|(_, b)| &**b).filter(|b| data_type.fits(b, dim));
            let Some(blob) = blob else {
                // The document holds no vector there (any more): not the field,
                // or a value of another length, which is none.
                if whole || given.is_some() {
                    unindex_vector(live, key);
                }
                continue;
            };
            let idx = match live {
                LiveIndex::Flat(idx) => {
                    beside::note_flat_write();
                    // Decoded into its slot.
                    idx.insert_with(key, dim, doc, |slot| data_type.decode_into(blob, slot));
                    continue;
                }
                LiveIndex::Hnsw(idx) => idx,
            };
            beside::note_write();
            let Some(vec) = data_type.decode(blob, dim) else {
                continue;
            };
            if how == Write::Refresh
                && (idx.backlog.holds(key) || idx.key_to_id.read().contains_key(key))
            {
                continue;
            }
            // Once per command, whatever it writes to how many indexes; the
            // walks over the keys do not come here.
            backlog::count_write();
            backlog::write(idx, key, vec, &metric, doc);
        }
    }
}

/// `then` and, after it, the shapes of the GEOSHAPE fields among `fields`
/// put in the postings with the document's id, in the same hold of their
/// lock. Each is parsed here, before the lock is taken; one that cannot be
/// read is counted as a failure, and the field holds no shape.
fn with_shapes(
    def: &IndexDef,
    key: &str,
    fields: &[(String, Arc<[u8]>)],
    then: Option<postings::WithId>,
) -> Option<postings::WithId> {
    let shapes: Vec<(String, Option<Arc<shape::Kept>>)> = def
        .fields
        .iter()
        .filter_map(|f| {
            let FieldType::GeoShape { flat } = f.field_type else {
                return None;
            };
            let (_, raw) = fields.iter().find(|(name, _)| *name == f.name)?;
            Some((f.name.clone(), keep_shape(def, f, key, Some(raw), flat)))
        })
        .collect();
    if shapes.is_empty() {
        return then;
    }
    Some(Box::new(move |postings, id| {
        if let Some(then) = then {
            then(postings, id);
        }
        for (field, kept) in shapes {
            postings.set_shape(&field, id, kept);
        }
    }))
}

/// The words TEXT field `number` of document `doc` holds in `text`, stemmed
/// again in `language` if the field `stems`: `None` if it holds none.
fn restem(
    text: &text::TextIndex,
    doc: u32,
    number: u16,
    stems: bool,
    phonetic: bool,
    language: stem::Language,
) -> Option<Vec<String>> {
    let words = text.field_words(doc, number)?;
    let min_phonetic = if phonetic {
        crate::commands::search_tools::config_number("MIN_PHONETIC_TERM_LEN", 3) as usize
    } else {
        0
    };
    let mut tokens = Vec::with_capacity(words.len() * 2);
    for word in words {
        let stemmed = if stems {
            stem::index_stem(language, &word)
        } else {
            None
        };
        let code = if phonetic {
            phonetic::term_of(&word, min_phonetic)
        } else {
            None
        };
        tokens.push(word);
        tokens.extend(code);
        if let Some(s) = stemmed {
            tokens.push(format!("{}{s}", stem::STEM_PREFIX));
        }
    }
    Some(tokens)
}

/// Take the vector of the document at `key` out of a vector index: from a
/// FLAT index, at once; from a graph, by deleting its node in place.
fn unindex_vector(live: &LiveIndex, key: &str) {
    match live {
        LiveIndex::Flat(idx) => idx.remove(key),
        LiveIndex::Hnsw(idx) => {
            idx.unlink(key);
            if let Some(shadow) = idx.shadow() {
                shadow.mirror(key, None, &DistanceMetric::L2, postings::NO_DOC);
            }
        }
    }
}

/// Why `fields` keep their document out of `def`, if they do: a GEO field
/// whose value is no point (`geo::points`).
fn bytes_to_expr_value(bytes: &[u8], json: bool) -> crate::commands::expr::Value {
    match std::str::from_utf8(bytes) {
        Ok("true") if json => crate::commands::expr::Value::Bool(true),
        Ok("false") if json => crate::commands::expr::Value::Bool(false),
        Ok(s) => crate::commands::expr::Value::Str(s.to_owned()),
        Err(_) => crate::commands::expr::Value::Nil,
    }
}

/// What the log says of an index whose `FILTER`, from a snapshot, the log or
/// another node, does not read.
pub(crate) fn unreadable_filter(index: &str, why: &str) -> String {
    format!(
        "The FILTER of the search index `{index}` cannot be read ({why}). The index is kept, and \
         holds no document: drop it with FT.DROPINDEX and create it again"
    )
}

/// [`crate::commands::expr::eval_index_filter`] for `def`, whose `FILTER` is
/// `expr`.
fn accepted(
    def: &IndexDef,
    expr: &Option<crate::commands::expr::Expr>,
    lookup: &dyn Fn(&str) -> crate::commands::expr::Value,
) -> bool {
    expr.as_ref().is_some_and(|expr| {
        crate::commands::expr::eval_index_filter(expr, lookup, &|name| {
            def.fields
                .iter()
                .any(|f| f.attribute() == name && matches!(f.field_type, FieldType::Numeric))
        })
    })
}

/// Whether `doc` satisfies `def.filter_expr` (always `true` when no `FILTER` is set).
pub fn matches_filter_doc(def: &IndexDef, key: &str, doc: &DocFields<'_>) -> bool {
    let Some(expr) = def.filter_expr.as_deref() else {
        return true;
    };
    let json = matches!(def.on, IndexOn::Json);
    accepted(def, expr, &|name| {
        if name == "__key" {
            return crate::commands::expr::Value::Str(key.to_owned());
        }
        if let Some(field) = def.fields.iter().find(|f| f.attribute() == name) {
            return match doc.get_bytes(&field.name) {
                Some(bytes) => bytes_to_expr_value(bytes, json),
                None => crate::commands::expr::Value::Nil,
            };
        }
        if !json && let Some(bytes) = doc.get_bytes(name) {
            return bytes_to_expr_value(bytes, false);
        }
        crate::commands::expr::Value::Nil
    })
}

pub(crate) fn matches_filter_pairs(
    def: &IndexDef,
    key: &str,
    fields: &[(String, Arc<[u8]>)],
) -> bool {
    let Some(expr) = def.filter_expr.as_deref() else {
        return true;
    };
    let json = matches!(def.on, IndexOn::Json);
    accepted(def, expr, &|name| {
        if name == "__key" {
            return crate::commands::expr::Value::Str(key.to_owned());
        }
        if let Some(field) = def.fields.iter().find(|f| f.attribute() == name) {
            return match fields.iter().find(|(n, _)| n == &field.name) {
                Some((_, bytes)) => bytes_to_expr_value(bytes, json),
                None => crate::commands::expr::Value::Nil,
            };
        }
        if !json && let Some((_, bytes)) = fields.iter().find(|(n, _)| n == name) {
            return bytes_to_expr_value(bytes, false);
        }
        crate::commands::expr::Value::Nil
    })
}

fn refusal(def: &IndexDef, fields: &[(String, Arc<[u8]>)]) -> Option<String> {
    if !def.refuses() {
        return None;
    }
    let json = matches!(def.on, IndexOn::Json);
    def.fields.iter().find_map(|f| {
        let raw = || {
            fields
                .iter()
                .find(|(name, _)| name == &f.name)
                .map(|(_, raw)| raw)
        };
        match f.field_type {
            FieldType::Geo => geo::points(raw()?, json).err(),
            FieldType::GeoShape { .. } if json => shape::json_refusal(raw()?),
            _ => None,
        }
    })
}

/// The document at `key` has left `def`: its vectors, then its words, then
/// its postings and its id (the order a filtered search relies on: see
/// [`HnswNode::doc`]; the words are in terms of the id).
fn unindex_from(def: &IndexDef, key: &str) {
    for live in def.indexes.values() {
        unindex_vector(live, key);
    }
    // The words are taken out by the postings, before they give the id back.
    if def.gives_ids() {
        def.postings.remove(key, def.text_removal());
    } else {
        def.docs.remove(key);
    }
    def.forget_language(key);
    def.refusals.admit(key);
}

// ── Keys that expire on being read ───────────────────────────────────────────
//
// A key found expired by a read is deleted there and then (`helpers::
// delete_key_if_expired`), where there is no index store to hand. Each
// server's store is paired with its index store here, so that the key leaves
// its indexes too: before, it stayed in the graph and was still found by a
// KNN query.

static INDEX_STORES: RwLock<Vec<(usize, IndexStore)>> = RwLock::new(Vec::new());

pub(crate) fn store_id(store: &crate::store::Store) -> usize {
    Arc::as_ptr(store) as *const () as usize
}

/// Pair a server's store with its index store.
pub fn register_index_store(store: &crate::store::Store, index_store: &IndexStore) {
    let id = store_id(store);
    let mut stores = INDEX_STORES.write();
    stores.retain(|(other, _)| *other != id);
    stores.push((id, Arc::clone(index_store)));
}

/// `key` of database `db` of the store at address `id` ([`store_id`])
/// expired and was deleted: out of its indexes too.
pub fn unindex_expired_in(id: usize, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) {
    let index_store = INDEX_STORES
        .read()
        .iter()
        .find(|(other, _)| *other == id)
        .map(|(_, index_store)| Arc::clone(index_store));
    if let Some(index_store) = index_store {
        maybe_unindex(&index_store, db, key);
    }
}

/// The store took the documents under `keys` of database `db` of the store
/// at address `id` ([`store_id`]) out, or put values of another kind over
/// them, whatever commands did so: each leaves every index that covers it.
/// But the indexes of the kind of document the key holds now (`holds`),
/// which the write that put it there brings up to date.
///
/// Called once the shard is let go of, by the write still holding its keys'
/// order: every command that writes a document holds that whole, and so
/// waits for this.
pub fn documents_left<'a>(
    id: usize,
    db: usize,
    keys: impl Iterator<Item = &'a [u8]>,
    holds: impl Fn(&[u8]) -> Option<IndexOn>,
) {
    let index_store = INDEX_STORES
        .read()
        .iter()
        .find(|(other, _)| *other == id)
        .map(|(_, index_store)| Arc::clone(index_store));
    let Some(index_store) = index_store else {
        return;
    };
    if indexing_deferred() || index_store.none() {
        return;
    }
    // Each key's shard is read before the indexes' lock is taken, never
    // under it: a writer of the indexes waiting for this to let go of them
    // would otherwise wait for whoever holds that shard too.
    let keys: Vec<(&[u8], Option<IndexOn>)> = keys.map(|key| (key, holds(key))).collect();
    let indexes = index_store.read();
    for (key, now) in keys {
        for (name, def) in indexes.iter() {
            if now.as_ref() == Some(&def.on)
                || is_alias(name, def)
                || def.db_index != db
                || !def.covers(key)
            {
                continue;
            }
            unindex_from(def, &crate::key_bytes::text_of(key));
        }
    }
}

// ── Keys on their way out of the indexes ─────────────────────────────────────
//
// An expiry takes a key out of the store under its shard's lock, and out of
// its indexes once that lock is let go of: taken out under it, a vector would
// wait there for a KNN query's hold of the graph, and every write to the
// shard behind it. In between, the key is gone from the store and its
// document still in the postings. A count read off the postings (FT.SEARCH
// ... LIMIT 0 0) leaves out the keys past their time that nothing has deleted
// yet, found in the shards' lists of keys with a time to live; a key the
// expiry had taken was in no list, and counted (#249). So the expiry marks
// the key leaving before it lets go of the shard, and unmarks it once the
// key has left its indexes (its postings' removal applied, or queued for
// whoever takes their lock next); the count leaves out the keys marked too.
//
// Only where the key's database has an index: elsewhere nothing is marked.
// The marks' lock is taken last, with nothing waited for under it.

/// Keys marked leaving: the store's address ([`store_id`]), the database,
/// the key.
static LEAVING: parking_lot::Mutex<Vec<(usize, usize, Box<str>)>> =
    parking_lot::Mutex::new(Vec::new());

/// Whether `index_store` has an index of database `db`: whether a key of it
/// that expires is marked leaving ([`mark_leaving`]).
///
/// Asked with the keys' write order held. Held shared (a hash write that
/// found no index, and expires its fields), the write is over before a
/// first index is added ([`Indexes::write_to_add`]); held whole, it falls
/// before or after a walk's visit of each key, as any write does (#570).
pub fn has_index_of(index_store: &IndexStore, db: usize) -> bool {
    !index_store.none() && index_store.read().values().any(|def| def.db_index == db)
}

/// The index store of the store at address `id` ([`store_id`]), if it has an
/// index of database `db`.
pub fn indexes_of(id: usize, db: usize) -> Option<IndexStore> {
    let index_store = INDEX_STORES
        .read()
        .iter()
        .find(|(other, _)| *other == id)
        .map(|(_, index_store)| Arc::clone(index_store))?;
    has_index_of(&index_store, db).then_some(index_store)
}

/// `key` of database `db` of the store at address `id` is gone from the
/// store and not yet from its indexes: under the shard's lock that took it.
pub fn mark_leaving(id: usize, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) {
    let key: Box<str> = crate::key_bytes::text_of(key.as_ref()).into();
    LEAVING.lock().push((id, db, key));
}

/// `key` has left its indexes: what [`mark_leaving`] marked, unmarked.
pub fn unmark_leaving(id: usize, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) {
    let key = crate::key_bytes::text_of(key.as_ref());
    let key: &str = &key;
    let mut leaving = LEAVING.lock();
    if let Some(at) = leaving
        .iter()
        .position(|(i, d, k)| *i == id && *d == db && **k == *key)
    {
        leaving.swap_remove(at);
    }
}

/// The keys of database `db` of the store at address `id` marked leaving.
pub fn leaving(id: usize, db: usize) -> Vec<Box<str>> {
    LEAVING
        .lock()
        .iter()
        .filter(|(i, d, _)| *i == id && *d == db)
        .map(|(_, _, key)| key.clone())
        .collect()
}

#[cfg(test)]
mod leaving_tests {
    use super::*;

    #[test]
    fn a_key_is_leaving_from_its_mark_to_its_unmark() {
        // An address no store has.
        let id = usize::MAX - 249;
        assert!(leaving(id, 0).is_empty());
        mark_leaving(id, 0, "a");
        mark_leaving(id, 0, "b");
        mark_leaving(id, 1, "a");
        let mut keys = leaving(id, 0);
        keys.sort();
        assert_eq!(keys, vec![Box::from("a"), Box::from("b")]);
        unmark_leaving(id, 0, "a");
        assert_eq!(leaving(id, 0), vec![Box::from("b")]);
        assert_eq!(leaving(id, 1), vec![Box::from("a")]);
        unmark_leaving(id, 0, "b");
        unmark_leaving(id, 1, "a");
        assert!(leaving(id, 0).is_empty());
        assert!(leaving(id, 1).is_empty());
    }
}

#[cfg(test)]
mod indexes_tests {
    use super::*;

    fn schema(name: &str) -> IndexDef {
        IndexSchema {
            name: name.into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: Vec::new(),
            fields: Vec::new(),
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def()
    }

    /// `none` is what the map holds whenever the lock is free, and false
    /// for as long as anything holds it to change it (#544).
    #[test]
    fn none_follows_the_map_and_is_false_while_it_is_changed() {
        let store = new_index_store();
        assert!(store.none());
        {
            let mut indexes = store.write();
            assert!(!store.none(), "held to change: not none");
            indexes.insert("idx".into(), schema("idx"));
        }
        assert!(!store.none());
        set_alias(&mut store.write(), "al", &schema("idx"));
        assert!(!store.none());
        {
            let indexes = store.write();
            assert!(!store.none());
            drop(indexes);
        }
        assert!(!store.none(), "still has its index");
        assert!(remove_index(&mut store.write(), "idx"));
        assert!(store.none(), "the index and its alias are gone");
        assert!(store.read().is_empty());
        {
            let _held = store.write();
            assert!(!store.none());
        }
        assert!(store.none(), "nothing was added");
        store.write().insert("other".into(), schema("other"));
        assert!(has_index_of(&store, 0));
        assert_eq!(drop_all_indexes(&store), 1);
        assert!(store.none());
        assert!(!has_index_of(&store, 0));
    }

    /// The first index is added only once every write that holds a key's
    /// order (a hash write that found no index holds it shared) is done;
    /// meanwhile `none` is false, so a write that asks then takes its order
    /// whole (#570). With an index there, nothing is waited for.
    #[test]
    fn the_first_index_waits_for_the_writes_that_found_none() {
        use std::sync::atomic::Ordering::SeqCst;
        use std::time::{Duration, Instant};
        let store = new_index_store();
        // An `HSET` that found no index, holding its key's order shared.
        let writing = crate::write_order::lock_key_shared(0, b"doc:570");
        let added = Arc::new(AtomicBool::new(false));
        let adder = {
            let (store, added) = (Arc::clone(&store), Arc::clone(&added));
            crate::cpus::spawn(move || {
                store
                    .write_to_add()
                    .unwrap()
                    .insert("idx".into(), schema("idx"));
                added.store(true, SeqCst);
            })
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while store.none() {
            assert!(Instant::now() < deadline, "none never became false");
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            !added.load(SeqCst),
            "added beside a write that found no index"
        );
        assert!(store.read().is_empty());
        assert!(!store.none(), "none while the adder waits");
        drop(writing);
        adder.join().unwrap();
        assert!(store.read().contains_key("idx"));
        assert!(!store.none());

        let writing = crate::write_order::lock_key_shared(0, b"doc:570");
        let more = Arc::clone(&store);
        crate::cpus::spawn(move || {
            more.write_to_add()
                .unwrap()
                .insert("other".into(), schema("other"));
        })
        .join()
        .unwrap();
        drop(writing);
        assert_eq!(drop_all_indexes(&store), 2);
        assert!(store.none());
    }
}

// ── Distance functions ───────────────────────────────────────────────────────
//
// Each is one pass of a kernel in `simd`: AVX-512, AVX2 with FMA, or NEON,
// picked at run time, or eight independent sums where there is none. The
// sequential `iter().map().sum()` these replace could not be vectorised: the
// compiler may not reorder float additions.

pub fn dist_l2_sq(a: &[f32], b: &[f32]) -> f32 {
    simd::l2_sq(a, b)
}

pub fn dist_cosine(a: &[f32], b: &[f32]) -> f32 {
    let (dot, na, nb) = simd::dot_norms(a, b);
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 {
        return 1.0;
    }
    1.0 - (dot / denom)
}

pub fn dist_ip(a: &[f32], b: &[f32]) -> f32 {
    1.0 - simd::dot(a, b)
}

pub fn distance(metric: &DistanceMetric, a: &[f32], b: &[f32]) -> f32 {
    match metric {
        DistanceMetric::L2 => dist_l2_sq(a, b),
        DistanceMetric::Cosine => dist_cosine(a, b),
        DistanceMetric::InnerProduct => dist_ip(a, b),
    }
}

/// Fast cosine distance for pre-normalized (unit-length) vectors.
/// Cosine vectors are normalized to unit length at ingestion, so the
/// denominator is always 1.0 and we skip the two sqrt() calls entirely.
/// For L2 and InnerProduct the behaviour is identical to `distance`.
#[inline(always)]
pub(crate) fn distance_prenorm(metric: &DistanceMetric, a: &[f32], b: &[f32]) -> f32 {
    match metric {
        DistanceMetric::Cosine => dist_ip(a, b), // |a|=|b|=1 → 1 – dot(a,b)
        DistanceMetric::L2 => dist_l2_sq(a, b),
        DistanceMetric::InnerProduct => dist_ip(a, b),
    }
}

/// Normalize a vector to unit length in-place (for cosine ingestion).
fn normalize_to_unit(mut v: Vec<f32>) -> Vec<f32> {
    let mag = simd::norm_sq(&v).sqrt();
    if mag > 0.0 {
        for x in &mut v {
            *x /= mag;
        }
    }
    v
}

/// A query made ready to be measured against many stored vectors: for a
/// cosine, scaled to unit length once, so that each distance after is one
/// pass that leaves out the query's own norm.
pub struct PreparedQuery<'a> {
    metric: &'a DistanceMetric,
    vector: std::borrow::Cow<'a, [f32]>,
}

impl<'a> PreparedQuery<'a> {
    pub fn new(metric: &'a DistanceMetric, query: &'a [f32]) -> Self {
        let vector = match metric {
            DistanceMetric::Cosine => std::borrow::Cow::Owned(normalize_to_unit(query.to_vec())),
            _ => std::borrow::Cow::Borrowed(query),
        };
        Self { metric, vector }
    }

    pub fn metric(&self) -> &DistanceMetric {
        self.metric
    }

    /// The query as it is measured: of unit length for a cosine.
    pub fn vector(&self) -> &[f32] {
        &self.vector
    }

    /// The distance to a vector stored as it was given (a FLAT index):
    /// what [`distance`] gives on the query as it was.
    #[inline]
    pub fn to_raw(&self, stored: &[f32]) -> f32 {
        match self.metric {
            DistanceMetric::Cosine => {
                let (dot, nb) = simd::dot_norm_b(&self.vector, stored);
                if nb == 0.0 {
                    // A zero vector on either side, as `dist_cosine` has it.
                    return 1.0;
                }
                1.0 - dot / nb.sqrt()
            }
            DistanceMetric::L2 => dist_l2_sq(&self.vector, stored),
            DistanceMetric::InnerProduct => dist_ip(&self.vector, stored),
        }
    }

    /// The distance to a vector an HNSW graph holds: of unit length for a
    /// cosine.
    #[inline]
    pub fn to_unit(&self, stored: &[f32]) -> f32 {
        distance_prenorm(self.metric, &self.vector, stored)
    }
}

// A result from KNN search
#[derive(Debug)]
pub struct KnnResult {
    pub key: String,
    pub score: f32,
}

// ── The f32 ordering problem ─────────────────────────────────────────────────
//
// Rust's BinaryHeap requires Ord. f32 does NOT implement Ord because NaN
// breaks total ordering (NaN != NaN). We wrap f32 in a newtype and implement
// Ord ourselves, treating NaN as greater than everything (i.e. worst score).
// This is a common Rust pattern whenever you need to sort/heap floats.

// #[derive(PartialEq)]
// struct OrdF32(f32);

// impl Eq for OrdF32 {}

// impl PartialOrd for OrdF32 {
//     fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
//         Some(self.cmp(other))
//     }
// }

// impl Ord for OrdF32 {
//     fn cmp(&self, other: &Self) -> std::cmp::Ordering {
//         // total_cmp is stable since Rust 1.62 — handles NaN/inf correctly
//         self.0.total_cmp(&other.0)
//     }
// }

pub fn knn_flat(
    index: &VectorIndex,
    query: &[f32],
    k: usize,
    metric: &DistanceMetric,
) -> Vec<KnnResult> {
    // The blocks read in order, the nearest `k` kept as they come: see
    // `flat`. Which of equal distances are kept, and their order, follow
    // the slots; before the slots, a hash map's order decided.
    let prepared = PreparedQuery::new(metric, query);
    index.nearest(&prepared, k, None).0
}

/// Algorithm 4 from the HNSW paper — heuristic neighbor selection.
///
/// The greedy approach (take the M closest) clusters neighbors in the same
/// direction in high-dimensional spaces. This hurts recall badly at 100D+.
///
/// The heuristic: accept a candidate only if it is closer to the query `q`
/// than it is to every already-accepted result neighbor. This ensures the
/// M selected neighbors "fan out" across the local neighborhood rather than
/// piling up in one direction.
///
/// `candidates` — (dist_to_q, node_id), sorted ascending by dist_to_q.
/// `keep_pruned` — if true, fill remaining slots with the discarded set so
///                 we always return exactly m_max neighbors when possible.
/// Choose up to `m_max` of `candidates` as a node's neighbours. Like the
/// search, it offers its read lock to a waiting writer every few candidates.
fn select_neighbors_heuristic(
    slots: &slots::Slots,
    nodes: &mut NodesGuard<'_>,
    candidates: &[(f32, u32)],
    m_max: usize,
    metric: &DistanceMetric,
    keep_pruned: bool,
) -> Vec<u32> {
    let mut result: Vec<(f32, u32)> = Vec::with_capacity(m_max);
    let mut discarded: Vec<(f32, u32)> = Vec::new();
    let next_lines = PREFETCH_NEXT;
    let measure = slots.measure(metric);

    'cand: for (i, &(d_to_q, cand_id)) in candidates.iter().enumerate() {
        if result.len() >= m_max {
            break;
        }
        if i > 0 && i.is_multiple_of(EXPANSIONS_PER_YIELD) {
            parking_lot::RwLockReadGuard::bump(nodes);
        }
        if let Some(&(_, next)) = candidates.get(i + 1) {
            slots.prefetch(next as usize, next_lines);
        }
        let cand = cand_id as usize;
        if !slots.is_live(cand) {
            continue;
        }
        let cand_vec = slots.vector(cand);
        // Key heuristic check: is the candidate closer to q than to any
        // already-selected result neighbor?  If a result neighbor is closer
        // to the candidate than q is, the candidate is "dominated" — the
        // result neighbor already covers that direction better.
        for &(_, sel_id) in &result {
            let d_cand_to_sel = measure.dist(cand_vec, slots.vector(sel_id as usize));
            if d_cand_to_sel < d_to_q {
                discarded.push((d_to_q, cand_id));
                continue 'cand;
            }
        }
        result.push((d_to_q, cand_id));
    }

    // Fill remaining capacity from the pruned set so we don't leave a node
    // with fewer connections than intended (sparse graphs hurt recall too).
    if keep_pruned {
        for &(d, id) in &discarded {
            if result.len() >= m_max {
                break;
            }
            result.push((d, id));
        }
    }

    result.into_iter().map(|(_, id)| id).collect()
}

/// The `m_max` of `ids` nearest the vector `of`, nearest first: the
/// neighbours a node keeps when one more is linked to it than it has room
/// for and the list pruned during the search is out of date.
fn nearest_of(
    slots: &slots::Slots,
    metric: &DistanceMetric,
    of: &[f32],
    ids: &[u32],
    m_max: usize,
) -> Vec<u32> {
    BACKLINK_SCRATCH.with(|cell| {
        let mut scored = cell.borrow_mut();
        scored.clear();
        scored.reserve(ids.len());
        for &id in ids {
            if !slots.is_live(id as usize) {
                continue;
            }
            scored.push((slots.dist(metric, of, slots.vector(id as usize)), id));
        }
        scored.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        scored.truncate(m_max);
        scored.iter().map(|&(_, id)| id).collect()
    })
}

/// Insert a new vector into the HNSW index.
pub fn hnsw_insert(index: &Arc<HnswIndex>, key: String, vector: Vec<f32>, metric: &DistanceMetric) {
    hnsw_insert_doc(index, key, vector, metric, postings::NO_DOC);
}

/// A forward neighbour that will overflow when it receives its back-link,
/// pruned during the search: (neighbour id, layer, its neighbours as the
/// search saw them, the list to replace them with). The new node is not in
/// the graph yet, so the list names it [`NEW_NODE`].
type PrecomputedBacklink = (u32, usize, Vec<u32>, Vec<u32>);
const NEW_NODE: u32 = u32::MAX;

/// [`hnsw_insert`] of the vector of the document whose id is `doc`, here and
/// now: a vector of the key's waiting in the backlog is dropped, this one
/// being the later.
pub fn hnsw_insert_doc(
    index: &Arc<HnswIndex>,
    key: String,
    vector: Vec<f32>,
    metric: &DistanceMetric,
    doc: u32,
) {
    let _key = index.backlog.lock_key(&key);
    let seen = index.backlog.ticket(&key);
    insert_unit(index, key.clone(), as_stored(metric, vector), metric, doc);
    index.backlog.forget(&key, seen);
}

/// A vector as a graph stores it: cosine vectors at unit length, so that
/// every distance after is a dot product with no square roots.
fn as_stored(metric: &DistanceMetric, vector: Vec<f32>) -> Vec<f32> {
    if matches!(metric, DistanceMetric::Cosine) {
        normalize_to_unit(vector)
    } else {
        vector
    }
}

/// Insert `vector`, already as the graph stores it ([`as_stored`]), for
/// `key`, replacing the key's node if it has one. The caller holds the
/// key's lock in the backlog ([`backlog::Backlog::lock_key`]), so that
/// inserts and deletes of one key do not cross.
fn insert_unit(
    index: &Arc<HnswIndex>,
    key: String,
    vector: Vec<f32>,
    metric: &DistanceMetric,
    doc: u32,
) {
    // ── Phase 0: delete the key's old node, if it has one ─────────────────
    // Its slot goes to the free list; this insert may well fill it again.
    let old_id = index.key_to_id.write().remove(&key);
    if let Some(old_id) = old_id {
        let mut nodes = index.nodes.write();
        if nodes.get(old_id).is_some_and(|n| n.key == key) {
            index.delete(&mut nodes, old_id);
        }
    }

    // The first vector sets the graph's dimension; one of another (which
    // the schema rules out) has nowhere to go.
    let slots = index.slots.get_or_init(|| {
        slots::Slots::with_encoding(vector.len(), index.m0 + slack(index.m0), index.encoding)
    });
    if vector.len() != slots.dim() {
        return;
    }

    let level = {
        use rand::Rng;
        let f: f64 = rand::thread_rng().r#gen::<f64>();
        (-f.ln() * index.ml).floor() as usize
    };

    // ── Phase 1: snapshot entry point ────────────────────────────────────
    let ep_snapshot = *index.entry_point.read();

    // ── Phase 2: pure read traversal — NO global write lock held ─────────
    // This is the hot path. Concurrent inserts and searches run freely here.
    //
    // For each forward neighbour predicted to overflow when it receives its
    // back-link, its neighbours are scored against it here, under the read
    // lock, so that linking (under the neighbour's lock) only swaps the
    // pruned list in.
    let mut precomputed_backlinks: Vec<PrecomputedBacklink> = Vec::new();

    // The whole insert holds the graph for reading: it appends its node and
    // links it in under the neighbours' own locks, so inserts do not wait for
    // one another, nor searches for them. Before, each insert took the write
    // lock to link itself in, and a writer that waits holds back every reader
    // that comes after it: 6,000 inserts a second on 64 cores, 51 of 62
    // workers waiting.
    let mut nodes = index.nodes.read();
    let mut neighbors_per_layer: Vec<Vec<u32>> = if let Some(mut ep) = ep_snapshot {
        // Check if entry point is tombstoned — find a live replacement
        if !index.is_live(ep) {
            let k2id = index.key_to_id.read();
            match k2id.values().next().copied() {
                Some(id) => ep = id,
                None => {
                    // No live nodes at all: we become the entry point, unless
                    // a racing insert already has (see `enter_empty`).
                    drop(k2id);
                    return enter_empty(
                        index,
                        slots,
                        nodes,
                        ep_snapshot,
                        key,
                        vector,
                        metric,
                        doc,
                        level,
                    );
                }
            }
        }

        let ep_level = nodes.get(ep).map_or(0, |n| n.level);

        // Greedy descent from top layer to level+1 (just finding better ep)
        let mut curr_ep = ep as u32;
        let mut per_layer: Vec<Vec<u32>> = Vec::with_capacity(level + 1);
        for lc in (level + 1..=ep_level).rev() {
            let results = search_layer(index, slots, &mut nodes, &vector, curr_ep, 1, lc, metric);
            if let Some(&(_, best)) = results.first() {
                curr_ep = best;
            }
        }

        // Search and collect neighbors for layers 0..=min(level, ep_level)
        for lc in (0..=level.min(ep_level)).rev() {
            let m_max = if lc == 0 { index.m0 } else { index.m };
            let candidates = search_layer(
                index,
                slots,
                &mut nodes,
                &vector,
                curr_ep,
                index.ef_construction,
                lc,
                metric,
            );
            if let Some(&(_, best)) = candidates.first() {
                curr_ep = best;
            }
            let selected =
                select_neighbors_heuristic(slots, &mut nodes, &candidates, m_max, metric, true);
            per_layer.push(selected);
        }

        // Reverse first so per_layer[0] = layer-0 neighbors, then pad with
        // empty vecs for layers above ep_level when level > ep_level.
        // (Padding before reversing would place the empty entries at [0].)
        per_layer.reverse(); // per_layer[0] = layer 0 neighbors
        while per_layer.len() <= level {
            per_layer.push(vec![]);
        }

        // Prune, before taking any neighbour's lock, every forward neighbour
        // that the back-link will overflow; linking then only swaps the
        // pruned list in. Pruning reads up to M x 4 vectors from all over the
        // graph, for some 32 neighbours an insert.
        let mut seen: Vec<u32> = Vec::with_capacity(index.m0);
        let measure = slots.measure(metric);
        // One list for every neighbour's scores, not one allocation each.
        let mut scored: Vec<(f32, u32)> = Vec::with_capacity(index.m0 + 8);
        for (lc, forward_neighbors) in per_layer.iter().enumerate() {
            let m_max = if lc == 0 { index.m0 } else { index.m };
            for &nb_id in forward_neighbors {
                let nb = nb_id as usize;
                if !slots.is_live(nb) {
                    continue;
                }
                seen.clear();
                index.links(&nodes, nb, lc, &mut seen);
                if seen.len() < m_max + slack(m_max) {
                    continue; // won't overflow
                }
                let nb_vec = slots.vector(nb);
                let vector_of = |id: u32| {
                    if id == NEW_NODE {
                        &vector[..]
                    } else {
                        slots.vector(id as usize)
                    }
                };
                scored.clear();
                scored.extend(
                    seen.iter()
                        .filter(|&&id| slots.is_live(id as usize))
                        .map(|&id| (measure.dist(nb_vec, slots.vector(id as usize)), id)),
                );
                scored.push((measure.dist(nb_vec, &vector), NEW_NODE));
                scored.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

                // Bounded Algorithm-4 heuristic: check each candidate
                // against at most K=4 already-accepted neighbours.
                for i in 0..scored.len() {
                    let (d_i, id_i) = scored[i];
                    let vec_i = vector_of(id_i);
                    let mut checks = 0usize;
                    for j in 0..i {
                        let (d_j, id_j) = scored[j];
                        if d_j.is_infinite() {
                            continue;
                        }
                        if measure.dist(vec_i, vector_of(id_j)) < d_i {
                            scored[i].0 = f32::INFINITY;
                            break;
                        }
                        checks += 1;
                        if checks >= 4 {
                            break;
                        }
                    }
                }
                let mut pruned = Vec::with_capacity(m_max);
                let kept = scored.iter().filter(|(d, _)| !d.is_infinite());
                let dropped = scored.iter().filter(|(d, _)| d.is_infinite());
                pruned.extend(kept.chain(dropped).take(m_max).map(|&(_, id)| id));
                precomputed_backlinks.push((nb_id, lc, seen.clone(), pruned));
                parking_lot::RwLockReadGuard::bump(&mut nodes);
            }
        }

        per_layer
    } else {
        // First node ever, unless a racing insert is (see `enter_empty`).
        return enter_empty(index, slots, nodes, None, key, vector, metric, doc, level);
    };

    // Append the node. Nothing finds it until a neighbour links back to it
    // below, or a reader looks its key up after the next line.
    let new_id = publish(
        index,
        slots,
        &mut nodes,
        key.clone(),
        &vector,
        level,
        doc,
        &mut neighbors_per_layer,
        metric,
    );
    index.key_to_id.write().insert(key, new_id);
    index.live_count.fetch_add(1, Relaxed);

    // Entry point bump if the new node has higher level. Looked at under the
    // read lock first, and taken for writing (and looked at again) only to
    // change it: nearly every insert leaves it as it is, and with seven
    // helpers each insert's write lock had them queue on its cache line.
    {
        let bump = |ep: Option<usize>| match ep {
            None => true,
            Some(current_ep) => {
                let current_level = nodes.get(current_ep).map_or(0, |n| n.level);
                level > current_level || !index.is_live(current_ep)
            }
        };
        if bump(*index.entry_point.read()) {
            let mut ep = index.entry_point.write();
            if bump(*ep) {
                *ep = Some(new_id);
            }
        }
    }

    // Back-links, each under that neighbour's lock alone.
    let mut list: Vec<u32> = Vec::with_capacity(index.m0 + 1);
    for (lc, forward) in neighbors_per_layer.iter().enumerate() {
        let m_max = if lc == 0 { index.m0 } else { index.m };
        for &nb_id in forward {
            let nb = nb_id as usize;
            if nb == new_id || !slots.is_live(nb) {
                continue;
            }
            let Some(nb_node) = nodes.get(nb) else {
                continue;
            };
            let mut upper = nb_node.upper.lock();
            if lc == 0 {
                if slots.push_link(nb, new_id as u32) {
                    continue;
                }
                list.clear();
                slots.read_links(nb, &mut list);
            } else {
                while upper.len() < lc {
                    upper.push(Vec::new());
                }
                let links = &mut upper[lc - 1];
                if links.len() < m_max + slack(m_max) {
                    links.push(new_id as u32);
                    continue;
                }
                list.clear();
                list.extend_from_slice(links);
            }

            // Fast path: the list pruned during the search, if the
            // neighbour's list is still the one it pruned.
            let fresh = precomputed_backlinks
                .iter()
                .find(|(pid, plc, seen, _)| *pid == nb_id && *plc == lc && *seen == list);
            let replacement: Vec<u32> = if let Some((_, _, _, pruned)) = fresh {
                pruned
                    .iter()
                    .map(|&id| if id == NEW_NODE { new_id as u32 } else { id })
                    .collect()
            } else {
                // Stale (a concurrent insert changed the list): keep the
                // m_max nearest.
                list.push(new_id as u32);
                nearest_of(slots, metric, slots.vector(nb), &list, m_max)
            };
            if lc == 0 {
                slots.write_links(nb, replacement);
            } else {
                upper[lc - 1] = replacement;
            }
        }
    }
}

/// The insert of a node into a graph with no live node, as `seen` (its entry
/// point as the insert found it) said. One such insert at a time: the node
/// becomes the entry point, with no links, if the entry point is still
/// `seen`; if a racing insert got there first, this insert starts again and
/// links to it. The turn is what lets a second insert see the first as the
/// entry point: every node but the first then has links, and is found by
/// the inserts and searches that come after.
///
/// The graph's read lock is let go before the turn is waited for: the
/// insert holding the turn may need the write lock (a slot used again).
#[allow(clippy::too_many_arguments)]
fn enter_empty(
    index: &Arc<HnswIndex>,
    slots: &slots::Slots,
    nodes: NodesGuard<'_>,
    seen: Option<usize>,
    key: String,
    vector: Vec<f32>,
    metric: &DistanceMetric,
    doc: u32,
    level: usize,
) {
    static ENTERING: parking_lot::Mutex<()> = parking_lot::const_mutex(());
    drop(nodes);
    let turn = ENTERING.lock();
    if *index.entry_point.read() != seen {
        drop(turn);
        return insert_unit(index, key, vector, metric, doc);
    }
    let mut nodes = index.nodes.read();
    let mut links: Vec<Vec<u32>> = (0..=level).map(|_| Vec::new()).collect();
    let new_id = publish(
        index,
        slots,
        &mut nodes,
        key.clone(),
        &vector,
        level,
        doc,
        &mut links,
        metric,
    );
    index.key_to_id.write().insert(key, new_id);
    index.live_count.fetch_add(1, Relaxed);
    *index.entry_point.write() = Some(new_id);
}

/// How many links past its most a node's list may take before it is pruned
/// back to its most, so that a pruning is paid once for several back-links
/// rather than for each.
///
/// A list is full nearly always, so with no slack every back-link pruned it
/// again: an insert pruned some 32 neighbours, each measuring the
/// neighbour's links against one another, and that was half the distances
/// an insert measured. Pruning to below the most instead (leaving room)
/// saves as much, but leaves nodes with fewer links than before, and recall
/// at ef 64 fell by 0.004 in graphs built by the server. With slack a node
/// has at least the links it had, and up to 4 more: 16 bytes a node.
/// Measured on dbpedia-openai-100K-1536 (M 16, EF_CONSTRUCTION 128, an
/// 8-CPU D16s_v5): see the commit that brought it.
const PRUNE_SLACK: usize = 4;

/// [`PRUNE_SLACK`], for a list of at most `m_max` links.
fn slack(m_max: usize) -> usize {
    PRUNE_SLACK.min(m_max / 4)
}

/// Put a new node in the graph: in a deleted node's slot if there is one,
/// under the write lock (a search may still hold that id), or else in a
/// new slot, which no reader can reach before its node is there. `links`
/// are its links by layer; a link to the slot it takes is dropped (a node
/// met live in the search may have been deleted since, and its slot be the
/// one given to this node).
#[allow(clippy::too_many_arguments)]
fn publish(
    index: &HnswIndex,
    slots: &slots::Slots,
    nodes: &mut NodesGuard<'_>,
    key: String,
    vector: &[f32],
    level: usize,
    doc: u32,
    links: &mut [Vec<u32>],
    metric: &DistanceMetric,
) -> usize {
    let reuse = index.free.lock().pop();
    if let Some(id) = reuse {
        for list in links.iter_mut() {
            list.retain(|&x| x != id);
        }
        let id = id as usize;
        let upper = links[1..].to_vec();
        let layer0 = &links[0];
        parking_lot::RwLockReadGuard::unlocked(nodes, || {
            let mut graph = index.nodes.write();
            hand_over(slots, metric, id);
            // SAFETY: the graph is held for writing, so no one reads the
            // slot; it was deleted, so no one writes it.
            unsafe { slots.write_vector(id, vector) };
            slots.write_links(id, layer0.iter().copied());
            if let Some(node) = graph.get_mut(id) {
                *node = HnswNode::new(key, level, upper, doc);
            }
            slots.flag(id).store(1, Release);
            index.reused.fetch_add(1, Release);
            index.tombstone_count.fetch_sub(1, Relaxed);
        });
        id
    } else {
        let upper = links[1..].to_vec();
        let layer0 = &links[0];
        nodes.push_with(|id| {
            slots.reserve(id);
            // SAFETY: a new slot: nothing links to it and no key names it.
            unsafe { slots.write_vector(id, vector) };
            slots.write_links(id, layer0.iter().copied());
            slots.flag(id).store(1, Release);
            HnswNode::new(key, level, upper, doc)
        })
    }
}

/// Before the slot `id` of a deleted node is filled again, under the
/// graph's write lock: each node it links to at layer 0 that links back to
/// it links instead to the deleted node's nearest neighbour that it does
/// not link to yet. A walk that went on from the deleted node (see
/// [`HnswIndex::delete`]) goes on from that neighbour, rather than from the
/// new node, which may be anywhere.
fn hand_over(slots: &slots::Slots, metric: &DistanceMetric, id: usize) {
    let mut old: Vec<u32> = Vec::new();
    slots.read_links(id, &mut old);
    if old.is_empty() {
        return;
    }
    let measure = slots.measure(metric);
    let of = slots.vector(id);
    let mut near: Vec<(f32, u32)> = old
        .iter()
        .filter(|&&x| x as usize != id && slots.has(x as usize))
        .map(|&x| (measure.dist(of, slots.vector(x as usize)), x))
        .collect();
    near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut list: Vec<u32> = Vec::new();
    for &(_, n) in &near {
        list.clear();
        slots.read_links(n as usize, &mut list);
        let Some(at) = list.iter().position(|&x| x as usize == id) else {
            continue;
        };
        match near.iter().find(|&&(_, c)| c != n && !list.contains(&c)) {
            Some(&(_, c)) => list[at] = c,
            None => {
                list.remove(at);
            }
        }
        slots.write_links(n as usize, list.iter().copied());
    }
}

thread_local! {
    static BACKLINK_SCRATCH: std::cell::RefCell<Vec<(f32, u32)>> =
        std::cell::RefCell::new(Vec::with_capacity(64));
}

type MinHeap = std::collections::BinaryHeap<std::cmp::Reverse<(DistKey, u32)>>;
type MaxHeap = std::collections::BinaryHeap<(DistKey, u32)>;

/// A distance as a search's heaps order it: in the order and with the ties
/// of `OrderedFloat` (-0 as 0, NaN after everything), compared as one
/// integer where `OrderedFloat` takes branches for NaN. Measured on 200,000
/// 64-d inserts with seven helpers: 3 % of the build.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DistKey(u32);

impl DistKey {
    #[inline(always)]
    fn of(d: f32) -> Self {
        if d.is_nan() {
            return DistKey(u32::MAX);
        }
        let b = (d + 0.0).to_bits();
        DistKey(if b >> 31 == 1 { !b } else { b | 0x8000_0000 })
    }

    #[inline(always)]
    fn get(self) -> f32 {
        if self.0 & 0x8000_0000 != 0 {
            f32::from_bits(self.0 & 0x7FFF_FFFF)
        } else {
            f32::from_bits(!self.0)
        }
    }
}

#[cfg(test)]
mod dist_key_tests {
    use super::DistKey;
    use ordered_float::OrderedFloat;

    /// Keys order and tie as `OrderedFloat` does, and give the distance
    /// back (-0 as 0, NaN as a NaN).
    #[test]
    fn keys_order_as_ordered_floats() {
        let mut xs = vec![
            0.0f32,
            -0.0,
            1.0,
            -1.0,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            f32::from_bits(1),
            f32::from_bits(0x8000_0001),
            f32::MAX,
            f32::MIN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            -f32::NAN,
            2.0,
            1.0 - 1.0,
        ];
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..2000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            xs.push(f32::from_bits(x as u32));
            xs.push((x % 20_001) as f32 / 10_000.0 - 0.5);
        }
        for &a in &xs {
            let back = DistKey::of(a).get();
            assert!(
                back.is_nan() == a.is_nan() && (a.is_nan() || back == a),
                "{a}"
            );
            for &b in xs.iter().take(200) {
                assert_eq!(
                    DistKey::of(a).cmp(&DistKey::of(b)),
                    OrderedFloat(a).cmp(&OrderedFloat(b)),
                    "{a} {b}"
                );
            }
        }
    }
}

/// Per-thread scratch buffers for HNSW search.
/// Allocated once per thread, reused across every search call.
struct SearchBuffers {
    visited: slots::Visited,
    candidates: MinHeap,
    dynamic: MaxHeap,
    neighbor_scratch: Vec<u32>,
}
impl SearchBuffers {
    fn new() -> Self {
        Self {
            visited: slots::Visited::default(),
            candidates: std::collections::BinaryHeap::with_capacity(256),
            dynamic: std::collections::BinaryHeap::with_capacity(256),
            neighbor_scratch: Vec::with_capacity(64),
        }
    }

    /// Empty, for a graph of `nodes` slots.
    fn clear(&mut self, nodes: usize) {
        self.visited.reset(nodes);
        self.candidates.clear();
        self.dynamic.clear();
        self.neighbor_scratch.clear();
    }
}

thread_local! {
    static SEARCH_BUFFERS: std::cell::RefCell<SearchBuffers> =
        std::cell::RefCell::new(SearchBuffers::new());
}

/// How many candidates a search expands between offers of its read lock to a
/// waiting writer (see [`search_layer`]).
const EXPANSIONS_PER_YIELD: usize = 4;

/// Cache lines of each neighbour's vector asked for as soon as the
/// neighbours of a node are known, before any is measured, and of the next
/// neighbour's while one is measured.
///
/// The hardware brings the rest of a vector in once its first lines are
/// read. Measured on dbpedia-openai-100K-1536 (D16s_v5, ef 128): nothing
/// asked for, 778 queries a second on one thread and 3,872 on eight; the
/// whole of the next vector, 766 and 3,526 (the lines asked for push out
/// those being read); 4 and 8 lines, 958 and 4,353. From 1 to 4 lines up
/// front and 2 to 8 of the next measured within a few percent of that.
const PREFETCH_FIRST: usize = 4;
const PREFETCH_NEXT: usize = 8;

/// Deleted nodes a search walks through, per `ef` (see
/// [`HnswIndex::delete`]); past them it expands live nodes only. Without a
/// bound, a graph most of whose nodes are deleted (a compaction not done
/// yet) is walked whole by every search, which keeps too few live nodes to
/// stop sooner.
const DELETED_HOPS_PER_EF: usize = 4;

/// The fewest deleted nodes a search walks through, whatever its `ef`: the
/// descent through the upper layers searches with an `ef` of 1.
const DELETED_HOPS_MIN: usize = 256;

/// The deleted nodes a search with `ef` walks through at most.
fn deleted_hops(ef: usize) -> usize {
    ef.saturating_mul(DELETED_HOPS_PER_EF).max(DELETED_HOPS_MIN)
}

/// The fewest deleted nodes a filtered search walks through. A filtered
/// walk goes on until it holds `ef` of the nodes let in, so it meets many
/// more deleted nodes than an unfiltered one, and each one walked through
/// costs the distances to its links: with 15% of 100,000 32-d vectors
/// deleted and a filter letting in a tenth, 256 of them cost the filtered
/// KNN some 40% of its throughput, 64 cost none measurable.
const FILTERED_DELETED_HOPS_MIN: usize = 64;

/// The deleted nodes a filtered search with `ef` walks through at most.
fn filtered_deleted_hops(ef: usize) -> usize {
    ef.max(FILTERED_DELETED_HOPS_MIN)
}

#[cfg(test)]
thread_local! {
    /// Deleted nodes this thread's walks of one layer (`search_layer`)
    /// queued to walk through, for the tests of [`deleted_hops`].
    static DELETED_QUEUED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Deleted nodes this thread's filtered walks of layer 0 queued to walk
    /// through, for the tests of [`filtered_deleted_hops`].
    static FILTERED_DELETED_QUEUED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The node and level this thread's last graph search descended from.
    static DESCENT_FROM: std::cell::Cell<Option<(usize, usize)>> =
        const { std::cell::Cell::new(None) };
}

/// Search one layer of the graph from `ep`, the graph held for reading.
/// Returns up to `ef` candidates as (distance, node_id), sorted ascending.
///
/// Every few candidates the read lock is handed to a writer waiting for it,
/// if there is one, and taken back: a writer that waits holds back every
/// reader that comes after it, so a long search would hold up all of them.
/// Ids stay valid across the yield: slots never move. One may name another
/// node after it, if a deleted slot was filled again meanwhile; the search
/// then only measures a node it did not mean to (see [`HnswIndex::reused`]).
///
/// The neighbours of each node expanded are read without a lock, and their
/// vectors asked for before any is measured: the vectors are the search's
/// cost, and most come from memory.
#[allow(clippy::too_many_arguments)]
fn search_layer(
    index: &HnswIndex,
    slots: &slots::Slots,
    nodes: &mut NodesGuard<'_>,
    query: &[f32],
    ep: u32,
    ef: usize,
    layer: usize,
    metric: &DistanceMetric,
) -> Vec<(f32, u32)> {
    use std::cmp::Reverse;
    let ep_id = ep as usize;
    if !slots.has(ep_id) {
        return vec![];
    }
    let measure = slots.measure(metric);
    let ep_dist = measure.dist(query, slots.vector(ep_id));
    let (first, next) = (PREFETCH_FIRST, PREFETCH_NEXT);

    SEARCH_BUFFERS.with(|cell| {
        let mut guard = cell.borrow_mut();
        let bufs = &mut *guard;
        bufs.clear(nodes.count());

        // A deleted node is walked through (its links are kept until its
        // slot is filled again) and never kept: see `HnswIndex::delete`.
        // Up to `deleted_left` of them, so that a graph most of whose nodes
        // are deleted is not walked whole while the search keeps too few.
        let mut deleted_left = deleted_hops(ef);
        let of_ep = DistKey::of(ep_dist);
        bufs.visited.insert(ep);
        bufs.candidates.push(Reverse((of_ep, ep)));
        if slots.is_live(ep_id) {
            bufs.dynamic.push((of_ep, ep));
        }

        let mut expanded = 0usize;
        while let Some(Reverse((c_dist, c_id))) = bufs.candidates.pop() {
            let worst = bufs
                .dynamic
                .peek()
                .map(|(d, _)| d.get())
                .unwrap_or(f32::MAX);
            if bufs.dynamic.len() >= ef && c_dist.get() > worst {
                break;
            }
            expanded += 1;
            if expanded.is_multiple_of(EXPANSIONS_PER_YIELD) {
                parking_lot::RwLockReadGuard::bump(nodes);
            }

            // The neighbours not met yet, each asked for ahead of its turn.
            // Layer 0's are read off the slot as they are looked at.
            bufs.neighbor_scratch.clear();
            let fresh = if layer == 0 {
                if slots.has(c_id as usize) {
                    let (visited, scratch) = (&mut bufs.visited, &mut bufs.neighbor_scratch);
                    slots.each_link(c_id as usize, |id| {
                        if visited.insert(id) {
                            scratch.push(id);
                            slots.prefetch(id as usize, first);
                        }
                    });
                }
                bufs.neighbor_scratch.len()
            } else {
                index.links(nodes, c_id as usize, layer, &mut bufs.neighbor_scratch);
                let mut fresh = 0;
                for i in 0..bufs.neighbor_scratch.len() {
                    let id = bufs.neighbor_scratch[i];
                    if bufs.visited.insert(id) {
                        bufs.neighbor_scratch[fresh] = id;
                        fresh += 1;
                        slots.prefetch(id as usize, first);
                    }
                }
                fresh
            };

            for i in 0..fresh {
                if i + 1 < fresh {
                    slots.prefetch(bufs.neighbor_scratch[i + 1] as usize, next);
                }
                let nb_id = bufs.neighbor_scratch[i];
                // Measured before its live flag is read, and the flag read
                // only for a node the search would keep: the flag is a byte
                // on a cache line of its own, apart from the vector asked
                // for above, and most neighbours are farther than the worst
                // kept. Reading the vector first is safe: a deleted node's
                // slot is filled again only under the graph's write lock
                // (`publish`), which this search's read lock keeps out, so
                // the slot holds a whole vector, its old one; and a new
                // node's slot, filled under the read lock, is reached only
                // through a link stored after its vector was written (the
                // link count's Release, read with Acquire in `each_link`),
                // or through the entry point, set after it. So the vector
                // read is the node's, and the nodes kept are those kept if
                // the flag is read first. Read for every neighbour, the
                // flag is the costliest load of an insert with seven
                // helpers linking 64-d vectors.
                let nb_dist = measure.dist(query, slots.vector(nb_id as usize));

                let worst = bufs
                    .dynamic
                    .peek()
                    .map(|(d, _)| d.get())
                    .unwrap_or(f32::MAX);
                if nb_dist < worst || bufs.dynamic.len() < ef {
                    // Expanded either way, kept only if live: the nodes
                    // past a deleted one are reached through it.
                    let of = DistKey::of(nb_dist);
                    if !slots.is_live(nb_id as usize) {
                        if deleted_left > 0 {
                            deleted_left -= 1;
                            #[cfg(test)]
                            DELETED_QUEUED.set(DELETED_QUEUED.get() + 1);
                            bufs.candidates.push(Reverse((of, nb_id)));
                        }
                        continue;
                    }
                    bufs.candidates.push(Reverse((of, nb_id)));
                    bufs.dynamic.push((of, nb_id));
                    if bufs.dynamic.len() > ef {
                        bufs.dynamic.pop();
                    }
                }
            }
        }

        let mut result: Vec<(f32, u32)> =
            bufs.dynamic.drain().map(|(d, id)| (d.get(), id)).collect();
        result.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        result
    })
}

/// The `k` nearest of `found` (sorted ascending), as results: the live
/// ones, with their keys. If a deleted slot was filled again since the
/// search took note of `reused`, an id it holds may name another node now,
/// and each is measured again first.
#[allow(clippy::too_many_arguments)]
fn into_results(
    index: &HnswIndex,
    slots: &slots::Slots,
    nodes: &HnswNodes,
    query: &[f32],
    metric: &DistanceMetric,
    mut found: Vec<(f32, u32)>,
    k: usize,
    reused: u64,
) -> Vec<KnnResult> {
    if index.reused.load(Acquire) != reused {
        for r in found.iter_mut() {
            let id = r.1 as usize;
            r.0 = if slots.is_live(id) {
                slots.dist(metric, query, slots.vector(id))
            } else {
                f32::INFINITY
            };
        }
        found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    }
    // A node deleted while the search let a writer in is left out before
    // the cut, so that the next nearest takes its place: the cut first gave
    // one fewer than asked for, which a KNN beside deletes returned as all
    // there was. No node is deleted while `nodes` is held.
    found.retain(|(_, id)| slots.is_live(*id as usize));
    found.truncate(k);
    found
        .into_iter()
        .filter_map(|(score, id)| {
            nodes.get(id as usize).map(|n| KnnResult {
                key: n.key.clone(),
                score,
            })
        })
        .collect()
}

/// KNN search using the HNSW graph.
pub fn knn_hnsw(
    index: &HnswIndex,
    query: &[f32],
    k: usize,
    ef: usize,
    metric: &DistanceMetric,
) -> Vec<KnnResult> {
    let ef = ef.max(k).max(50);

    // Normalize the query for cosine so distances match the pre-normalized
    // stored vectors (a quantized graph's query comes laid out as its own).
    let query_buf: Vec<f32>;
    let query: &[f32] =
        if matches!(metric, DistanceMetric::Cosine) && index.encoding == quant::Encoding::F32 {
            query_buf = normalize_to_unit(query.to_vec());
            &query_buf
        } else {
            query
        };

    // Vectors written and not linked yet are measured too, each in place of
    // what the graph holds for its key; the graph is asked for as many more
    // as may be left out for that.
    //
    // They are taken before the graph is searched, and the backlog is not
    // held while it is (a write waits on it, and every later search behind
    // that write): a helper that links a key's vector meanwhile takes it
    // out of the backlog only after the graph has it, so a key the copy
    // lacks is one the graph is right about (see `Backlog::snapshot`).
    let waiting = index.backlog.snapshot();
    #[cfg(test)]
    crate::test_hooks::at("knn: backlog taken");
    if waiting.is_empty() {
        return knn_graph(index, query, k, k, ef, metric);
    }
    let found = knn_graph(index, query, k, k.saturating_add(waiting.len()), ef, metric);
    backlog::merge(&waiting, query, metric, index.encoding, found, k, None)
}

/// [`knn_hnsw`] over the graph alone, `query` as the graph holds vectors:
/// the `keep` nearest (at least `k`) of what a search for `k` finds.
fn knn_graph(
    index: &HnswIndex,
    query: &[f32],
    k: usize,
    keep: usize,
    ef: usize,
    metric: &DistanceMetric,
) -> Vec<KnnResult> {
    let Some(slots) = index.slots() else {
        return vec![];
    };
    if query.len() != slots.dim() {
        return vec![];
    }

    let mut ep_id = match *index.entry_point.read() {
        Some(id) => id,
        None => return vec![],
    };

    let mut nodes = index.nodes.read();
    let reused = index.reused.load(Acquire);

    // A deleted entry point keeps its level and links (see
    // `HnswIndex::delete`): the walk starts from it all the same.
    if !slots.has(ep_id) {
        let k2id = index.key_to_id.read();
        match k2id.values().next().copied() {
            Some(id) => ep_id = id,
            None => return vec![],
        }
    }

    let live_count = index.live_count.load(std::sync::atomic::Ordering::Relaxed);

    // Small graph: brute force
    if live_count < 500 {
        let mut scored: Vec<(f32, u32)> = nodes
            .iter()
            .filter(|(i, _)| slots.is_live(*i))
            .map(|(i, _)| (slots.dist(metric, query, slots.vector(i)), i as u32))
            .collect();
        scored.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        return into_results(index, slots, &nodes, query, metric, scored, keep, reused);
    }

    // Large graph: HNSW traversal
    let ep_level = nodes.get(ep_id).map_or(0, |n| n.level);
    #[cfg(test)]
    DESCENT_FROM.set(Some((ep_id, ep_level)));
    let mut curr_ep = ep_id as u32;

    for lc in (1..=ep_level).rev() {
        let candidates = search_layer(index, slots, &mut nodes, query, curr_ep, 1, lc, metric);
        if let Some(&(_, best)) = candidates.first() {
            curr_ep = best;
        }
    }

    let mut results = search_layer(index, slots, &mut nodes, query, curr_ep, ef, 0, metric);

    // Fallback search from original entry point if we got too few results
    if results.len() < k && curr_ep as usize != ep_id {
        let mut more = search_layer(index, slots, &mut nodes, query, ep_id as u32, ef, 0, metric);
        results.append(&mut more);
        let mut seen: AHashMap<u32, f32> = AHashMap::new();
        for (dist, id) in results {
            seen.entry(id)
                .and_modify(|d| {
                    if dist < *d {
                        *d = dist;
                    }
                })
                .or_insert(dist);
        }
        results = seen.into_iter().map(|(id, dist)| (dist, id)).collect();
        results.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    }

    into_results(index, slots, &nodes, query, metric, results, keep, reused)
}

/// KNN over the graph, among only the nodes `admit` lets in: the search
/// walks every node, as an unfiltered one does, but only those let in are
/// kept as results, and it goes on until it holds `ef` of them or has
/// nowhere nearer to go. hnswlib filters the same way.
///
/// `query` is as the graph holds vectors: of unit length for a cosine (see
/// [`PreparedQuery::vector`]). After `budget` distances the search gives up
/// and returns `None`: a filter that lets few nodes in makes the walk long,
/// and measuring the few it lets in is then the cheaper way. It returns
/// `None` as well when it holds fewer than `k` of the nodes let in and
/// passed by deleted nodes past its allowance of them
/// ([`filtered_deleted_hops`]): the nodes let in that it did not reach may
/// lie beyond them.
///
/// When `deadline` has passed, the search stops with the nearest of the
/// nodes let in so far, and the second value is true: a query's `TIMEOUT`
/// holds here as in a scan. `BATCHES` gives the walk no budget, and a filter
/// that lets few nodes in makes it walk the whole graph.
#[allow(clippy::too_many_arguments)]
pub fn knn_hnsw_admitting(
    index: &HnswIndex,
    query: &[f32],
    k: usize,
    ef: usize,
    metric: &DistanceMetric,
    admit: &mut dyn FnMut(&HnswNode) -> bool,
    budget: usize,
    deadline: Option<std::time::Instant>,
) -> Option<(Vec<KnnResult>, bool)> {
    // As in `knn_hnsw`: the backlog's vectors let in are measured too,
    // taken before the walk, which a filter that lets few in makes long.
    let waiting = index.backlog.snapshot();
    #[cfg(test)]
    crate::test_hooks::at("knn: backlog taken");
    if waiting.is_empty() {
        return admitting_graph(index, query, k, k, ef, metric, admit, budget, deadline);
    }
    let (found, cut) = admitting_graph(
        index,
        query,
        k,
        k.saturating_add(waiting.len()),
        ef,
        metric,
        admit,
        budget,
        deadline,
    )?;
    Some((
        backlog::merge(
            &waiting,
            query,
            metric,
            index.encoding,
            found,
            k,
            Some(admit),
        ),
        cut,
    ))
}

/// [`knn_hnsw_admitting`] over the graph alone: the `keep` nearest (at
/// least `k`) of what a search for `k` finds.
#[allow(clippy::too_many_arguments)]
fn admitting_graph(
    index: &HnswIndex,
    query: &[f32],
    k: usize,
    keep: usize,
    ef: usize,
    metric: &DistanceMetric,
    admit: &mut dyn FnMut(&HnswNode) -> bool,
    budget: usize,
    deadline: Option<std::time::Instant>,
) -> Option<(Vec<KnnResult>, bool)> {
    use ordered_float::OrderedFloat;
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    let ef = ef.max(k);
    let slots = index.slots()?;
    if query.len() != slots.dim() {
        return Some((Vec::new(), false));
    }
    let mut ep_id = (*index.entry_point.read())?;
    let mut nodes = index.nodes.read();
    let reused = index.reused.load(Acquire);
    // A deleted entry point is walked from, as in `knn_graph`.
    if !slots.has(ep_id) {
        ep_id = index.key_to_id.read().values().next().copied()?;
    }

    // Down to layer 1, nearest first, as an unfiltered search goes.
    let ep_level = nodes.get(ep_id).map_or(0, |n| n.level);
    #[cfg(test)]
    DESCENT_FROM.set(Some((ep_id, ep_level)));
    let mut curr = ep_id as u32;
    for lc in (1..=ep_level).rev() {
        let found = search_layer(index, slots, &mut nodes, query, curr, 1, lc, metric);
        if let Some(&(_, best)) = found.first() {
            curr = best;
        }
    }

    // Layer 0, keeping only what is let in.
    let (first, next) = (PREFETCH_FIRST, PREFETCH_NEXT);
    let mut spent = 0usize;
    let mut deleted_left = filtered_deleted_hops(ef);
    let mut visited = slots::Visited::default();
    visited.reset(nodes.count());
    let mut candidates: BinaryHeap<Reverse<(OrderedFloat<f32>, u32)>> = BinaryHeap::new();
    let mut results: BinaryHeap<(OrderedFloat<f32>, u32)> = BinaryHeap::new();
    let mut neighbors: Vec<u32> = Vec::with_capacity(64);

    // The node the descent ends on may be deleted: as the entry point, or
    // by a writer let in while the descent yielded its read lock. Its
    // vector and links stay until its slot is filled again, so the walk
    // starts from it all the same, and does not let it in.
    if !slots.has(curr as usize) {
        return Some((Vec::new(), false));
    }
    let d = OrderedFloat(slots.dist(metric, query, slots.vector(curr as usize)));
    spent += 1;
    visited.insert(curr);
    candidates.push(Reverse((d, curr)));
    if slots.is_live(curr as usize)
        && let Some(n) = nodes.get(curr as usize)
        && admit(n)
    {
        results.push((d, curr));
    }
    let mut bound = if results.len() >= ef {
        results.peek().map_or(f32::INFINITY, |(d, _)| d.0)
    } else {
        f32::INFINITY
    };

    let mut expanded = 0usize;
    let mut cut = false;
    // Whether a deleted node was passed by for want of `deleted_left`.
    let mut passed_by = false;
    while let Some(Reverse((d, id))) = candidates.pop() {
        if d.0 > bound && results.len() >= ef {
            break;
        }
        expanded += 1;
        // The clock every DEADLINE_EXPANSIONS nodes expanded: a few
        // thousand distances apart.
        if expanded.is_multiple_of(DEADLINE_EXPANSIONS)
            && deadline.is_some_and(|d| std::time::Instant::now() >= d)
        {
            cut = true;
            break;
        }
        if expanded.is_multiple_of(EXPANSIONS_PER_YIELD) {
            parking_lot::RwLockReadGuard::bump(&mut nodes);
        }
        neighbors.clear();
        slots.read_links(id as usize, &mut neighbors);
        let mut fresh = 0;
        for i in 0..neighbors.len() {
            let nb = neighbors[i];
            if visited.insert(nb) {
                neighbors[fresh] = nb;
                fresh += 1;
                slots.prefetch(nb as usize, first);
            }
        }
        for i in 0..fresh {
            if i + 1 < fresh {
                slots.prefetch(neighbors[i + 1] as usize, next);
            }
            let nb = neighbors[i];
            // A deleted node is walked through, never let in (see
            // `HnswIndex::delete`). It is not charged to `budget`, which
            // weighs the walk against measuring the documents let in, but
            // to `deleted_left` (see `filtered_deleted_hops`).
            let live = slots.is_live(nb as usize);
            if live {
                spent += 1;
                if spent > budget {
                    return None;
                }
            } else if deleted_left == 0 {
                passed_by = true;
                continue;
            }
            let dist = slots.dist(metric, query, slots.vector(nb as usize));
            if results.len() < ef || dist < bound {
                if !live {
                    deleted_left -= 1;
                    #[cfg(test)]
                    FILTERED_DELETED_QUEUED.set(FILTERED_DELETED_QUEUED.get() + 1);
                    candidates.push(Reverse((OrderedFloat(dist), nb)));
                    continue;
                }
                candidates.push(Reverse((OrderedFloat(dist), nb)));
                if let Some(n) = nodes.get(nb as usize)
                    && admit(n)
                {
                    results.push((OrderedFloat(dist), nb));
                    if results.len() > ef {
                        results.pop();
                    }
                    if results.len() >= ef {
                        bound = results.peek().map_or(f32::INFINITY, |(d, _)| d.0);
                    }
                }
            }
        }
    }

    // The walk passed by deleted nodes it had no allowance left for, and
    // holds fewer than `k` of the nodes let in: those may lie past them.
    // The caller measures the documents let in instead.
    if passed_by && !cut && results.len() < k {
        return None;
    }
    let mut found: Vec<(f32, u32)> = results.into_iter().map(|(d, id)| (d.0, id)).collect();
    found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    if index.reused.load(Acquire) != reused {
        // A slot filled again meanwhile holds another document now: it is
        // let in again or not.
        found.retain(|(_, id)| match nodes.get(*id as usize) {
            Some(n) => admit(n),
            None => false,
        });
    }
    let nearest = into_results(index, slots, &nodes, query, metric, found, keep, reused);
    Some((nearest, cut))
}

/// Nodes a filtered graph search expands between reads of the clock
/// (`knn_hnsw_admitting`).
const DEADLINE_EXPANSIONS: usize = 64;

/// Called when a key is deleted. Removes it from any matching indexes.
/// For FLAT this is O(1). For HNSW we tombstone — mark deleted but
/// leave the graph structure intact (full graph surgery is expensive).
///
/// Only the indexes of database `db`: the same key in another database is
/// another document. A `DEL` in one database used to take the document of
/// the same name out of an index of another.
pub fn maybe_unindex(index_store: &IndexStore, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) {
    let key = key.as_ref();
    if indexing_deferred() || index_store.none() {
        return;
    }
    let store = index_store.read();

    for (name, def) in store.iter() {
        if is_alias(name, def) || def.db_index != db || !def.covers(key) {
            continue;
        }
        // Every vector field's, its postings, and what its TEXT fields put
        // in: the words it held, from the inverted index and the BM25
        // statistics.
        unindex_from(def, &crate::key_bytes::text_of(key));
    }
}
// ── HNSW compaction ───────────────────────────────────────────────────────────
//
// Rebuilds an HNSW index from scratch, dropping all tombstoned slots.
// Runs on the dedicated compaction thread, NEVER on a server worker.
//
// Concurrency model: shadow-index with atomic Arc swap.
//   1. Read snapshot: clone the current Arc<HnswIndex>. Cheap (refcount bump).
//      Searches and inserts continue using this Arc — they are unaffected.
//   2. Rebuild: walk the snapshot's nodes, re-insert each live one into a
//      fresh HnswIndex. No locks held on the snapshot during this loop;
//      each node read takes the snapshot's RwLock briefly then releases.
//   3. Swap: take a write lock on IndexStore, replace LiveIndex::Hnsw(old_arc)
//      with LiveIndex::Hnsw(new_arc). Drop the lock immediately.
//   4. Old Arc has its refcount drop to zero once all in-flight searches
//      finish their reads. Memory is reclaimed automatically.
//
// Writes made while the new graph is built go to both graphs: the old one
// is given the new one as its shadow before the copy (`HnswIndex::mirror`).
// Before, they went to the old graph only and a pass after the swap took in
// the keys the copy lacked: a key the copy had and a write changed or
// deleted meanwhile kept, in the new graph, what the copy had.

pub fn compact_hnsw(
    index_store: &IndexStore,
    _db_store: &crate::store::Store,
    index_name: &str,
    field_name: &str,
) -> Result<usize, &'static str> {
    use std::sync::atomic::Ordering;

    // ── Step 1: snapshot the Arc<HnswIndex> for the named field ──────────
    let (old_arc, metric, m, ef_construction) = {
        let store = index_store.read();
        let def = match store.get(index_name) {
            Some(d) => d,
            None => return Err("index not found"),
        };

        let old_arc = match def.indexes.get(field_name) {
            Some(LiveIndex::Hnsw(arc)) => Arc::clone(arc),
            Some(_) => return Err("field is not HNSW"),
            None => return Err("no such vector field on index"),
        };

        if old_arc
            .compaction_in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("compaction already in progress");
        }

        let vf = match def.vector_field_by_name(field_name) {
            Some(f) => f,
            None => {
                old_arc
                    .compaction_in_progress
                    .store(false, Ordering::Release);
                return Err("vector field metadata missing");
            }
        };

        let metric = match &vf.field_type {
            FieldType::Vector { metric, .. } => metric.clone(),
            _ => {
                old_arc
                    .compaction_in_progress
                    .store(false, Ordering::Release);
                return Err("vector field type mismatch");
            }
        };

        let m = old_arc.m;
        let ef_construction = old_arc.ef_construction;
        (old_arc, metric, m, ef_construction)
    };

    struct CompactionGuard<'a>(&'a HnswIndex);
    impl<'a> Drop for CompactionGuard<'a> {
        fn drop(&mut self) {
            self.0
                .compaction_in_progress
                .store(false, std::sync::atomic::Ordering::Release);
        }
    }
    let _guard = CompactionGuard(&old_arc);

    // ── Step 2: build the new index from live nodes only ──────────────────
    //
    // The new graph is made first and given to the old one as its shadow:
    // from here on every write to the old graph is made to the new one too,
    // under the key's lock in the new graph, and marks the key there. The
    // copy below then leaves a marked key as its write left it. A write
    // either reaches the old graph before the copy reads it (and is copied)
    // or finds the shadow (and is made to the new graph itself), so the new
    // graph misses none, and holds no vector older than the old one's.
    let new_index = Arc::new(HnswIndex::new(m, ef_construction));
    *new_index.touched.lock() = Some(ahash::AHashSet::new());
    *old_arc.shadow.lock() = Some(Arc::clone(&new_index));
    let live_pairs: Vec<(String, Vec<f32>)> = {
        // A vector waiting in the backlog is its key's latest. The
        // backlog's lock and the graph's are never held together.
        let waiting: AHashMap<String, Vec<f32>> = old_arc
            .backlog
            .read()
            .iter()
            .map(|(k, w)| (k.to_string(), w.vector.to_vec()))
            .collect();
        let nodes = old_arc.nodes.read();
        let mut pairs: Vec<(String, Vec<f32>)> = nodes
            .iter()
            .filter(|(_, n)| !waiting.contains_key(&n.key))
            .filter_map(|(id, n)| Some((n.key.clone(), old_arc.vector(id)?.to_vec())))
            .collect();
        drop(nodes);
        pairs.extend(waiting);
        pairs
    };
    let mut copied = 0usize;
    for (key, vec) in live_pairs {
        let _key = new_index.backlog.lock_key(&key);
        if new_index
            .touched
            .lock()
            .as_ref()
            .is_some_and(|t| t.contains(&key))
        {
            continue;
        }
        insert_unit(&new_index, key, vec, &metric, postings::NO_DOC);
        copied += 1;
    }
    *new_index.touched.lock() = None;
    #[cfg(test)]
    crate::test_hooks::at("compact: rebuilt");

    // ── Step 3: swap into the named slot in `indexes` ─────────────────────
    // The old graph keeps its shadow: a write that found the old graph
    // before the swap still reaches the new one. When the old graph is not
    // the index's any more, the new one is let go at once.
    let swapped = {
        let mut store = index_store.write();
        match store.get_mut(index_name) {
            None => Err("index dropped during compaction"),
            Some(def) => match def.indexes.get(field_name) {
                Some(LiveIndex::Hnsw(current)) if Arc::ptr_eq(current, &old_arc) => {
                    def.indexes.insert(
                        field_name.to_string(),
                        LiveIndex::Hnsw(Arc::clone(&new_index)),
                    );
                    Ok(())
                }
                Some(LiveIndex::Hnsw(_)) => Err("index was replaced during compaction"),
                _ => Err("field changed type during compaction"),
            },
        }
    };
    if swapped.is_err() {
        *old_arc.shadow.lock() = None;
    }
    swapped.map(|()| copied)
}

/// Spawn the dedicated compaction worker thread.
/// Receives requests on `rx` and processes them serially.
pub fn spawn_compaction_worker(
    index_store: IndexStore,
    db_store: crate::store::Store,
    rx: CompactionRx,
) {
    std::thread::Builder::new()
        .name("hnsw-compaction".into())
        .spawn_released(move || {
            // Serial processing: one compaction at a time across all indexes.
            // If parallel compaction is ever needed (multiple busy indexes),
            // the fix is a thread pool here — not a tokio runtime.
            use std::sync::mpsc::RecvTimeoutError;
            loop {
                match rx.recv_timeout(COMPACTION_SWEEP) {
                    Ok(req) => compact_logged(&index_store, &db_store, &req),
                    Err(RecvTimeoutError::Timeout) => {}
                    // Channel closed — shutdown.
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                for req in past_threshold(&index_store) {
                    compact_logged(&index_store, &db_store, &req);
                }
            }
        })
        .expect("failed to spawn HNSW compaction worker");
}

/// How often the compaction worker looks for a graph past the compaction
/// threshold itself. Documents leave a graph by expiry, by a write that
/// takes them out of the index's filter, and by other paths that send no
/// request (as `DEL` does, see [`maybe_request_compaction`]); the look is
/// a read of the index store and two counters a graph, off the paths that
/// delete.
const COMPACTION_SWEEP: std::time::Duration = std::time::Duration::from_millis(500);

/// [`compact_hnsw`] for `req`, logged.
fn compact_logged(
    index_store: &IndexStore,
    db_store: &crate::store::Store,
    req: &CompactionRequest,
) {
    match compact_hnsw(index_store, db_store, &req.index_name, &req.field_name) {
        Ok(n) => {
            log_info!(
                "HNSW compaction complete for '{}' field '{}': {n} live vectors",
                req.index_name,
                req.field_name
            );
        }
        Err(e) => {
            log_warn!(
                "HNSW compaction skipped for '{}' field '{}': {e}",
                req.index_name,
                req.field_name
            );
        }
    }
}

/// The graphs of `index_store` past the thresholds a `DEL` asks for a
/// compaction at ([`wants_compaction`]). None while a load defers indexing.
fn past_threshold(index_store: &IndexStore) -> Vec<CompactionRequest> {
    if indexing_deferred() {
        return Vec::new();
    }
    graphs_past_threshold(index_store)
}

/// [`past_threshold`] whatever a load defers.
fn graphs_past_threshold(index_store: &IndexStore) -> Vec<CompactionRequest> {
    if index_store.none() {
        return Vec::new();
    }
    let store = index_store.read();
    let mut out = Vec::new();
    for (name, def) in store.iter() {
        if is_alias(name, def) {
            continue;
        }
        for (field_name, live) in def.indexes.iter() {
            if let LiveIndex::Hnsw(idx) = live
                && wants_compaction(idx)
            {
                out.push(CompactionRequest {
                    index_name: name.clone(),
                    field_name: field_name.clone(),
                });
            }
        }
    }
    out
}

/// Keeps compactions off the graphs of an index that is on its way out, until
/// it is dropped.
pub(crate) struct NotCompacted(Vec<Arc<HnswIndex>>);

impl Drop for NotCompacted {
    fn drop(&mut self) {
        for graph in &self.0 {
            graph.compaction_in_progress.store(false, Release);
        }
    }
}

/// [`NotCompacted`] of the index `name`, whose documents are about to be
/// deleted, and the index with them (`FT.DROPINDEX ... DD`). A compaction
/// started part way would build a graph that nothing will search, on a CPU
/// the searches and the deletes want, and have every delete made twice. A
/// graph that is being compacted already is left to it.
pub(crate) fn leaves_uncompacted(index_store: &IndexStore, name: &str) -> NotCompacted {
    let store = index_store.read();
    let graphs = store.get(name).into_iter().flat_map(|def| {
        def.indexes.values().filter_map(|live| match live {
            LiveIndex::Hnsw(graph) => Some(Arc::clone(graph)),
            LiveIndex::Flat(_) => None,
        })
    });
    let ours = graphs.filter(|graph| {
        let being = &graph.compaction_in_progress;
        being
            .compare_exchange(false, true, std::sync::atomic::Ordering::AcqRel, Acquire)
            .is_ok()
    });
    NotCompacted(ours.collect())
}

/// Whether graph `idx` is past the compaction thresholds and no compaction
/// of it is under way.
fn wants_compaction(idx: &HnswIndex) -> bool {
    idx.tombstone_count.load(Relaxed) >= COMPACTION_MIN_TOMBSTONES
        && idx.tombstone_ratio() >= COMPACTION_THRESHOLD
        && !idx.compaction_in_progress.load(Relaxed)
}

/// Check tombstone ratio for any indexes touched by this key delete and,
/// if they've crossed the threshold, send a compaction request.
///
/// Called immediately after `maybe_unindex` from the command handlers.
/// `try_send` never blocks — if the channel is full (32 pending requests)
/// or no receiver exists yet (during startup), we silently drop. The next
/// delete will re-check and re-queue, and the worker finds the graph on its
/// own look ([`COMPACTION_SWEEP`]).
pub fn maybe_request_compaction(
    index_store: &IndexStore,
    compaction_tx: &CompactionTx,
    deleted_key: &(impl AsRef<[u8]> + ?Sized),
) {
    let deleted_key = deleted_key.as_ref();
    if index_store.none() {
        return;
    }
    let store = index_store.read();
    for (name, def) in store.iter() {
        if is_alias(name, def) {
            continue;
        }
        let matches = def.prefixes.is_empty()
            || def
                .prefixes
                .iter()
                .any(|p| deleted_key.starts_with(p.as_bytes()));
        if !matches {
            continue;
        }
        // Each HNSW vector field is its own graph with its own tombstones.
        // Check each one independently — one field may need compaction
        // while another is fresh.
        for (field_name, live) in def.indexes.iter() {
            let idx = match live {
                LiveIndex::Hnsw(i) => i,
                _ => continue,
            };
            if !wants_compaction(idx) {
                continue;
            }
            let _ = compaction_tx.try_send(CompactionRequest {
                index_name: name.clone(),
                field_name: field_name.clone(),
            });
        }
    }
}

#[cfg(test)]
mod prepared_query_tests {
    use super::*;

    fn vector(dim: usize, seed: u64) -> Vec<f32> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..dim)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                ((state >> 40) as f32 / (1u64 << 24) as f32) * 4.0 - 2.0
            })
            .collect()
    }

    /// The scalar code the kernels replaced.
    fn scalar_cosine(a: &[f32], b: &[f32]) -> f32 {
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let ma = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        let mb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
        if ma * mb == 0.0 {
            return 1.0;
        }
        1.0 - dot / (ma * mb)
    }

    #[test]
    fn a_prepared_query_measures_what_distance_does() {
        let metrics = [
            DistanceMetric::Cosine,
            DistanceMetric::L2,
            DistanceMetric::InnerProduct,
        ];
        for dim in [1usize, 3, 7, 8, 15, 16, 25, 128, 512, 1536, 2048] {
            let q = vector(dim, dim as u64);
            let s = vector(dim, 7 + dim as u64);
            for metric in &metrics {
                let prepared = PreparedQuery::new(metric, &q);
                let want = distance(metric, &q, &s);
                let tol = 1e-4 * want.abs().max(1.0) * (dim as f32).sqrt();
                let got = prepared.to_raw(&s);
                assert!(
                    (got - want).abs() <= tol,
                    "{metric:?} {dim}: {got} vs {want}"
                );
            }
            // Against a vector the graph holds: of unit length for a cosine.
            let cosine = DistanceMetric::Cosine;
            let unit = normalize_to_unit(s.clone());
            let got = PreparedQuery::new(&cosine, &q).to_unit(&unit);
            let want = scalar_cosine(&q, &s);
            assert!(
                (got - want).abs() <= 1e-5,
                "unit cosine {dim}: {got} vs {want}"
            );
            assert!(
                (dist_cosine(&q, &s) - want).abs() <= 1e-5,
                "dist_cosine {dim}"
            );
        }
    }

    #[test]
    fn a_zero_vector_is_at_cosine_distance_one() {
        let cosine = DistanceMetric::Cosine;
        let zero = vec![0.0f32; 16];
        let v = vector(16, 3);
        assert_eq!(dist_cosine(&zero, &v), 1.0);
        assert_eq!(PreparedQuery::new(&cosine, &zero).to_raw(&v), 1.0);
        assert_eq!(PreparedQuery::new(&cosine, &v).to_raw(&zero), 1.0);
        assert_eq!(
            PreparedQuery::new(&cosine, &zero).to_unit(&normalize_to_unit(v)),
            1.0
        );
    }
}

#[cfg(test)]
mod flush_index_tests {
    use super::*;

    #[test]
    fn drop_all_indexes_drops_hnsw_arc() {
        let store = new_index_store();
        let def = IndexSchema {
            name: "idx".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["v:".into()],
            fields: vec![SchemaField {
                name: "vec".into(),
                field_type: FieldType::Vector {
                    algo: VectorAlgo::Hnsw {
                        m: 16,
                        ef_construction: 64,
                        ef_runtime: 10,
                    },
                    dim: 2,
                    metric: DistanceMetric::L2,
                    data_type: VectorType::Float32,
                },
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
        let graph = match def.indexes.get("vec") {
            Some(LiveIndex::Hnsw(arc)) => Arc::clone(arc),
            _ => panic!("expected HNSW field"),
        };
        hnsw_insert(&graph, "v:1".into(), vec![1.0, 0.0], &DistanceMetric::L2);
        store.write().insert("idx".into(), def);

        let weak = Arc::downgrade(&graph);
        drop(graph);
        assert_eq!(drop_all_indexes(&store), 1);
        assert!(store.read().is_empty());
        assert!(
            weak.upgrade().is_none(),
            "HNSW graph must be freed when FLUSHALL drops the index"
        );
    }

    #[test]
    fn create_args_carries_score_and_score_field() {
        let def = IndexSchema {
            name: "idx".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["s:".into()],
            fields: vec![SchemaField {
                name: "title".into(),
                field_type: FieldType::Text,
                options: FieldOptions::default(),
            }],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 0.5,
            score_field: Some("rank".into()),
            nofreqs: false,
            filter: None,
        }
        .into_def();
        let args: Vec<String> = def
            .create_args()
            .into_iter()
            .map(|a| String::from_utf8(a).unwrap())
            .collect();
        let at = |word: &str| args.iter().position(|a| a == word).unwrap();
        assert_eq!(args[at("SCORE") + 1], "0.5");
        assert_eq!(args[at("SCORE_FIELD") + 1], "rank");
        assert!(at("SCORE_FIELD") < at("SCHEMA"));
    }

    #[test]
    fn drop_indexes_for_db_keeps_other_dbs() {
        let store = new_index_store();
        let mk = |name: &str, db: usize| {
            IndexSchema {
                name: name.into(),
                db_index: db,
                on: IndexOn::Hash,
                prefixes: vec![],
                fields: vec![SchemaField {
                    name: "t".into(),
                    field_type: FieldType::Text,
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
            .into_def()
        };
        store.write().insert("a".into(), mk("a", 0));
        store.write().insert("b".into(), mk("b", 1));
        assert_eq!(drop_indexes_for_db(&store, 1), 1);
        let g = store.read();
        assert!(g.contains_key("a"));
        assert!(!g.contains_key("b"));
    }
}

#[cfg(test)]
mod alias_tests {
    use super::*;

    fn index(name: &str) -> IndexDef {
        IndexSchema {
            name: name.into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["doc:".into()],
            fields: vec![SchemaField {
                name: "t".into(),
                field_type: FieldType::Text,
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
        .into_def()
    }

    #[test]
    fn an_alias_resolves_to_its_index_and_goes_with_it() {
        let mut store = AHashMap::new();
        store.insert("idx".to_string(), index("idx"));
        let def = store["idx"].clone();
        set_alias(&mut store, "b", &def);
        set_alias(&mut store, "a", &def);

        assert_eq!(resolve_index_name(&store, "a").as_deref(), Some("idx"));
        assert_eq!(resolve_index_name(&store, "idx").as_deref(), Some("idx"));
        assert_eq!(resolve_index_name(&store, "nope"), None);
        assert_eq!(index_aliases(&store, "idx"), ["a", "b"]);
        assert!(is_alias("a", &store["a"]));
        assert!(!is_alias("idx", &store["idx"]));

        // An alias is not an index: it cannot be dropped as one.
        assert!(!remove_index(&mut store, "a"));
        assert!(remove_index(&mut store, "idx"));
        assert!(store.is_empty(), "aliases go with their index");
    }

    /// A document is indexed once, however many names the index has.
    #[test]
    fn documents_are_not_indexed_through_aliases() {
        let store = new_index_store();
        store.write().insert("idx".to_string(), index("idx"));
        {
            let mut g = store.write();
            let def = g["idx"].clone();
            set_alias(&mut g, "alias", &def);
        }
        maybe_index(
            &store,
            0,
            "doc:1",
            &[("t".to_string(), Arc::from(&b"hello world"[..]))],
            Write::Fields,
        );
        let g = store.read();
        assert_eq!(g["idx"].text.read().doc_count(), 1);
        assert_eq!(g["alias"].text.read().doc_count(), 0);
    }

    #[test]
    fn aliases_are_restored_with_their_schema() {
        let store = new_index_store();
        let schema = IndexSchema {
            name: "idx".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec![],
            fields: vec![],
            aliases: vec!["a".into()],
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        };
        register_index_schemas(&store, &[schema], &Default::default());
        let g = store.read();
        assert_eq!(resolve_index_name(&g, "a").as_deref(), Some("idx"));
        assert_eq!(index_aliases(&g, "idx"), ["a"]);
    }
}

#[cfg(test)]
mod concurrent_insert_tests {
    use super::*;
    use rand::{Rng, SeedableRng};

    fn random_vectors(n: usize, dim: usize, seed: u64) -> Vec<Vec<f32>> {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        (0..n)
            .map(|_| (0..dim).map(|_| rng.r#gen::<f32>() - 0.5).collect())
            .collect()
    }

    /// Inserts link themselves in under their neighbours' locks alone, while
    /// searches run and keys are overwritten (which takes the write lock).
    /// The graph that comes out must be whole, and every vector findable.
    #[test]
    fn concurrent_inserts_searches_and_overwrites_leave_a_whole_graph() {
        const THREADS: usize = 8;
        const PER_THREAD: usize = 1500;
        const DIM: usize = 16;
        let metric = DistanceMetric::Cosine;
        let index = Arc::new(HnswIndex::new(16, 100));
        let vectors: Vec<Vec<Vec<f32>>> = (0..THREADS)
            .map(|t| random_vectors(PER_THREAD, DIM, t as u64))
            .collect();

        std::thread::scope(|s| {
            for (t, vs) in vectors.iter().enumerate() {
                let index = &index;
                let metric = &metric;
                s.spawn(move || {
                    for (i, v) in vs.iter().enumerate() {
                        hnsw_insert(index, format!("k:{t}:{i}"), v.clone(), metric);
                        if i % 10 == 0 {
                            knn_hnsw(index, v, 5, 50, metric);
                        }
                        // Overwrite an earlier key now and then: a tombstone
                        // under the write lock, then a fresh insert.
                        if i % 100 == 99 {
                            let j = i - 50;
                            hnsw_insert(index, format!("k:{t}:{j}"), vs[j].clone(), metric);
                        }
                    }
                });
            }
        });

        let nodes = index.nodes.read();
        let count = nodes.count();
        let overwrites = THREADS * (PER_THREAD / 100);
        // An overwrite deletes the key's node and the slot is filled again
        // by a later insert: the graph grows by fewer slots than inserts.
        let tombstones = index.tombstone_count.load(Relaxed);
        assert_eq!(index.live_count.load(Relaxed), THREADS * PER_THREAD);
        assert!(tombstones <= overwrites, "{tombstones} empty slots");
        assert_eq!(count, THREADS * PER_THREAD + tombstones);
        let mut list = Vec::new();
        for (id, node) in nodes.iter() {
            for lc in 0..node.layer_count() {
                list.clear();
                index.links(&nodes, id, lc, &mut list);
                let m_max = if lc == 0 { index.m0 } else { index.m };
                assert!(
                    list.len() <= m_max + slack(m_max),
                    "node {id} layer {lc}: {} links",
                    list.len()
                );
                for &nb in &list {
                    let nb = nb as usize;
                    assert!(nb < count && nb != id, "node {id} links to {nb}");
                }
            }
        }
        drop(nodes);

        // Every vector is found as its own nearest neighbour (nearly always:
        // HNSW is approximate).
        let mut found = 0;
        for (t, vs) in vectors.iter().enumerate() {
            for (i, v) in vs.iter().enumerate() {
                let hits = knn_hnsw(&index, v, 1, 100, &metric);
                if hits.first().is_some_and(|h| h.key == format!("k:{t}:{i}")) {
                    found += 1;
                }
            }
        }
        let total = THREADS * PER_THREAD;
        assert!(found * 100 >= total * 98, "found {found} of {total}");
    }

    /// Inserts racing into an empty graph: one becomes the entry point and
    /// the others link to it, so that no node is left with no links.
    #[test]
    fn inserts_racing_into_an_empty_graph_all_link() {
        const THREADS: usize = 4;
        let metric = DistanceMetric::Cosine;
        for round in 0..300u64 {
            let index = Arc::new(HnswIndex::new(8, 50));
            let vectors = random_vectors(THREADS * 2, 8, round);
            let start = std::sync::Barrier::new(THREADS);
            std::thread::scope(|s| {
                for t in 0..THREADS {
                    let (index, metric, start, vectors) = (&index, &metric, &start, &vectors);
                    s.spawn(move || {
                        start.wait();
                        for i in 0..2 {
                            let v = vectors[t * 2 + i].clone();
                            hnsw_insert(index, format!("k:{t}:{i}"), v, metric);
                        }
                    });
                }
            });
            assert_eq!(index.live_count.load(Relaxed), THREADS * 2);
            let nodes = index.nodes.read();
            let mut list = Vec::new();
            for (id, _) in nodes.iter() {
                list.clear();
                index.links(&nodes, id, 0, &mut list);
                assert!(!list.is_empty(), "round {round}: node {id} has no links");
            }
        }
    }
}

#[cfg(test)]
mod slot_reuse_tests {
    use super::*;

    fn point(i: usize) -> Vec<f32> {
        vec![i as f32, (i % 7) as f32, 1.0, 2.0]
    }

    /// A graph past the size searched by brute force.
    fn graph(n: usize) -> Arc<HnswIndex> {
        let index = Arc::new(HnswIndex::new(8, 64));
        for i in 0..n {
            hnsw_insert(&index, format!("k{i}"), point(i), &DistanceMetric::L2);
        }
        index
    }

    #[test]
    fn a_deleted_nodes_slot_is_filled_by_the_next_insert() {
        let metric = DistanceMetric::L2;
        let index = graph(600);
        let live = LiveIndex::Hnsw(Arc::clone(&index));
        unindex_vector(&live, "k10");
        assert_eq!(index.tombstone_count.load(Relaxed), 1);
        assert_eq!(index.live_count.load(Relaxed), 599);
        let slots_before = index.nodes.read().count();

        hnsw_insert(&index, "new".into(), vec![10.25, 3.0, 1.0, 2.0], &metric);
        assert_eq!(index.nodes.read().count(), slots_before, "no new slot");
        assert_eq!(index.tombstone_count.load(Relaxed), 0);
        assert_eq!(index.live_count.load(Relaxed), 600);
        assert_eq!(index.key_to_id.read().get("new"), Some(&10));

        let hits = knn_hnsw(&index, &[10.25, 3.0, 1.0, 2.0], 1, 64, &metric);
        assert_eq!(hits[0].key, "new");
        assert!(hits[0].score < 1e-6);
        let all = knn_hnsw(&index, &point(10), 600, 600, &metric);
        assert!(
            all.iter().all(|h| h.key != "k10"),
            "the deleted key is gone"
        );
        // Every result is measured against its own vector.
        for h in &all {
            let i: usize = match h.key.strip_prefix('k') {
                Some(i) => i.parse().unwrap(),
                None => continue,
            };
            let want = dist_l2_sq(&point(10), &point(i));
            assert!(
                (h.score - want).abs() < 1e-3,
                "{}: {} vs {want}",
                h.key,
                h.score
            );
        }
    }

    #[test]
    fn an_overwritten_key_keeps_its_slot() {
        let metric = DistanceMetric::L2;
        let index = graph(600);
        let slots_before = index.nodes.read().count();
        for round in 0..3 {
            hnsw_insert(
                &index,
                "k5".into(),
                vec![1000.0 + round as f32, 0.0, 0.0, 0.0],
                &metric,
            );
        }
        assert_eq!(index.nodes.read().count(), slots_before);
        assert_eq!(index.live_count.load(Relaxed), 600);
        assert_eq!(index.tombstone_count.load(Relaxed), 0);
        let hits = knn_hnsw(&index, &[1002.0, 0.0, 0.0, 0.0], 1, 64, &metric);
        assert_eq!(hits[0].key, "k5");
        assert!(hits[0].score < 1e-3);
    }

    #[test]
    fn a_restored_graph_fills_its_deleted_slots_first() {
        let metric = DistanceMetric::L2;
        let node = |key: &str, v: [f32; 2], links: Vec<usize>| {
            Some(RestoredNode {
                key: key.into(),
                vector: v.to_vec(),
                neighbors: vec![links],
            })
        };
        // The entry point saved is a deleted slot; a link points past the
        // graph.
        let nodes = vec![
            node("a", [1.0, 0.0], vec![2, 9]),
            None,
            node("c", [0.0, 1.0], vec![0]),
        ];
        let index = Arc::new(HnswIndex::restore(8, 64, nodes, Some(1)));
        assert_eq!(index.live_count.load(Relaxed), 2);
        assert_eq!(index.tombstone_count.load(Relaxed), 1);
        let ep = index.entry_point.read().unwrap();
        assert!(index.is_live(ep));
        let mut links = Vec::new();
        index.links(&index.nodes.read(), 0, 0, &mut links);
        assert_eq!(links, [2]);

        hnsw_insert(&index, "b".into(), vec![1.0, 1.0], &metric);
        assert_eq!(index.nodes.read().count(), 3);
        assert_eq!(index.key_to_id.read().get("b"), Some(&1));
        let hits = knn_hnsw(&index, &[1.0, 1.0], 3, 50, &metric);
        assert_eq!(hits[0].key, "b");
        assert_eq!(hits.len(), 3);
    }

    #[test]
    fn deletes_and_inserts_racing_searches_leave_every_answer_right() {
        let metric = DistanceMetric::L2;
        let index = graph(1000);
        std::thread::scope(|s| {
            for t in 0..4 {
                let index = &index;
                let metric = &metric;
                s.spawn(move || {
                    for r in 0..200 {
                        let i = (t * 250 + r) % 1000;
                        let live = LiveIndex::Hnsw(Arc::clone(index));
                        unindex_vector(&live, &format!("k{i}"));
                        hnsw_insert(index, format!("k{i}"), point(i), metric);
                    }
                });
            }
            for _ in 0..2 {
                let index = &index;
                let metric = &metric;
                s.spawn(move || {
                    for r in 0..300 {
                        let q = point(r * 3 % 1000);
                        for h in knn_hnsw(index, &q, 10, 64, metric) {
                            let i: usize = h.key[1..].parse().unwrap();
                            let want = dist_l2_sq(&q, &point(i));
                            assert!((h.score - want).abs() < 1e-3, "{}: {}", h.key, h.score);
                        }
                    }
                });
            }
        });
        assert_eq!(index.live_count.load(Relaxed), 1000);
        assert_eq!(
            index.nodes.read().count(),
            1000 + index.tombstone_count.load(Relaxed)
        );
    }
}

#[cfg(test)]
mod compaction_catch_up_tests {
    use super::*;
    use crate::types::KiviDBValue;

    fn blob(v: &[f32]) -> Arc<[u8]> {
        v.iter()
            .flat_map(|x| x.to_le_bytes())
            .collect::<Vec<u8>>()
            .into()
    }

    /// `HSET key v <v>` as the command does it: the store, then the index.
    fn hset(store: &crate::store::Store, indexes: &IndexStore, key: &str, v: &[f32]) {
        let pairs: Vec<(String, Arc<[u8]>)> = vec![("v".into(), blob(v))];
        let hash: crate::types::HashFields = pairs.iter().cloned().collect();
        crate::store::get_shard(&store[0], key)
            .write()
            .insert(key, KiviDBValue::Hash(Arc::new(RwLock::new(hash))));
        maybe_index(indexes, 0, key, &pairs, Write::Whole);
    }

    fn del(store: &crate::store::Store, indexes: &IndexStore, key: &str) {
        crate::store::get_shard(&store[0], key).write().remove(key);
        maybe_unindex(indexes, 0, key);
    }

    fn point(i: usize) -> Vec<f32> {
        vec![(i % 37) as f32, (i / 37) as f32, (i % 11) as f32, 1.0]
    }

    fn graph(indexes: &IndexStore) -> Arc<HnswIndex> {
        match indexes.read().get("cmp").unwrap().indexes.get("v") {
            Some(LiveIndex::Hnsw(g)) => Arc::clone(g),
            _ => unreachable!(),
        }
    }

    fn schema() -> IndexSchema {
        IndexSchema {
            name: "cmp".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["cmp:".into()],
            fields: vec![SchemaField {
                name: "v".into(),
                field_type: FieldType::Vector {
                    algo: VectorAlgo::Hnsw {
                        m: 16,
                        ef_construction: 64,
                        ef_runtime: 10,
                    },
                    dim: 4,
                    metric: DistanceMetric::L2,
                    data_type: VectorType::Float32,
                },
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
    }

    /// An index on its way out with its documents is not compacted, and can be
    /// again if it is not dropped after all.
    #[test]
    fn an_index_that_is_leaving_is_not_compacted() {
        let store = crate::store::new_store(1);
        let indexes = new_index_store();
        indexes.write().insert("cmp".into(), schema().into_def());
        for i in 0..300 {
            hset(&store, &indexes, &format!("cmp:{i}"), &point(i));
        }
        let leaving = leaves_uncompacted(&indexes, "cmp");
        for i in 0..200 {
            del(&store, &indexes, &format!("cmp:{i}"));
        }
        assert!(graphs_past_threshold(&indexes).is_empty());
        assert!(compact_hnsw(&indexes, &store, "cmp", "v").is_err());
        drop(leaving);
        assert_eq!(graphs_past_threshold(&indexes).len(), 1);
        assert!(compact_hnsw(&indexes, &store, "cmp", "v").is_ok());
        // One being compacted already is left to it.
        let graph = graph(&indexes);
        graph.compaction_in_progress.store(true, Release);
        drop(leaves_uncompacted(&indexes, "cmp"));
        assert!(graph.compaction_in_progress.load(Relaxed));
    }

    /// A key written over, and one deleted, while a compaction rebuilds the
    /// graph (after it copied them, before the new graph replaces the old)
    /// are found as they are now in the new graph: the catch-up pass used
    /// to skip every key the rebuild had copied.
    #[test]
    fn writes_during_the_rebuild_are_in_the_compacted_graph() {
        let store = crate::store::new_store(1);
        let indexes = new_index_store();
        let def = schema().into_def();
        indexes.write().insert("cmp".into(), def);
        for i in 0..600 {
            hset(&store, &indexes, &format!("cmp:{i}"), &point(i));
        }
        let far = [1000.0, 1000.0, 1000.0, 1000.0];
        {
            let (store, indexes) = (Arc::clone(&store), indexes.clone());
            crate::test_hooks::set("compact: rebuilt", move || {
                hset(&store, &indexes, "cmp:5", &far);
                del(&store, &indexes, "cmp:6");
            });
        }
        compact_hnsw(&indexes, &store, "cmp", "v").unwrap();
        crate::test_hooks::clear("compact: rebuilt");
        let g = graph(&indexes);
        let metric = DistanceMetric::L2;
        let near = knn_hnsw(&g, &far, 1, 64, &metric);
        assert_eq!(near[0].key, "cmp:5", "cmp:5 kept the vector it had before");
        let at_old = knn_hnsw(&g, &point(5), 3, 64, &metric);
        assert!(at_old.iter().all(|r| r.key != "cmp:5"));
        assert!(
            !g.key_to_id.read().contains_key("cmp:6"),
            "a deleted key stayed"
        );
        assert_eq!(g.live_count.load(Relaxed), 599);
    }
}

#[cfg(test)]
mod removal_reach_tests {
    use super::*;
    use rand::{Rng, SeedableRng};

    /// 1,200 random 4-d vectors, then 150 within 0.001 of one point, then
    /// six more at that point: the six are linked mostly through the 150.
    fn group(round: u64) -> (Arc<HnswIndex>, Vec<Vec<f32>>, rand::rngs::StdRng) {
        group_in(&DistanceMetric::L2, round)
    }

    /// [`group`] in a graph of `metric`. For an inner product the vectors
    /// are of unit length, so that each is its own nearest.
    fn group_in(
        metric: &DistanceMetric,
        round: u64,
    ) -> (Arc<HnswIndex>, Vec<Vec<f32>>, rand::rngs::StdRng) {
        let shape = |v: Vec<f32>| match metric {
            DistanceMetric::InnerProduct => normalize_to_unit(v),
            _ => v,
        };
        let mut rng = rand::rngs::StdRng::seed_from_u64(round);
        let index = Arc::new(HnswIndex::new(16, 200));
        for i in 0..1200 {
            let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
            hnsw_insert(&index, format!("r{i}"), shape(v), metric);
        }
        let p: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
        for i in 0..150 {
            let v: Vec<f32> = p
                .iter()
                .map(|c| c + rng.gen_range(-0.001f32..0.001))
                .collect();
            hnsw_insert(&index, format!("c{i}"), shape(v), metric);
        }
        let six: Vec<Vec<f32>> = (0..6)
            .map(|i| shape(p.iter().map(|c| c + 0.0001 * (i + 1) as f32).collect()))
            .collect();
        for (i, v) in six.iter().enumerate() {
            hnsw_insert(&index, format!("s{i}"), v.clone(), metric);
        }
        (index, six, rng)
    }

    /// Each of the six finds itself and the other five, and none of the 150.
    fn six_found(index: &HnswIndex, six: &[Vec<f32>], round: u64) {
        six_found_in(index, six, round, &DistanceMetric::L2);
    }

    /// [`six_found`] in a graph of `metric`.
    fn six_found_in(index: &HnswIndex, six: &[Vec<f32>], round: u64, metric: &DistanceMetric) {
        for (i, v) in six.iter().enumerate() {
            let hits = knn_hnsw(index, v, 10, 4000, metric);
            let own = format!("s{i}");
            assert!(
                hits.iter().any(|h| h.key == own),
                "round {round}: {own} not among {:?}",
                hits.iter().map(|h| h.key.as_str()).collect::<Vec<_>>()
            );
            let found = hits.iter().filter(|h| h.key.starts_with('s')).count();
            assert_eq!(found, 6, "round {round} {metric:?}: {found} of the six");
            // None of the 150 where they were (an overwritten one may be
            // among the ten, from where it is now).
            assert!(
                hits.iter()
                    .all(|h| !h.key.starts_with('c') || h.score > 1e-4),
                "round {round}: one of the 150 at its old place"
            );
        }
    }

    /// The group of 150 leaves the graph; an unfiltered KNN for each of the
    /// six finds it, walking through the deleted nodes.
    #[test]
    fn knn_finds_nodes_linked_through_a_deleted_group() {
        for round in 0..8u64 {
            let (index, six, _) = group(round);
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for i in 0..150 {
                unindex_vector(&live, &format!("c{i}"));
            }
            assert_eq!(index.tombstone_count.load(Relaxed), 150);
            six_found(&index, &six, round);
        }
    }

    /// The 150 are written again with vectors elsewhere: each overwrite
    /// fills the slot it empties, and the nodes that linked to it link to
    /// its nearest neighbour instead.
    #[test]
    fn knn_finds_nodes_linked_through_an_overwritten_group() {
        let metric = DistanceMetric::L2;
        for round in 0..8u64 {
            let (index, six, mut rng) = group(round);
            let slots_before = index.nodes.read().count();
            for i in 0..150 {
                let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                hnsw_insert(&index, format!("c{i}"), v, &metric);
            }
            assert_eq!(index.nodes.read().count(), slots_before);
            assert_eq!(index.tombstone_count.load(Relaxed), 0);
            six_found(&index, &six, round);
        }
    }

    /// A graph read back from what a snapshot keeps of it (no deleted node)
    /// finds the six as well.
    #[test]
    fn a_graph_read_back_finds_nodes_linked_through_a_deleted_group() {
        for round in 0..8u64 {
            let (index, six, _) = group(round);
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for i in 0..150 {
                unindex_vector(&live, &format!("c{i}"));
            }
            let nodes = index.nodes.read();
            let count = nodes.count();
            let mut memo = SavedLinks::default();
            let saved: Vec<Option<RestoredNode>> = (0..count)
                .map(|id| {
                    let (node, vector) = (nodes.get(id)?, index.vector(id)?);
                    let neighbors = (0..node.layer_count())
                        .map(|layer| {
                            let mut out = Vec::new();
                            index.saved_links(&nodes, id, layer, count, &mut memo, &mut out);
                            out.into_iter().map(|x| x as usize).collect()
                        })
                        .collect();
                    Some(RestoredNode {
                        key: node.key.clone(),
                        vector: vector.to_vec(),
                        neighbors,
                    })
                })
                .collect();
            let entry_point = *index.entry_point.read();
            drop(nodes);
            let back = HnswIndex::restore(16, 200, saved, entry_point);
            assert_eq!(back.tombstone_count.load(Relaxed), 150);
            six_found(&back, &six, round);
        }
    }

    /// The 150 leave the graph, and 150 new documents elsewhere fill their
    /// slots.
    #[test]
    fn knn_finds_nodes_after_the_group_is_deleted_and_its_slots_filled() {
        let metric = DistanceMetric::L2;
        for round in 0..8u64 {
            let (index, six, mut rng) = group(round);
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for i in 0..150 {
                unindex_vector(&live, &format!("c{i}"));
            }
            for i in 0..150 {
                let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                hnsw_insert(&index, format!("n{i}"), v, &metric);
            }
            assert_eq!(index.tombstone_count.load(Relaxed), 0);
            six_found(&index, &six, round);
        }
    }

    fn keys_of(hits: Vec<KnnResult>) -> Vec<String> {
        let mut keys: Vec<String> = hits.into_iter().map(|h| h.key).collect();
        keys.sort();
        keys
    }

    /// The keys of the `k` live nodes nearest `q`, each measured, sorted.
    fn nearest_measured(index: &HnswIndex, q: &[f32], k: usize) -> Vec<String> {
        let nodes = index.nodes.read();
        let mut all: Vec<(f32, String)> = nodes
            .iter()
            .filter_map(|(id, n)| {
                let v = index.vector(id)?;
                Some((distance(&DistanceMetric::L2, q, v), n.key.clone()))
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut keys: Vec<String> = all.into_iter().take(k).map(|(_, key)| key).collect();
        keys.sort();
        keys
    }

    /// A filtered KNN for each of the six finds the six through the deleted
    /// group: one that lets in only the six, with an `ef` of 200 (it walks
    /// through up to that many deleted nodes), and one that lets in every
    /// node.
    #[test]
    fn a_filtered_knn_walks_through_a_deleted_group() {
        let metric = DistanceMetric::L2;
        for round in 0..8u64 {
            let (index, six, _) = group(round);
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for i in 0..150 {
                unindex_vector(&live, &format!("c{i}"));
            }
            for v in &six {
                let mut only_six = |n: &HnswNode| n.key.starts_with('s');
                let (hits, cut) =
                    knn_hnsw_admitting(&index, v, 6, 200, &metric, &mut only_six, usize::MAX, None)
                        .expect("a walk with no budget");
                assert!(!cut);
                let keys = keys_of(hits);
                assert_eq!(keys, ["s0", "s1", "s2", "s3", "s4", "s5"], "round {round}");
                let mut every = |_: &HnswNode| true;
                let (hits, _) =
                    knn_hnsw_admitting(&index, v, 10, 4000, &metric, &mut every, usize::MAX, None)
                        .expect("a walk with no budget");
                let keys = keys_of(hits);
                let found = keys.iter().filter(|k| k.starts_with('s')).count();
                assert_eq!(found, 6, "round {round}: {keys:?}");
                assert!(keys.iter().all(|k| !k.starts_with('c')), "round {round}");
            }
        }
    }

    /// The entry point and every other node above layer 0 are deleted: a
    /// search starts from the deleted entry point, at its level (not from
    /// another node at layer 0), at an `ef` of 4000 or of 10, and finds the
    /// nearest live nodes, filtered or not.
    #[test]
    fn a_search_starts_from_a_deleted_entry_point() {
        let metric = DistanceMetric::L2;
        for round in 0..4u64 {
            let mut rng = rand::rngs::StdRng::seed_from_u64(100 + round);
            let index = Arc::new(HnswIndex::new(16, 200));
            for i in 0..1200 {
                let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                hnsw_insert(&index, format!("r{i}"), v, &metric);
            }
            let ep = index.entry_point.read().expect("an entry point");
            let upper: Vec<String> = {
                let nodes = index.nodes.read();
                assert!(nodes.get(ep).is_some_and(|n| n.level > 0), "round {round}");
                nodes
                    .iter()
                    .filter(|(_, n)| n.level > 0)
                    .map(|(_, n)| n.key.clone())
                    .collect()
            };
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for key in &upper {
                unindex_vector(&live, key);
            }
            assert!(!index.is_live(ep));
            assert_eq!(*index.entry_point.read(), Some(ep));
            assert!(
                index.live_count.load(Relaxed) >= 500,
                "a graph walk, not a scan"
            );
            let ep_level = index.nodes.read().get(ep).map_or(0, |n| n.level);
            let descent = || DESCENT_FROM.take();
            for _ in 0..20 {
                let q: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                let want = nearest_measured(&index, &q, 10);
                let got = keys_of(knn_hnsw(&index, &q, 10, 4000, &metric));
                assert_eq!(got, want, "round {round}");
                assert_eq!(descent(), Some((ep, ep_level)), "round {round}");
                let mut every = |_: &HnswNode| true;
                let (hits, _) =
                    knn_hnsw_admitting(&index, &q, 10, 4000, &metric, &mut every, usize::MAX, None)
                        .expect("a walk with no budget");
                assert_eq!(keys_of(hits), want, "round {round}, filtered");
                assert_eq!(descent(), Some((ep, ep_level)), "round {round}, filtered");
                // A small `ef` starts from the same place, and keeps live
                // nodes only.
                let hits = knn_hnsw(&index, &q, 10, 10, &metric);
                assert_eq!(descent(), Some((ep, ep_level)), "round {round}, ef 10");
                assert_eq!(hits.len(), 10, "round {round}, ef 10");
                assert!(hits.iter().all(|h| !upper.contains(&h.key)));
                if let Some((hits, _)) =
                    knn_hnsw_admitting(&index, &q, 10, 10, &metric, &mut every, usize::MAX, None)
                {
                    assert!(hits.iter().all(|h| !upper.contains(&h.key)));
                }
                assert_eq!(
                    descent(),
                    Some((ep, ep_level)),
                    "round {round}, filtered ef 10"
                );
            }
        }
    }

    /// What `write_hnsw_graph` writes of a graph the group of 150 left, read
    /// back by `read_hnsw_graphs`, finds the six: in an L2, a cosine and an
    /// inner-product graph. Each node read back has no more links than it
    /// had, none to itself, none twice and none to a deleted node.
    #[test]
    fn a_snapshot_of_a_graph_finds_nodes_linked_through_a_deleted_group() {
        let metrics = [
            DistanceMetric::L2,
            DistanceMetric::Cosine,
            DistanceMetric::InnerProduct,
        ];
        for metric in &metrics {
            for round in 0..4u64 {
                let (index, six, _) = group_in(metric, round);
                let live = LiveIndex::Hnsw(Arc::clone(&index));
                for i in 0..150 {
                    unindex_vector(&live, &format!("c{i}"));
                }
                let mut buf: Vec<u8> = 1u32.to_le_bytes().to_vec();
                crate::snapshot::write_hnsw_graph(&mut buf, "i", "v", &index).unwrap();
                let graphs =
                    crate::snapshot::read_hnsw_graphs(&mut std::io::Cursor::new(buf)).unwrap();
                let back = Arc::clone(&graphs["i"]["v"]);
                assert_eq!(back.tombstone_count.load(Relaxed), 150);
                {
                    let (was, now) = (index.nodes.read(), back.nodes.read());
                    for id in 0..was.count() {
                        if !index.is_live(id) {
                            assert!(!back.is_live(id));
                            continue;
                        }
                        let layers = was.get(id).map_or(0, |n| n.layer_count());
                        for layer in 0..layers {
                            let (mut before, mut after) = (Vec::new(), Vec::new());
                            index.links(&was, id, layer, &mut before);
                            back.links(&now, id, layer, &mut after);
                            assert!(after.len() <= before.len(), "{id} at {layer}");
                            assert!(
                                after
                                    .iter()
                                    .all(|&x| x as usize != id && back.is_live(x as usize)),
                                "{id} at {layer}: {after:?}"
                            );
                            let mut once = after.clone();
                            once.sort_unstable();
                            once.dedup();
                            assert_eq!(once.len(), after.len(), "{id} at {layer}");
                        }
                    }
                }
                six_found_in(&back, &six, round, metric);
            }
        }
    }

    /// Half the nodes above layer 0 are deleted, and a third of the others:
    /// what a snapshot keeps of each layer links only to live nodes that
    /// have that layer. A deleted node's stand-ins are its own at each
    /// layer: those found at layer 0 (most of them at layer 0 only) are not
    /// taken for a link at layer 1.
    #[test]
    fn a_snapshot_links_each_layer_to_nodes_of_that_layer() {
        let metric = DistanceMetric::L2;
        for round in 0..4u64 {
            let mut rng = rand::rngs::StdRng::seed_from_u64(200 + round);
            let index = Arc::new(HnswIndex::new(16, 200));
            for i in 0..1500 {
                let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                hnsw_insert(&index, format!("r{i}"), v, &metric);
            }
            let doomed: Vec<String> = {
                let nodes = index.nodes.read();
                nodes
                    .iter()
                    .filter(|(id, n)| {
                        if n.level > 0 {
                            id % 2 == 0
                        } else {
                            id % 3 == 0
                        }
                    })
                    .map(|(_, n)| n.key.clone())
                    .collect()
            };
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for key in &doomed {
                unindex_vector(&live, key);
            }
            // The case looked for: live nodes link above layer 0 to deleted
            // nodes that live nodes link to at layer 0 as well.
            let mut above = 0;
            {
                let nodes = index.nodes.read();
                let mut at_zero = ahash::AHashSet::new();
                let mut list = Vec::new();
                for (id, _) in nodes.iter().filter(|(id, _)| index.is_live(*id)) {
                    list.clear();
                    index.links(&nodes, id, 0, &mut list);
                    at_zero.extend(list.iter().copied().filter(|&x| !index.is_live(x as usize)));
                }
                for (id, n) in nodes.iter().filter(|(id, _)| index.is_live(*id)) {
                    for layer in 1..n.layer_count() {
                        list.clear();
                        index.links(&nodes, id, layer, &mut list);
                        above += list.iter().filter(|x| at_zero.contains(*x)).count();
                    }
                }
            }
            assert!(above > 0, "round {round}");
            let mut buf: Vec<u8> = 1u32.to_le_bytes().to_vec();
            crate::snapshot::write_hnsw_graph(&mut buf, "i", "v", &index).unwrap();
            let graphs = crate::snapshot::read_hnsw_graphs(&mut std::io::Cursor::new(buf)).unwrap();
            let back = Arc::clone(&graphs["i"]["v"]);
            let now = back.nodes.read();
            let mut after = Vec::new();
            let mut checked = 0;
            for id in (0..now.count()).filter(|&id| back.is_live(id)) {
                let layers = now.get(id).map_or(0, |n| n.layer_count());
                for layer in 0..layers {
                    after.clear();
                    back.links(&now, id, layer, &mut after);
                    for &x in &after {
                        let level = now.get(x as usize).map_or(0, |n| n.level);
                        assert!(back.is_live(x as usize), "round {round}: {id} at {layer}");
                        assert!(
                            level >= layer,
                            "round {round}: {id} links at layer {layer} to {x}, of level {level}"
                        );
                        checked += usize::from(layer > 0);
                    }
                }
            }
            assert!(checked > 0, "round {round}");
        }
    }

    /// Most of an index leaves it, with no `DEL` and so no compaction
    /// request; the compaction worker's look ([`graphs_past_threshold`])
    /// finds the graph. A KNN finds the nearest live documents before the
    /// compaction and after it. The documents leave by [`unindex_vector`],
    /// which does not read the process-wide [`DEFER_INDEXING`] another
    /// test may hold.
    #[test]
    fn expiry_of_most_of_an_index_brings_a_compaction() {
        let metric = DistanceMetric::L2;
        let store = crate::store::new_store(1);
        let indexes = new_index_store();
        let def = IndexSchema {
            name: "exp".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["exp:".into()],
            fields: vec![SchemaField {
                name: "v".into(),
                field_type: FieldType::Vector {
                    algo: VectorAlgo::Hnsw {
                        m: 16,
                        ef_construction: 200,
                        ef_runtime: 10,
                    },
                    dim: 4,
                    metric: DistanceMetric::L2,
                    data_type: VectorType::Float32,
                },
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
        indexes.write().insert("exp".into(), def);
        let graph = || match indexes.read().get("exp").unwrap().indexes.get("v") {
            Some(LiveIndex::Hnsw(g)) => Arc::clone(g),
            _ => unreachable!(),
        };
        let mut rng = rand::rngs::StdRng::seed_from_u64(9);
        let g = graph();
        for i in 0..3000 {
            let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
            hnsw_insert(&g, format!("exp:{i}"), v, &metric);
        }
        assert!(graphs_past_threshold(&indexes).is_empty());
        let live = LiveIndex::Hnsw(Arc::clone(&g));
        for i in (0..3000).filter(|i| i % 5 != 0) {
            unindex_vector(&live, &format!("exp:{i}"));
        }
        assert_eq!(g.live_count.load(Relaxed), 600);
        assert_eq!(g.tombstone_count.load(Relaxed), 2400);
        let wanted = graphs_past_threshold(&indexes);
        assert_eq!(wanted.len(), 1);
        assert_eq!(
            (wanted[0].index_name.as_str(), wanted[0].field_name.as_str()),
            ("exp", "v")
        );
        let queries: Vec<Vec<f32>> = (0..20)
            .map(|_| (0..4).map(|_| rng.r#gen::<f32>()).collect())
            .collect();
        for q in &queries {
            let want = nearest_measured(&g, q, 10);
            assert_eq!(keys_of(knn_hnsw(&g, q, 10, 4000, &metric)), want);
        }
        compact_hnsw(&indexes, &store, "exp", "v").unwrap();
        let compacted = graph();
        assert!(!Arc::ptr_eq(&g, &compacted));
        assert_eq!(compacted.live_count.load(Relaxed), 600);
        assert_eq!(compacted.tombstone_count.load(Relaxed), 0);
        assert!(graphs_past_threshold(&indexes).is_empty());
        for q in &queries {
            let want = nearest_measured(&compacted, q, 10);
            assert_eq!(keys_of(knn_hnsw(&compacted, q, 10, 4000, &metric)), want);
        }
    }

    /// 99% of a graph's nodes are deleted. A walk of layer 0 queues at most
    /// `deleted_hops(ef)` of them to walk through, a filtered one at most
    /// `filtered_deleted_hops(ef)`; with fewer live nodes than `ef` to hold,
    /// each walk goes on to its bound.
    #[test]
    fn a_walk_through_a_mostly_deleted_graph_queues_at_most_its_bound() {
        let metric = DistanceMetric::L2;
        let mut rng = rand::rngs::StdRng::seed_from_u64(21);
        let index = Arc::new(HnswIndex::new(16, 64));
        for i in 0..4000 {
            let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
            hnsw_insert(&index, format!("r{i}"), v, &metric);
        }
        let live = LiveIndex::Hnsw(Arc::clone(&index));
        for i in (0..4000).filter(|i| i % 100 != 0) {
            unindex_vector(&live, &format!("r{i}"));
        }
        assert_eq!(index.live_count.load(Relaxed), 40);
        let slots = index.slots().expect("slots");
        let ep = index.entry_point.read().expect("an entry point") as u32;
        let queued = || DELETED_QUEUED.replace(0);
        let filtered_queued = || FILTERED_DELETED_QUEUED.replace(0);
        for ef in [1usize, 10, 64, 100, 400] {
            for _ in 0..5 {
                let q: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                queued();
                let found = {
                    let mut nodes = index.nodes.read();
                    search_layer(&index, slots, &mut nodes, &q, ep, ef, 0, &metric)
                };
                let n = queued();
                assert!(n <= deleted_hops(ef), "ef {ef}: {n} queued");
                if ef > 40 {
                    assert_eq!(n, deleted_hops(ef), "ef {ef}");
                }
                assert!(found.iter().all(|&(_, id)| index.is_live(id as usize)));

                let mut every = |_: &HnswNode| true;
                let k = ef.min(10);
                filtered_queued();
                let _ =
                    knn_hnsw_admitting(&index, &q, k, ef, &metric, &mut every, usize::MAX, None);
                let n = filtered_queued();
                assert!(
                    n <= filtered_deleted_hops(ef),
                    "filtered ef {ef}: {n} queued"
                );
                if ef > 40 {
                    assert_eq!(n, filtered_deleted_hops(ef), "filtered ef {ef}");
                }
            }
        }
    }

    /// A filtered walk over a graph most of whose nodes are deleted runs out
    /// of its allowance of deleted nodes before it holds `k` of the nodes
    /// let in, the others lying past deleted ones: it leaves the query to
    /// the caller, which measures each document let in. Whichever answers,
    /// the result is the exact nearest `k`.
    #[test]
    fn a_filtered_walk_short_of_k_past_its_deleted_allowance_leaves_the_query_to_a_scan() {
        let metric = DistanceMetric::L2;
        let mut scanned = 0;
        for round in 0..4u64 {
            let mut rng = rand::rngs::StdRng::seed_from_u64(300 + round);
            let index = Arc::new(HnswIndex::new(16, 64));
            for i in 0..3000 {
                let v: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                hnsw_insert(&index, format!("r{i}"), v, &metric);
            }
            let live = LiveIndex::Hnsw(Arc::clone(&index));
            for i in (0..3000).filter(|i| i % 250 != 0) {
                unindex_vector(&live, &format!("r{i}"));
            }
            assert_eq!(index.live_count.load(Relaxed), 12);
            for _ in 0..10 {
                let q: Vec<f32> = (0..4).map(|_| rng.r#gen::<f32>()).collect();
                let want = nearest_measured(&index, &q, 10);
                let mut every = |_: &HnswNode| true;
                let got = match knn_hnsw_admitting(
                    &index,
                    &q,
                    10,
                    10,
                    &metric,
                    &mut every,
                    usize::MAX,
                    None,
                ) {
                    Some((hits, cut)) => {
                        assert!(!cut);
                        keys_of(hits)
                    }
                    // What the caller's scan finds: each live node measured.
                    None => {
                        scanned += 1;
                        nearest_measured(&index, &q, 10)
                    }
                };
                assert_eq!(got, want, "round {round}");
            }
        }
        assert!(scanned > 0, "no walk left a query to the scan");
    }
}
