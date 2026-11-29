//! WKT geometry parsing and spatial predicates for `GEOSHAPE` fields.
//!
//! Supports `POINT`, `LINESTRING`, `POLYGON`, `MULTIPOINT`, `MULTILINESTRING`,
//! and `MULTIPOLYGON` in Well-Known Text (WKT), evaluated in either `SPHERICAL`
//! (lon/lat) or `FLAT` (planar) coordinate systems.

use std::sync::Arc;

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
        if cs == CoordinateSystem::Flat {
            return Ok(());
        }
        let check = |c: &Coord| -> Result<(), String> {
            if !(-180.0..=180.0).contains(&c.x) || !(-90.0..=90.0).contains(&c.y) {
                return Err(format!(
                    "SEARCH_GEO_COORDINATES_INVALID Invalid spherical coordinates: {}, {}",
                    c.x, c.y
                ));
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
}

impl<'a> WktParser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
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
                        return Err("MULTILINESTRING component requires at least 2 points".to_string());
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
                            return Err("MULTIPOLYGON ring must be closed with >= 4 points".to_string());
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
                _ => Err("SEARCH_VALUE_BAD GEOSHAPE fields can only contain strings or nulls".to_string()),
            }),
            Value::Array(Array::Packed(packed)) if packed.is_empty() => Ok(()),
            Value::Number(_) | Value::Array(Array::Packed(_)) => Err(
                "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Numeric type can represent only NUMERIC field"
                    .to_string(),
            ),
            _ => Err("SEARCH_VALUE_BAD GEOSHAPE fields can only contain strings or nulls".to_string()),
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

const EPS: f64 = 1e-12;

fn point_on_segment(p: Coord, a: Coord, b: Coord) -> bool {
    let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    if cross.abs() > EPS * ((b.x - a.x).abs() + (b.y - a.y).abs() + 1.0) {
        return false;
    }
    p.x >= a.x.min(b.x) - EPS
        && p.x <= a.x.max(b.x) + EPS
        && p.y >= a.y.min(b.y) - EPS
        && p.y <= a.y.max(b.y) + EPS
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
    !rings[1..].iter().any(|hole| point_strictly_in_ring(p, hole))
}

