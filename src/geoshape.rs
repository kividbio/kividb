//! WKT geometry parsing and spatial predicates for `GEOSHAPE` fields.
//!
//! Supports `POINT`, `LINESTRING`, `POLYGON`, `MULTIPOINT`, `MULTILINESTRING`,
//! and `MULTIPOLYGON` in Well-Known Text (WKT), evaluated in either `SPHERICAL`
//! (planar approximation on lon/lat) or `FLAT` (planar) coordinate systems.

use std::sync::Arc;
use std::time::Instant;

/// Maximum number of vertices allowed in a single WKT geometry (both on write
/// and in a query). Documents exceeding this are refused; queries exceeding it
/// return an error.
pub const MAX_VERTICES: usize = 10_000;

/// Maximum coordinate magnitude for `FLAT` geometries so cross products and
/// segment calculations never overflow `f64`.
pub const MAX_FLAT_COORD: f64 = 1e100;

/// Separator used when projecting a JSON array of WKT strings into bytes,
/// matching `vector::geo::JSON_SEPARATOR`. A leading NUL marks a refusal reason.
const JSON_SEPARATOR: u8 = 0;

/// Coordinate system of a `GEOSHAPE` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoordinateSystem {
    #[default]
    Spherical,
    Flat,
}

impl CoordinateSystem {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "SPHERICAL" => Some(Self::Spherical),
            "FLAT" => Some(Self::Flat),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Spherical => "SPHERICAL",
            Self::Flat => "FLAT",
        }
    }
}

/// A 2D coordinate `(x, y)` — `(lon, lat)` for `SPHERICAL`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coord {
    pub x: f64,
    pub y: f64,
}

/// A parsed WKT geometry.
#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    Point(Coord),
    LineString(Vec<Coord>),
    /// Outer ring followed by zero or more inner (hole) rings.
    Polygon(Vec<Vec<Coord>>),
    MultiPoint(Vec<Coord>),
    MultiLineString(Vec<Vec<Coord>>),
    MultiPolygon(Vec<Vec<Vec<Coord>>>),
}

impl Geometry {
    /// Validate coordinates against the given `CoordinateSystem`.
    pub fn validate(&self, cs: CoordinateSystem) -> Result<(), String> {
        let check = |c: &Coord| -> Result<(), String> {
            match cs {
                CoordinateSystem::Spherical => {
                    if !(-180.0..=180.0).contains(&c.x) || !(-90.0..=90.0).contains(&c.y) {
                        return Err(format!(
                            "SEARCH_GEO_COORDINATES_INVALID Invalid spherical coordinates: {}, {}",
                            c.x, c.y
                        ));
                    }
                }
                CoordinateSystem::Flat => {
                    if c.x.abs() > MAX_FLAT_COORD || c.y.abs() > MAX_FLAT_COORD {
                        return Err(format!(
                            "SEARCH_GEO_COORDINATES_INVALID Flat coordinates exceed ±{MAX_FLAT_COORD}: {}, {}",
                            c.x, c.y
                        ));
                    }
                }
            }
            Ok(())
        };
        match self {
            Geometry::Point(c) => check(c),
            Geometry::LineString(pts) | Geometry::MultiPoint(pts) => pts.iter().try_for_each(check),
            Geometry::Polygon(rings) | Geometry::MultiLineString(rings) => {
                rings.iter().flatten().try_for_each(check)
            }
            Geometry::MultiPolygon(polys) => polys.iter().flatten().flatten().try_for_each(check),
        }
    }

    /// Short WKT representation for `FT.EXPLAIN` and debugging.
    pub fn to_wkt(&self) -> String {
        let fmt_pts = |pts: &[Coord]| -> String {
            pts.iter()
                .map(|c| format!("{} {}", c.x, c.y))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let fmt_rings = |rings: &[Vec<Coord>]| -> String {
            rings
                .iter()
                .map(|r| format!("({})", fmt_pts(r)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Geometry::Point(c) => format!("POINT({} {})", c.x, c.y),
            Geometry::LineString(pts) => format!("LINESTRING({})", fmt_pts(pts)),
            Geometry::Polygon(rings) => format!("POLYGON({})", fmt_rings(rings)),
            Geometry::MultiPoint(pts) => format!("MULTIPOINT({})", fmt_pts(pts)),
            Geometry::MultiLineString(lines) => format!("MULTILINESTRING({})", fmt_rings(lines)),
            Geometry::MultiPolygon(polys) => {
                let inner = polys
                    .iter()
                    .map(|p| format!("({})", fmt_rings(p)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("MULTIPOLYGON({inner})")
            }
        }
    }
}

// ── WKT Parser ────────────────────────────────────────────────────────────────

struct WktParser<'a> {
    src: &'a str,
    pos: usize,
    vertices: usize,
}

impl<'a> WktParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            vertices: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.rest().chars().next() {
            if c.is_ascii_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn eat(&mut self, expected: char) -> bool {
        self.skip_ws();
        if self.rest().starts_with(expected) {
            self.pos += expected.len_utf8();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        if self.eat(expected) {
            Ok(())
        } else {
            Err(format!(
                "Expected '{expected}' in WKT at offset {}",
                self.pos
            ))
        }
    }

    fn parse_word(&mut self) -> Result<String, String> {
        self.skip_ws();
        let start = self.pos;
        while let Some(c) = self.rest().chars().next() {
            if c.is_ascii_alphabetic() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("Expected WKT geometry type at offset {start}"));
        }
        Ok(self.src[start..self.pos].to_ascii_uppercase())
    }

    fn parse_f64(&mut self) -> Result<f64, String> {
        self.skip_ws();
        let start = self.pos;
        while let Some(c) = self.rest().chars().next() {
            if c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E') {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("Expected coordinate number at offset {start}"));
        }
        let val: f64 = self.src[start..self.pos]
            .parse()
            .map_err(|_| format!("Invalid float '{}' in WKT", &self.src[start..self.pos]))?;
        if !val.is_finite() {
            return Err("WKT coordinates must be finite".to_string());
        }
        Ok(val)
    }

    fn parse_coord(&mut self) -> Result<Coord, String> {
        self.vertices += 1;
        if self.vertices > MAX_VERTICES {
            return Err(format!(
                "WKT geometry exceeds maximum vertex limit ({MAX_VERTICES})"
            ));
        }
        let x = self.parse_f64()?;
        let y = self.parse_f64()?;
        Ok(Coord { x, y })
    }

    fn parse_coord_seq(&mut self) -> Result<Vec<Coord>, String> {
        self.expect('(')?;
        let mut pts = Vec::new();
        loop {
            pts.push(self.parse_coord()?);
            if !self.eat(',') {
                break;
            }
        }
        self.expect(')')?;
        if pts.is_empty() {
            return Err("Empty coordinate sequence in WKT".to_string());
        }
        Ok(pts)
    }

    fn parse_rings(&mut self) -> Result<Vec<Vec<Coord>>, String> {
        self.expect('(')?;
        let mut rings = Vec::new();
        loop {
            rings.push(self.parse_coord_seq()?);
            if !self.eat(',') {
                break;
            }
        }
        self.expect(')')?;
        Ok(rings)
    }

    fn parse_geometry(&mut self) -> Result<Geometry, String> {
        let kind = self.parse_word()?;
        match kind.as_str() {
            "POINT" => {
                self.expect('(')?;
                let c = self.parse_coord()?;
                self.expect(')')?;
                Ok(Geometry::Point(c))
            }
            "LINESTRING" => {
                let pts = self.parse_coord_seq()?;
                if pts.len() < 2 {
                    return Err("LINESTRING requires at least 2 points".to_string());
                }
                Ok(Geometry::LineString(pts))
            }
            "POLYGON" => {
                let rings = self.parse_rings()?;
                for ring in &rings {
                    if ring.len() < 4 {
                        return Err("POLYGON ring requires at least 4 points".to_string());
                    }
                    if ring.first() != ring.last() {
                        return Err("POLYGON ring must be closed (first == last point)".to_string());
                    }
                }
                Ok(Geometry::Polygon(rings))
            }
            "MULTIPOINT" => {
                self.expect('(')?;
                let mut pts = Vec::new();
                loop {
                    self.skip_ws();
                    if self.eat('(') {
                        pts.push(self.parse_coord()?);
                        self.expect(')')?;
                    } else {
                        pts.push(self.parse_coord()?);
                    }
                    if !self.eat(',') {
                        break;
                    }
                }
                self.expect(')')?;
                Ok(Geometry::MultiPoint(pts))
            }
            "MULTILINESTRING" => {
                let lines = self.parse_rings()?;
                for line in &lines {
                    if line.len() < 2 {
                        return Err(
                            "MULTILINESTRING component requires at least 2 points".to_string()
                        );
                    }
                }
                Ok(Geometry::MultiLineString(lines))
            }
            "MULTIPOLYGON" => {
                self.expect('(')?;
                let mut polys = Vec::new();
                loop {
                    let rings = self.parse_rings()?;
                    for ring in &rings {
                        if ring.len() < 4 || ring.first() != ring.last() {
                            return Err(
                                "MULTIPOLYGON ring must be closed with >= 4 points".to_string()
                            );
                        }
                    }
                    polys.push(rings);
                    if !self.eat(',') {
                        break;
                    }
                }
                self.expect(')')?;
                Ok(Geometry::MultiPolygon(polys))
            }
            other => Err(format!("Unsupported WKT geometry type `{other}`")),
        }
    }
}

/// Parse a Well-Known Text (WKT) string into a [`Geometry`].
pub fn parse_wkt(input: &str) -> Result<Geometry, String> {
    let mut parser = WktParser::new(input);
    let geom = parser.parse_geometry()?;
    parser.skip_ws();
    if !parser.rest().is_empty() {
        return Err(format!(
            "Trailing characters in WKT at offset {}",
            parser.pos
        ));
    }
    Ok(geom)
}

/// Parse a WKT string and validate it for `cs`.
pub fn parse_wkt_for(input: &str, cs: CoordinateSystem) -> Result<Geometry, String> {
    let geom = parse_wkt(input)?;
    geom.validate(cs)?;
    Ok(geom)
}

// ── JSON projection helpers ───────────────────────────────────────────────────

/// Project a JSON document's `GEOSHAPE` field (a WKT string or array of them).
pub(crate) fn json_bytes(
    values: &[std::borrow::Cow<'_, crate::json_tree::Value>],
    cs: CoordinateSystem,
) -> Option<Arc<[u8]>> {
    use crate::json_tree::{Array, Value};
    let refused = |why: &str| {
        let mut bytes = vec![JSON_SEPARATOR];
        bytes.extend_from_slice(why.as_bytes());
        Some(Arc::from(bytes))
    };
    let mut out: Vec<u8> = Vec::new();
    let take = |s: &str, out: &mut Vec<u8>| -> Result<(), String> {
        parse_wkt_for(s, cs)?;
        if !out.is_empty() {
            out.push(JSON_SEPARATOR);
        }
        out.extend_from_slice(s.as_bytes());
        Ok(())
    };
    for value in values {
        let taken = match value.as_ref() {
            Value::Null => Ok(()),
            Value::String(s) => take(s, &mut out),
            Value::Array(Array::Items(items)) => items.iter().try_for_each(|item| match item {
                Value::Null => Ok(()),
                Value::String(s) => take(s, &mut out),
                _ => Err(
                    "SEARCH_VALUE_BAD GEOSHAPE fields can only contain strings or nulls".to_string(),
                ),
            }),
            Value::Array(Array::Packed(packed)) if packed.is_empty() => Ok(()),
            Value::Number(_) | Value::Array(Array::Packed(_)) => Err(
                "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Numeric type can represent only NUMERIC field"
                    .to_string(),
            ),
            _ => Err(
                "SEARCH_VALUE_BAD GEOSHAPE fields can only contain strings or nulls".to_string(),
            ),
        };
        if let Err(why) = taken {
            return refused(&why);
        }
    }
    (!out.is_empty()).then(|| Arc::from(out))
}

/// Read the geometries of a `GEOSHAPE` field's raw bytes.
pub(crate) fn geometries(
    raw: &[u8],
    json: bool,
    cs: CoordinateSystem,
) -> Result<Vec<Geometry>, String> {
    if !json {
        let s = std::str::from_utf8(raw)
            .map_err(|_| "SEARCH_PARSE_ARGS Invalid geoshape UTF-8".to_string())?;
        return parse_wkt_for(s, cs).map(|g| vec![g]);
    }
    if let Some(why) = raw.strip_prefix(&[JSON_SEPARATOR]) {
        return Err(String::from_utf8_lossy(why).into_owned());
    }
    raw.split(|b| *b == JSON_SEPARATOR)
        .map(|part| {
            let s = std::str::from_utf8(part)
                .map_err(|_| "SEARCH_PARSE_ARGS Invalid geoshape UTF-8".to_string())?;
            parse_wkt_for(s, cs)
        })
        .collect()
}

// ── Spatial Predicates ────────────────────────────────────────────────────────

const REL_EPS: f64 = 1e-9;

/// Error returned when a spatial predicate exceeds the query deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedOut;

struct DeadlineClock {
    deadline: Option<Instant>,
    ticks: u32,
}

impl DeadlineClock {
    fn new(deadline: Option<Instant>) -> Self {
        Self { deadline, ticks: 0 }
    }

    #[inline]
    fn tick(&mut self) -> Result<(), TimedOut> {
        let Some(deadline) = self.deadline else {
            return Ok(());
        };
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks & 0xff == 0 && Instant::now() >= deadline {
            return Err(TimedOut);
        }
        Ok(())
    }
}

#[inline]
fn points_equal(a: Coord, b: Coord) -> bool {
    let scale =
        a.x.abs()
            .max(a.y.abs())
            .max(b.x.abs())
            .max(b.y.abs())
            .max(1e-12);
    let tol = REL_EPS * scale;
    (a.x - b.x).abs() <= tol && (a.y - b.y).abs() <= tol
}

fn point_on_segment(p: Coord, a: Coord, b: Coord) -> bool {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let seg_len = dx.abs() + dy.abs();
    if seg_len == 0.0 {
        return points_equal(p, a);
    }
    let cross = dx * (p.y - a.y) - dy * (p.x - a.x);
    let tol_area = REL_EPS * seg_len * seg_len;
    if cross.abs() > tol_area {
        return false;
    }
    let tol_coord = REL_EPS * seg_len;
    p.x >= a.x.min(b.x) - tol_coord
        && p.x <= a.x.max(b.x) + tol_coord
        && p.y >= a.y.min(b.y) - tol_coord
        && p.y <= a.y.max(b.y) + tol_coord
}

/// Ray-casting point-in-ring test. Returns `true` if `p` is inside or on the boundary of `ring`.
fn point_in_ring(p: Coord, ring: &[Coord]) -> bool {
    if ring.len() < 3 {
        return false;
    }
    for w in ring.windows(2) {
        if point_on_segment(p, w[0], w[1]) {
            return true;
        }
    }
    let mut inside = false;
    for w in ring.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y > p.y) != (b.y > p.y) {
            let x_intersect = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x_intersect {
                inside = !inside;
            }
        }
    }
    inside
}

/// Point strictly inside ring (not on boundary).
fn point_strictly_in_ring(p: Coord, ring: &[Coord]) -> bool {
    for w in ring.windows(2) {
        if point_on_segment(p, w[0], w[1]) {
            return false;
        }
    }
    point_in_ring(p, ring)
}

fn point_in_polygon(p: Coord, rings: &[Vec<Coord>]) -> bool {
    let Some(outer) = rings.first() else {
        return false;
    };
    if !point_in_ring(p, outer) {
        return false;
    }
    // Must not be strictly inside any hole.
    !rings[1..]
        .iter()
        .any(|hole| point_strictly_in_ring(p, hole))
}

fn point_strictly_in_polygon(p: Coord, rings: &[Vec<Coord>]) -> bool {
    let Some(outer) = rings.first() else {
        return false;
    };
    if !point_strictly_in_ring(p, outer) {
        return false;
    }
    !rings[1..].iter().any(|hole| point_in_ring(p, hole))
}

fn orient(a: Coord, b: Coord, c: Coord) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// True if segments `(a1, a2)` and `(b1, b2)` properly cross each other (interior intersection).
fn segments_properly_intersect(a1: Coord, a2: Coord, b1: Coord, b2: Coord) -> bool {
    let sa = (a2.x - a1.x).abs() + (a2.y - a1.y).abs();
    let sb = (b2.x - b1.x).abs() + (b2.y - b1.y).abs();
    let eps = 1e-12 * sa * sb;
    let o1 = orient(a1, a2, b1);
    let o2 = orient(a1, a2, b2);
    let o3 = orient(b1, b2, a1);
    let o4 = orient(b1, b2, a2);
    ((o1 > eps && o2 < -eps) || (o1 < -eps && o2 > eps))
        && ((o3 > eps && o4 < -eps) || (o3 < -eps && o4 > eps))
}

/// True if segments `(a1, a2)` and `(b1, b2)` intersect anywhere (including endpoints).
fn segments_intersect(a1: Coord, a2: Coord, b1: Coord, b2: Coord) -> bool {
    if segments_properly_intersect(a1, a2, b1, b2) {
        return true;
    }
    point_on_segment(b1, a1, a2)
        || point_on_segment(b2, a1, a2)
        || point_on_segment(a1, b1, b2)
        || point_on_segment(a2, b1, b2)
}

/// Collect parameter values `t in [0, 1]` where segment `(a, b)` meets segment `(c, d)`.
fn push_segment_split_params(a: Coord, b: Coord, c: Coord, d: Coord, ts: &mut Vec<f64>) {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let cdx = d.x - c.x;
    let cdy = d.y - c.y;
    let sa = abx.abs() + aby.abs();
    let sb = cdx.abs() + cdy.abs();
    if sa == 0.0 || sb == 0.0 {
        return;
    }
    let denom = abx * cdy - aby * cdx;
    if denom.abs() > 1e-12 * sa * sb {
        let acx = c.x - a.x;
        let acy = c.y - a.y;
        let t = (acx * cdy - acy * cdx) / denom;
        let u = (acx * aby - acy * abx) / denom;
        if (-REL_EPS..=1.0 + REL_EPS).contains(&t) && (-REL_EPS..=1.0 + REL_EPS).contains(&u) {
            ts.push(t.clamp(0.0, 1.0));
        }
    } else {
        // Collinear or parallel: project endpoints of `(c, d)` onto `(a, b)` if on line.
        let len_sq = abx * abx + aby * aby;
        if point_on_segment(c, a, b) {
            let t = ((c.x - a.x) * abx + (c.y - a.y) * aby) / len_sq;
            ts.push(t.clamp(0.0, 1.0));
        }
        if point_on_segment(d, a, b) {
            let t = ((d.x - a.x) * abx + (d.y - a.y) * aby) / len_sq;
            ts.push(t.clamp(0.0, 1.0));
        }
    }
}

/// Check that every sub-segment of `(a, b)` split by `rings` satisfies `pred` at its midpoint.
fn segment_sub_midpoints_satisfy(
    a: Coord,
    b: Coord,
    rings: &[Vec<Coord>],
    clock: &mut DeadlineClock,
    mut pred: impl FnMut(Coord) -> bool,
) -> Result<bool, TimedOut> {
    let mut ts = vec![0.0_f64, 1.0_f64];
    for ring in rings {
        for rw in ring.windows(2) {
            clock.tick()?;
            if segments_properly_intersect(a, b, rw[0], rw[1]) {
                return Ok(false);
            }
            push_segment_split_params(a, b, rw[0], rw[1], &mut ts);
        }
    }
    ts.sort_by(f64::total_cmp);
    for pair in ts.windows(2) {
        if pair[1] - pair[0] > 1e-9 {
            let t_mid = 0.5 * (pair[0] + pair[1]);
            let mid = Coord {
                x: a.x + t_mid * (b.x - a.x),
                y: a.y + t_mid * (b.y - a.y),
            };
            if !pred(mid) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn polygon_within_polygon(
    inner: &[Vec<Coord>],
    outer: &[Vec<Coord>],
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    let Some(inner_outer) = inner.first() else {
        return Ok(false);
    };
    for &p in inner_outer {
        clock.tick()?;
        if !point_in_polygon(p, outer) {
            return Ok(false);
        }
    }
    for iw in inner_outer.windows(2) {
        if !segment_sub_midpoints_satisfy(iw[0], iw[1], outer, clock, |mid| {
            point_in_polygon(mid, outer)
        })? {
            return Ok(false);
        }
    }
    // No hole of `outer` may intrude strictly inside `inner`.
    for hole in &outer[1..] {
        for &p in hole {
            clock.tick()?;
            if point_strictly_in_polygon(p, inner) {
                return Ok(false);
            }
        }
        for hw in hole.windows(2) {
            if !segment_sub_midpoints_satisfy(hw[0], hw[1], inner, clock, |mid| {
                !point_strictly_in_polygon(mid, inner)
            })? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn linestring_within_polygon(
    pts: &[Coord],
    poly: &[Vec<Coord>],
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    for &p in pts {
        clock.tick()?;
        if !point_in_polygon(p, poly) {
            return Ok(false);
        }
    }
    for w in pts.windows(2) {
        if !segment_sub_midpoints_satisfy(w[0], w[1], poly, clock, |mid| {
            point_in_polygon(mid, poly)
        })? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn point_within_geom(p: Coord, b: &Geometry, clock: &mut DeadlineClock) -> Result<bool, TimedOut> {
    clock.tick()?;
    Ok(match b {
        Geometry::Point(pb) => points_equal(p, *pb),
        Geometry::LineString(line) => line.windows(2).any(|w| point_on_segment(p, w[0], w[1])),
        Geometry::Polygon(rings) => point_in_polygon(p, rings),
        Geometry::MultiPoint(pts) => pts.iter().any(|&pb| points_equal(p, pb)),
        Geometry::MultiLineString(lines) => lines
            .iter()
            .any(|line| line.windows(2).any(|w| point_on_segment(p, w[0], w[1]))),
        Geometry::MultiPolygon(polys) => polys.iter().any(|rings| point_in_polygon(p, rings)),
    })
}

fn linestring_within_geom(
    pts: &[Coord],
    b: &Geometry,
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    match b {
        Geometry::Polygon(rings) => linestring_within_polygon(pts, rings, clock),
        Geometry::MultiPolygon(polys) => {
            for rings in polys {
                if linestring_within_polygon(pts, rings, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn polygon_within_geom(
    rings: &[Vec<Coord>],
    b: &Geometry,
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    match b {
        Geometry::Polygon(pb) => polygon_within_polygon(rings, pb, clock),
        Geometry::MultiPolygon(polys) => {
            for pb in polys {
                if polygon_within_polygon(rings, pb, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn within_clock(a: &Geometry, b: &Geometry, clock: &mut DeadlineClock) -> Result<bool, TimedOut> {
    match a {
        Geometry::Point(pa) => point_within_geom(*pa, b, clock),
        Geometry::LineString(pts) => linestring_within_geom(pts, b, clock),
        Geometry::Polygon(pa) => polygon_within_geom(pa, b, clock),
        Geometry::MultiPoint(pts) => {
            for &p in pts {
                if !point_within_geom(p, b, clock)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Geometry::MultiLineString(lines) => {
            for l in lines {
                if !linestring_within_geom(l, b, clock)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Geometry::MultiPolygon(polys) => {
            for p in polys {
                if !polygon_within_geom(p, b, clock)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }
}

fn linestring_intersects_linestring(
    la: &[Coord],
    lb: &[Coord],
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    for wa in la.windows(2) {
        for wb in lb.windows(2) {
            clock.tick()?;
            if segments_intersect(wa[0], wa[1], wb[0], wb[1]) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn linestring_intersects_polygon(
    line: &[Coord],
    poly: &[Vec<Coord>],
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    for &p in line {
        clock.tick()?;
        if point_in_polygon(p, poly) {
            return Ok(true);
        }
    }
    for w in line.windows(2) {
        for ring in poly {
            for rw in ring.windows(2) {
                clock.tick()?;
                if segments_intersect(w[0], w[1], rw[0], rw[1]) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

fn polygon_intersects_polygon(
    pa: &[Vec<Coord>],
    pb: &[Vec<Coord>],
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    if let Some(ra) = pa.first() {
        for &p in ra {
            clock.tick()?;
            if point_in_polygon(p, pb) {
                return Ok(true);
            }
        }
    }
    if let Some(rb) = pb.first() {
        for &p in rb {
            clock.tick()?;
            if point_in_polygon(p, pa) {
                return Ok(true);
            }
        }
    }
    for ra in pa {
        for wa in ra.windows(2) {
            for rb in pb {
                for wb in rb.windows(2) {
                    clock.tick()?;
                    if segments_intersect(wa[0], wa[1], wb[0], wb[1]) {
                        return Ok(true);
                    }
                }
            }
        }
    }
    Ok(false)
}

fn linestring_intersects_geom(
    line: &[Coord],
    b: &Geometry,
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    match b {
        Geometry::Point(p) => {
            clock.tick()?;
            Ok(line.windows(2).any(|w| point_on_segment(*p, w[0], w[1])))
        }
        Geometry::LineString(lb) => linestring_intersects_linestring(line, lb, clock),
        Geometry::Polygon(poly) => linestring_intersects_polygon(line, poly, clock),
        Geometry::MultiPoint(pts) => {
            for &p in pts {
                clock.tick()?;
                if line.windows(2).any(|w| point_on_segment(p, w[0], w[1])) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Geometry::MultiLineString(lines) => {
            for lb in lines {
                if linestring_intersects_linestring(line, lb, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Geometry::MultiPolygon(polys) => {
            for poly in polys {
                if linestring_intersects_polygon(line, poly, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

fn polygon_intersects_geom(
    poly: &[Vec<Coord>],
    b: &Geometry,
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    match b {
        Geometry::Point(p) => {
            clock.tick()?;
            Ok(point_in_polygon(*p, poly))
        }
        Geometry::LineString(line) => linestring_intersects_polygon(line, poly, clock),
        Geometry::Polygon(pb) => polygon_intersects_polygon(poly, pb, clock),
        Geometry::MultiPoint(pts) => {
            for &p in pts {
                clock.tick()?;
                if point_in_polygon(p, poly) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Geometry::MultiLineString(lines) => {
            for line in lines {
                if linestring_intersects_polygon(line, poly, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Geometry::MultiPolygon(polys) => {
            for pb in polys {
                if polygon_intersects_polygon(poly, pb, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

fn intersects_clock(
    a: &Geometry,
    b: &Geometry,
    clock: &mut DeadlineClock,
) -> Result<bool, TimedOut> {
    match a {
        Geometry::Point(p) => point_within_geom(*p, b, clock),
        Geometry::LineString(line) => linestring_intersects_geom(line, b, clock),
        Geometry::Polygon(poly) => polygon_intersects_geom(poly, b, clock),
        Geometry::MultiPoint(pts) => {
            for &p in pts {
                if point_within_geom(p, b, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Geometry::MultiLineString(lines) => {
            for line in lines {
                if linestring_intersects_geom(line, b, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Geometry::MultiPolygon(polys) => {
            for poly in polys {
                if polygon_intersects_geom(poly, b, clock)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// Returns `true` if `a` is spatially within `b`.
#[allow(dead_code)]
pub fn within(a: &Geometry, b: &Geometry, _cs: CoordinateSystem) -> bool {
    let mut clock = DeadlineClock::new(None);
    within_clock(a, b, &mut clock).unwrap_or(false)
}

/// Returns `true` if `a` is spatially within `b`, aborting with `Err(())` if `deadline` passes.
pub fn within_deadline(
    a: &Geometry,
    b: &Geometry,
    _cs: CoordinateSystem,
    deadline: Option<Instant>,
) -> Result<bool, TimedOut> {
    let mut clock = DeadlineClock::new(deadline);
    within_clock(a, b, &mut clock)
}

/// Returns `true` if `a` spatially contains `b`.
#[allow(dead_code)]
pub fn contains(a: &Geometry, b: &Geometry, cs: CoordinateSystem) -> bool {
    within(b, a, cs)
}

/// Returns `true` if `a` spatially contains `b`, aborting with `Err(())` if `deadline` passes.
pub fn contains_deadline(
    a: &Geometry,
    b: &Geometry,
    cs: CoordinateSystem,
    deadline: Option<Instant>,
) -> Result<bool, TimedOut> {
    within_deadline(b, a, cs, deadline)
}

/// Returns `true` if `a` and `b` share at least one point.
#[allow(dead_code)]
pub fn intersects(a: &Geometry, b: &Geometry, _cs: CoordinateSystem) -> bool {
    let mut clock = DeadlineClock::new(None);
    intersects_clock(a, b, &mut clock).unwrap_or(false)
}

/// Returns `true` if `a` and `b` share at least one point, aborting with `Err(())` if `deadline` passes.
pub fn intersects_deadline(
    a: &Geometry,
    b: &Geometry,
    _cs: CoordinateSystem,
    deadline: Option<Instant>,
) -> Result<bool, TimedOut> {
    let mut clock = DeadlineClock::new(deadline);
    intersects_clock(a, b, &mut clock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_predicates() {
        let poly = parse_wkt("POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))").unwrap();
        let inside = parse_wkt("POINT(5 5)").unwrap();
        let outside = parse_wkt("POINT(15 5)").unwrap();
        let on_edge = parse_wkt("POINT(0 5)").unwrap();

        assert!(within(&inside, &poly, CoordinateSystem::Flat));
        assert!(!within(&outside, &poly, CoordinateSystem::Flat));
        assert!(within(&on_edge, &poly, CoordinateSystem::Flat));
        assert!(contains(&poly, &inside, CoordinateSystem::Flat));
        assert!(!contains(&poly, &outside, CoordinateSystem::Flat));
        assert!(intersects(&poly, &inside, CoordinateSystem::Flat));
        assert!(!intersects(&poly, &outside, CoordinateSystem::Flat));
    }

    #[test]
    fn polygon_with_hole() {
        let poly =
            parse_wkt("POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 8 2, 8 8, 2 8, 2 2))").unwrap();
        let in_hole = parse_wkt("POINT(5 5)").unwrap();
        let in_shell = parse_wkt("POINT(1 1)").unwrap();

        assert!(!within(&in_hole, &poly, CoordinateSystem::Flat));
        assert!(within(&in_shell, &poly, CoordinateSystem::Flat));
    }

    #[test]
    fn polygon_covering_half_hole_is_not_within() {
        let outer =
            parse_wkt("POLYGON((0 0, 20 0, 20 20, 0 20, 0 0), (4 5, 5 6, 6 5, 5 4, 4 5))").unwrap();
        let inner = parse_wkt("POLYGON((0.5 5, 19 5, 5 6, 0.5 5))").unwrap();
        assert!(!within(&inner, &outer, CoordinateSystem::Flat));
    }

    #[test]
    fn point_against_multilinestring() {
        let pt = parse_wkt("POINT(1 0)").unwrap();
        let mls = parse_wkt("MULTILINESTRING((0 0, 2 0))").unwrap();
        assert!(within(&pt, &mls, CoordinateSystem::Flat));
        assert!(intersects(&pt, &mls, CoordinateSystem::Flat));
    }

    #[test]
    fn flat_bounds_and_relative_tolerance() {
        assert!(parse_wkt_for("POINT(1e200 0)", CoordinateSystem::Flat).is_err());
        let poly = parse_wkt_for(
            "POLYGON((0 0, 1e12 1e12, 0 1e12, 0 0))",
            CoordinateSystem::Flat,
        )
        .unwrap();
        let outside = parse_wkt_for("POINT(9e11 1e11)", CoordinateSystem::Flat).unwrap();
        assert!(!within(&outside, &poly, CoordinateSystem::Flat));

        // Tiny scale: 1e-12
        let tiny_poly = parse_wkt_for(
            "POLYGON((0 0, 1e-12 0, 1e-12 1e-12, 0 1e-12, 0 0))",
            CoordinateSystem::Flat,
        )
        .unwrap();
        let tiny_out = parse_wkt_for("POINT(2e-12 2e-12)", CoordinateSystem::Flat).unwrap();
        assert!(!within(&tiny_out, &tiny_poly, CoordinateSystem::Flat));
    }

    #[test]
    fn vertex_limit_enforced() {
        let mut wkt = String::from("LINESTRING(");
        for i in 0..=MAX_VERTICES {
            if i > 0 {
                wkt.push(',');
            }
            wkt.push_str(&format!("{i} 0"));
        }
        wkt.push(')');
        assert!(parse_wkt(&wkt).is_err());
    }

    #[test]
    fn spherical_validation() {
        assert!(parse_wkt_for("POINT(200 10)", CoordinateSystem::Spherical).is_err());
        assert!(parse_wkt_for("POINT(200 10)", CoordinateSystem::Flat).is_ok());
        assert!(parse_wkt_for("POINT(2.35 48.85)", CoordinateSystem::Spherical).is_ok());
    }
}