fn orient(a: Coord, b: Coord, c: Coord) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// True if segments `(a1, a2)` and `(b1, b2)` properly cross each other (interior intersection).
fn segments_properly_intersect(a1: Coord, a2: Coord, b1: Coord, b2: Coord) -> bool {
    let o1 = orient(a1, a2, b1);
    let o2 = orient(a1, a2, b2);
    let o3 = orient(b1, b2, a1);
    let o4 = orient(b1, b2, a2);
    ((o1 > EPS && o2 < -EPS) || (o1 < -EPS && o2 > EPS))
        && ((o3 > EPS && o4 < -EPS) || (o3 < -EPS && o4 > EPS))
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

fn polygon_within_polygon(inner: &[Vec<Coord>], outer: &[Vec<Coord>]) -> bool {
    let Some(inner_outer) = inner.first() else {
        return false;
    };
    // Every vertex of `inner`'s outer ring must be inside `outer`.
    if !inner_outer.iter().all(|&p| point_in_polygon(p, outer)) {
        return false;
    }
    // No edge of `inner` may properly cross any edge of `outer` (outer or holes).
    for iw in inner_outer.windows(2) {
        for ring in outer {
            for ow in ring.windows(2) {
                if segments_properly_intersect(iw[0], iw[1], ow[0], ow[1]) {
                    return false;
                }
            }
        }
        // Also check midpoint of each edge in case both endpoints lie on boundary
        // while the segment cuts across a concavity or hole.
        let mid = Coord {
            x: (iw[0].x + iw[1].x) * 0.5,
            y: (iw[0].y + iw[1].y) * 0.5,
        };
        if !point_in_polygon(mid, outer) {
            return false;
        }
    }
    // No hole of `outer` may lie strictly inside `inner`.
    for hole in &outer[1..] {
        if hole.iter().any(|&p| {
            point_strictly_in_ring(p, inner_outer)
                && !inner[1..].iter().any(|ih| point_in_ring(p, ih))
        }) {
            return false;
        }
    }
    true
}

fn linestring_within_polygon(pts: &[Coord], poly: &[Vec<Coord>]) -> bool {
    if !pts.iter().all(|&p| point_in_polygon(p, poly)) {
        return false;
    }
    for w in pts.windows(2) {
        for ring in poly {
            for rw in ring.windows(2) {
                if segments_properly_intersect(w[0], w[1], rw[0], rw[1]) {
                    return false;
                }
            }
        }
        let mid = Coord {
            x: (w[0].x + w[1].x) * 0.5,
            y: (w[0].y + w[1].y) * 0.5,
        };
        if !point_in_polygon(mid, poly) {
            return false;
        }
    }
    true
}

/// Returns `true` if `a` is spatially within `b`.
pub fn within(a: &Geometry, b: &Geometry, _cs: CoordinateSystem) -> bool {
    match (a, b) {
        (Geometry::Point(pa), Geometry::Point(pb)) => {
            (pa.x - pb.x).abs() <= EPS && (pa.y - pb.y).abs() <= EPS
        }
        (Geometry::Point(p), Geometry::LineString(line)) => {
            line.windows(2).any(|w| point_on_segment(*p, w[0], w[1]))
        }
        (Geometry::Point(p), Geometry::Polygon(rings)) => point_in_polygon(*p, rings),
        (Geometry::Point(p), Geometry::MultiPoint(pts)) => pts
            .iter()
            .any(|pb| (p.x - pb.x).abs() <= EPS && (p.y - pb.y).abs() <= EPS),
        (Geometry::Point(p), Geometry::MultiPolygon(polys)) => {
            polys.iter().any(|rings| point_in_polygon(*p, rings))
        }
        (Geometry::LineString(pts), Geometry::Polygon(rings)) => {
            linestring_within_polygon(pts, rings)
        }
        (Geometry::LineString(pts), Geometry::MultiPolygon(polys)) => {
            polys.iter().any(|rings| linestring_within_polygon(pts, rings))
        }
        (Geometry::Polygon(pa), Geometry::Polygon(pb)) => polygon_within_polygon(pa, pb),
        (Geometry::Polygon(pa), Geometry::MultiPolygon(polys)) => {
            polys.iter().any(|pb| polygon_within_polygon(pa, pb))
        }
        (Geometry::MultiPoint(pts), other) => pts
            .iter()
            .all(|&p| within(&Geometry::Point(p), other, _cs)),
        (Geometry::MultiLineString(lines), other) => lines
            .iter()
            .all(|l| within(&Geometry::LineString(l.clone()), other, _cs)),
        (Geometry::MultiPolygon(polys), other) => polys
            .iter()
            .all(|p| within(&Geometry::Polygon(p.clone()), other, _cs)),
        _ => false,
    }
}

/// Returns `true` if `a` spatially contains `b`.
pub fn contains(a: &Geometry, b: &Geometry, cs: CoordinateSystem) -> bool {
    within(b, a, cs)
}

/// Returns `true` if `a` and `b` share at least one point.
pub fn intersects(a: &Geometry, b: &Geometry, cs: CoordinateSystem) -> bool {
    match (a, b) {
        (Geometry::Point(p), _) => within(&Geometry::Point(*p), b, cs),
        (_, Geometry::Point(p)) => within(&Geometry::Point(*p), a, cs),
        (Geometry::LineString(la), Geometry::LineString(lb)) => la
            .windows(2)
            .any(|wa| lb.windows(2).any(|wb| segments_intersect(wa[0], wa[1], wb[0], wb[1]))),
        (Geometry::LineString(line), Geometry::Polygon(poly))
        | (Geometry::Polygon(poly), Geometry::LineString(line)) => {
            line.iter().any(|&p| point_in_polygon(p, poly))
                || line.windows(2).any(|w| {
                    poly.iter()
                        .any(|ring| ring.windows(2).any(|rw| segments_intersect(w[0], w[1], rw[0], rw[1])))
                })
        }
        (Geometry::Polygon(pa), Geometry::Polygon(pb)) => {
            pa.first().is_some_and(|r| r.iter().any(|&p| point_in_polygon(p, pb)))
                || pb.first().is_some_and(|r| r.iter().any(|&p| point_in_polygon(p, pa)))
                || pa.iter().any(|ra| {
                    ra.windows(2).any(|wa| {
                        pb.iter().any(|rb| {
                            rb.windows(2).any(|wb| segments_intersect(wa[0], wa[1], wb[0], wb[1]))
                        })
                    })
                })
        }
        (Geometry::MultiPoint(pts), other) | (other, Geometry::MultiPoint(pts)) => {
            pts.iter().any(|&p| intersects(&Geometry::Point(p), other, cs))
        }
        (Geometry::MultiLineString(lines), other) | (other, Geometry::MultiLineString(lines)) => {
            lines
                .iter()
                .any(|l| intersects(&Geometry::LineString(l.clone()), other, cs))
        }
        (Geometry::MultiPolygon(polys), other) | (other, Geometry::MultiPolygon(polys)) => polys
            .iter()
            .any(|p| intersects(&Geometry::Polygon(p.clone()), other, cs)),
    }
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
        let poly = parse_wkt(
            "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 8 2, 8 8, 2 8, 2 2))",
        )
        .unwrap();
        let in_hole = parse_wkt("POINT(5 5)").unwrap();
        let in_shell = parse_wkt("POINT(1 1)").unwrap();

        assert!(!within(&in_hole, &poly, CoordinateSystem::Flat));
        assert!(within(&in_shell, &poly, CoordinateSystem::Flat));
    }

    #[test]
    fn spherical_validation() {
        assert!(parse_wkt_for("POINT(200 10)", CoordinateSystem::Spherical).is_err());
        assert!(parse_wkt_for("POINT(200 10)", CoordinateSystem::Flat).is_ok());
        assert!(parse_wkt_for("POINT(2.35 48.85)", CoordinateSystem::Spherical).is_ok());
    }
}

