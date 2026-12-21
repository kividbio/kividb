// The values of a GEOSHAPE field (#1096): WKT `POINT` and `POLYGON` (with
// holes), read and checked as Redis 8.10 reads and checks them, kept parsed
// beside the document's postings, and the four predicates a query asks of
// them: `WITHIN`, `CONTAINS`, `INTERSECTS` and `DISJOINT`.
//
// FLAT shapes are in the plane; an edge is a straight line between its
// points. SPHERICAL shapes are on the sphere, `lon lat` in degrees; an edge
// is the shorter great-circle arc between its points. Two spherical shapes
// are compared in the gnomonic projection about a point near both, which
// maps great circles to straight lines: the planar tests are then exact for
// them. That needs both shapes within 89 degrees of that point: so a
// SPHERICAL polygon, stored or queried, must fit within `SPHERE_REACH_DEG`
// (44.5) degrees of the middle of its points, and any two that may meet
// then fit within 89 degrees of a point between them.
//
// Work is bounded: a shape has at most `MAX_POINTS` points, the check of a
// polygon's validity at most `CHECK_STEPS` steps, and a query's shape
// clauses, all of them together, at most `QUERY_STEPS` steps over all the
// documents they measure (see `Budget`), whatever `TIMEOUT` says; a `TIMEOUT`
// stops them sooner. A query has at most `MAX_CLAUSES` shape clauses, and
// what they keep of their answers at most `VERDICT_BYTES`.

use std::sync::Arc;
use std::time::Instant;

/// The most points a shape may have, over all its rings.
pub const MAX_POINTS: usize = 32_768;
/// The most steps a polygon's validity check may take: pairs of segments
/// compared, and segments a hole's point is located by.
const CHECK_STEPS: u64 = 1 << 24;
/// The most steps one query's shape clauses together may take over all the
/// shapes they measure, by default: shapes looked at, segment pairs
/// compared, and segments a point is located by. `search-geoshape-max-steps`
/// sets it ([`MAX_STEPS`]). About a second of one worker in a release
/// build on a 4-CPU Azure D4s_v5, for the costliest shapes measured.
pub const QUERY_STEPS: u64 = 1 << 27;
/// What `search-geoshape-max-steps` holds: a query's steps.
pub static MAX_STEPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(QUERY_STEPS);
/// The least and the most `search-geoshape-max-steps` takes.
pub const MAX_STEPS_RANGE: std::ops::RangeInclusive<u64> = 1..=(1 << 40);
/// The most shape clauses one query may have.
pub const MAX_CLAUSES: usize = 16;
/// The most bytes one query's shape clauses may keep of their answers
/// ([`Verdicts`]) while it runs.
pub const VERDICT_BYTES: usize = 64 << 20;
/// How far from the middle of its points a SPHERICAL polygon may reach.
pub const SPHERE_REACH_DEG: f64 = 44.5;
/// Shapes copied out of the postings in one hold of their lock.
const BATCH: usize = 4096;

/// What a shape clause asks of a document's shape, numbered as `FT.EXPLAIN`
/// numbers them (`GEOSHAPE{2 …}` is `WITHIN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Predicate {
    Contains = 1,
    Within = 2,
    Disjoint = 3,
    Intersects = 4,
}

impl Predicate {
    /// Without an allocation: every bracket clause of a query is asked.
    pub fn parse(word: &str) -> Option<Self> {
        [
            ("CONTAINS", Self::Contains),
            ("WITHIN", Self::Within),
            ("DISJOINT", Self::Disjoint),
            ("INTERSECTS", Self::Intersects),
        ]
        .into_iter()
        .find(|(name, _)| word.eq_ignore_ascii_case(name))
        .map(|(_, predicate)| predicate)
    }

    pub fn code(self) -> u8 {
        self as u8
    }
}

type P = [f64; 2];
type V = [f64; 3];

/// A shape in the plane: as it is for FLAT, projected for SPHERICAL.
#[derive(Debug, Clone)]
pub enum Planar {
    Point(P),
    Polygon {
        /// The outer ring, then the holes; each without its closing point.
        rings: Vec<Vec<P>>,
        /// A point strictly inside the polygon (not in a hole).
        sample: P,
        /// `[min x, min y, max x, max y]` of the outer ring.
        bbox: [f64; 4],
    },
}

/// A shape on the sphere, by unit vectors.
#[derive(Debug, Clone)]
pub enum Spherical {
    Point(V),
    Polygon { rings: Vec<Vec<V>>, sample: V },
}

/// A parsed, valid shape.
#[derive(Debug, Clone)]
pub enum Shape {
    Flat(Planar),
    Sphere {
        shape: Spherical,
        /// The middle of its points, and the angle (radians) from there to
        /// the farthest: the cap the shape lies in.
        centre: V,
        radius: f64,
    },
}

/// A document's shape as its index keeps it: parsed once, when the document
/// is written, with a digest of the value it was read from, by which a
/// query that has measured it recognises the document's value.
#[derive(Debug)]
pub struct Kept {
    pub digest: u128,
    pub shape: Shape,
}

impl Kept {
    /// What it takes on the heap, for the index's memory accounting.
    pub fn bytes(&self) -> usize {
        fn rings<T>(rings: &[Vec<T>], outer: usize) -> usize {
            outer * std::mem::size_of::<Vec<T>>()
                + rings
                    .iter()
                    .map(|r| r.capacity() * std::mem::size_of::<T>())
                    .sum::<usize>()
        }
        // The `Arc`'s two counts, and the shape's rings.
        std::mem::size_of::<Kept>()
            + 16
            + match &self.shape {
                Shape::Flat(Planar::Polygon { rings: r, .. }) => rings(r, r.capacity()),
                Shape::Sphere {
                    shape: Spherical::Polygon { rings: r, .. },
                    ..
                } => rings(r, r.capacity()),
                _ => 0,
            }
    }
}

/// The digest of a value: what a query's verdicts are looked up by. Seeded
/// at random when the process starts; it never leaves the process.
pub fn digest(raw: &[u8]) -> u128 {
    use std::sync::LazyLock;
    static A: LazyLock<ahash::RandomState> = LazyLock::new(ahash::RandomState::new);
    static B: LazyLock<ahash::RandomState> = LazyLock::new(ahash::RandomState::new);
    (u128::from(A.hash_one(raw)) << 64) | u128::from(B.hash_one(raw))
}

/// A value of a field with this coordinate system, kept: `Err` is why it
/// cannot be, as Redis words it after `Error indexing geoshape: `.
pub fn keep(raw: &[u8], flat: bool) -> Result<Arc<Kept>, String> {
    Ok(Arc::new(Kept {
        digest: digest(raw),
        shape: parse(raw, flat)?,
    }))
}

// ── Reading WKT ──────────────────────────────────────────────────────────────

const INVALID_COORDINATES: &str =
    "invalid geometry: Geometry has point(s) with invalid coordinate(s)";
/// A FLAT coordinate is 0 or at least this far from it, and at most
/// `FLAT_LARGEST`. The predicates multiply two differences of coordinates
/// (up to twice the largest) and scale a tolerance by a third; within these
/// bounds every product is far from overflow (about 1e201 at the most) and
/// from underflow (1e-232 at the least, for the least difference two
/// coordinates this size can make), so no decision rests on an infinity, a
/// NaN or a product rounded to zero. SPHERICAL coordinates are angles, read
/// through sines and cosines, and need no bound.
const FLAT_SMALLEST: f64 = 1e-100;
const FLAT_LARGEST: f64 = 1e100;
const FLAT_RANGE: &str =
    "invalid geometry: a FLAT coordinate must be 0 or between 1e-100 and 1e100 in magnitude";

fn flat_in_range(p: P) -> bool {
    p.iter()
        .all(|x| *x == 0.0 || (FLAT_SMALLEST..=FLAT_LARGEST).contains(&x.abs()))
}

const TOO_FEW: &str = "invalid geometry: Geometry has too few points";
const WRONG_ORIENTATION: &str = "invalid geometry: Geometry has wrong orientation";

/// The words of WKT, as Redis's reader splits it: at spaces and tabs, and
/// before and after each `(`, `)` and `,`.
struct Lexer<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<&'a str> {
        let rest = &self.text[self.at..];
        let start = rest.find(|c: char| c != ' ' && c != '\t')?;
        let rest = &rest[start..];
        let len = match rest.as_bytes()[0] {
            b'(' | b')' | b',' => 1,
            _ => rest.find([' ', '\t', '(', ')', ',']).unwrap_or(rest.len()),
        };
        Some(&rest[..len])
    }

    fn next(&mut self) -> Option<&'a str> {
        let word = self.peek()?;
        // `word` is a slice of `text`: it ends where the next one may start.
        let end = word.as_ptr() as usize - self.text.as_ptr() as usize + word.len();
        self.at = end;
        Some(word)
    }
}

/// A shape's WKT, read and checked.
pub fn parse(raw: &[u8], flat: bool) -> Result<Shape, String> {
    let Ok(text) = std::str::from_utf8(raw) else {
        return Err("unknown geometry type".into());
    };
    // Redis tells the two apart by how the value starts, as it is.
    let rings = if text.starts_with("POLYGON") {
        read_polygon(text)?
    } else if text.starts_with("POINT") {
        let point = read_point(text)?;
        if !point[0].is_finite() || !point[1].is_finite() {
            return Err(INVALID_COORDINATES.into());
        }
        if flat && !flat_in_range(point) {
            return Err(FLAT_RANGE.into());
        }
        return Ok(if flat {
            Shape::Flat(Planar::Point(point))
        } else {
            let v = unit(point);
            Shape::Sphere {
                shape: Spherical::Point(v),
                centre: v,
                radius: 0.0,
            }
        });
    } else {
        return Err("unknown geometry type".into());
    };
    if rings
        .iter()
        .flatten()
        .any(|p| !p[0].is_finite() || !p[1].is_finite())
    {
        return Err(INVALID_COORDINATES.into());
    }
    if flat && !rings.iter().flatten().all(|&p| flat_in_range(p)) {
        return Err(FLAT_RANGE.into());
    }
    let mut rings: Vec<Vec<P>> = rings.into_iter().map(dedup_ring).collect();
    if rings.is_empty() || rings.iter().any(|r| r.len() < 3) {
        return Err(TOO_FEW.into());
    }
    if flat {
        let (sample, bbox) = check_polygon(&rings, &|p| p)?;
        for ring in &mut rings {
            ring.shrink_to_fit();
        }
        return Ok(Shape::Flat(Planar::Polygon {
            rings,
            sample,
            bbox,
        }));
    }
    let rings: Vec<Vec<V>> = rings
        .iter()
        .map(|r| r.iter().map(|&p| unit(p)).collect())
        .collect();
    let (centre, radius) = cap(&rings[0], SPHERE_REACH_DEG.to_radians()).ok_or_else(|| {
        format!(
            "invalid geometry: a SPHERICAL polygon must fit within {SPHERE_REACH_DEG} degrees of \
             the middle of its points"
        )
    })?;
    let plane = Gnomonic::at(centre);
    let projected: Vec<Vec<P>> = rings
        .iter()
        .map(|r| r.iter().map(|v| plane.project(v)).collect())
        .collect();
    let (sample, _) = check_polygon(&projected, &|p| lon_lat(plane.unproject(p)))?;
    Ok(Shape::Sphere {
        shape: Spherical::Polygon {
            rings,
            sample: plane.unproject(sample),
        },
        centre,
        radius,
    })
}

fn expect(lexer: &mut Lexer<'_>, what: &str, wkt: &str) -> Result<(), String> {
    match lexer.next() {
        Some(word) if word == what => Ok(()),
        Some(word) => Err(format!("Expected '{what}' at '{word}' in '{wkt}'")),
        None => Err(format!("Expected '{what}' in '{wkt}'")),
    }
}

/// The type's name, and whether it is followed by `EMPTY`.
fn read_type(lexer: &mut Lexer<'_>, name: &str, wkt: &str) -> Result<bool, String> {
    match lexer.next() {
        Some(word) if word.eq_ignore_ascii_case(name) => {}
        _ => return Err(format!("Should start with '{name}'' in ({wkt})")),
    }
    if lexer
        .peek()
        .is_some_and(|w| w.eq_ignore_ascii_case("EMPTY"))
    {
        lexer.next();
        return Ok(true);
    }
    Ok(false)
}

fn read_end(lexer: &mut Lexer<'_>, wkt: &str) -> Result<(), String> {
    match lexer.next() {
        Some(word) => Err(format!("Too many tokens at '{word}' in '{wkt}'")),
        None => Ok(()),
    }
}

/// Up to two numbers; a coordinate not given is 0, as Redis reads it.
fn read_coordinates(lexer: &mut Lexer<'_>, wkt: &str) -> Result<(P, usize), String> {
    let mut point = [0.0; 2];
    let mut read = 0;
    while read < 2 {
        let Some(word) = lexer.peek() else { break };
        if matches!(word, "(" | ")" | ",") {
            break;
        }
        lexer.next();
        point[read] = number(word, wkt)?;
        read += 1;
    }
    Ok((point, read))
}

fn number(word: &str, wkt: &str) -> Result<f64, String> {
    let bad = || {
        format!(
            "bad lexical cast: source type value could not be interpreted as target at '{word}' in '{wkt}'"
        )
    };
    let value: f64 = word.parse().map_err(|_| bad())?;
    // A number too large for a double is no number; `inf` is.
    if value.is_infinite() {
        let bare = word.trim_start_matches(['+', '-']).to_ascii_lowercase();
        if bare != "inf" && bare != "infinity" {
            return Err(bad());
        }
    }
    Ok(value)
}

fn read_point(wkt: &str) -> Result<P, String> {
    let mut lexer = Lexer { text: wkt, at: 0 };
    if read_type(&mut lexer, "POINT", wkt)? {
        // Refused: Redis keeps such a point with coordinates of no use.
        return Err(INVALID_COORDINATES.into());
    }
    expect(&mut lexer, "(", wkt)?;
    let (point, _) = read_coordinates(&mut lexer, wkt)?;
    expect(&mut lexer, ")", wkt)?;
    read_end(&mut lexer, wkt)?;
    Ok(point)
}

fn read_polygon(wkt: &str) -> Result<Vec<Vec<P>>, String> {
    let mut lexer = Lexer { text: wkt, at: 0 };
    let mut rings = Vec::new();
    if read_type(&mut lexer, "POLYGON", wkt)? {
        read_end(&mut lexer, wkt)?;
        return Ok(rings);
    }
    expect(&mut lexer, "(", wkt)?;
    let mut points = 0usize;
    loop {
        expect(&mut lexer, "(", wkt)?;
        let mut ring = Vec::new();
        loop {
            let (point, read) = read_coordinates(&mut lexer, wkt)?;
            points += 1;
            if points > MAX_POINTS {
                return Err(format!("a shape may have at most {MAX_POINTS} points"));
            }
            ring.push(point);
            match lexer.peek() {
                Some(",") => {
                    lexer.next();
                }
                Some(")") => {
                    lexer.next();
                    break;
                }
                None => return Err(format!("Expected ')' in '{wkt}'")),
                // `1 1 0 0` is two points, as Redis reads it.
                Some(_) if read > 0 => {}
                Some(word) => return Err(format!("Expected ')' at '{word}' in '{wkt}'")),
            }
        }
        rings.push(ring);
        match lexer.next() {
            Some(",") => {}
            Some(")") => break,
            Some(word) => return Err(format!("Expected ')' at '{word}' in '{wkt}'")),
            None => return Err(format!("Expected ')' in '{wkt}'")),
        }
    }
    read_end(&mut lexer, wkt)?;
    Ok(rings)
}

/// A ring without repeated points one after the other, nor its closing one.
fn dedup_ring(mut ring: Vec<P>) -> Vec<P> {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

// ── Checking a polygon ───────────────────────────────────────────────────────

/// A number as Redis prints one in an error: six significant digits.
fn shown(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    let digits = 5 - x.abs().log10().floor() as i32;
    let text = format!("{:.*}", digits.clamp(0, 17) as usize, x);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

/// Whether the polygon of `rings` (each at least three points) is one Redis
/// takes: its errors, worded as Redis words them, a point given in the
/// coordinates `at` turns a planar one into. Returns a point strictly inside
/// it and its outer ring's bounding box.
fn check_polygon(rings: &[Vec<P>], at: &dyn Fn(P) -> P) -> Result<(P, [f64; 4]), String> {
    let point = |p: P| {
        let p = at(p);
        format!("({}, {})", shown(p[0]), shown(p[1]))
    };
    // Spikes: a ring that goes back along itself.
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let back = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) < 0.0;
            if side(a, b, c) == 0 && back {
                return Err(format!(
                    "invalid geometry: Geometry has spikes. A spike point was found with apex at {}",
                    point(b)
                ));
            }
        }
    }
    // A ring of no area (a bowtie's two halves cancel out).
    for ring in rings {
        let o = ring[0];
        let (mut area, mut scale) = (0.0f64, 0.0f64);
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let term = (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1]);
            area += term;
            scale += term.abs();
        }
        if area.abs() <= 8.0 * f64::EPSILON * scale {
            return Err(WRONG_ORIENTATION.into());
        }
    }
    // Rings that cross themselves or each other: a sweep over the segments
    // by their least x, each compared with those whose x range meets its.
    let mut segments: Vec<(usize, usize, P, P)> = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for i in 0..ring.len() {
            segments.push((r, i, ring[i], ring[(i + 1) % ring.len()]));
        }
    }
    segments.sort_by(|x, y| x.2[0].min(x.3[0]).total_cmp(&y.2[0].min(y.3[0])));
    let mut steps = 0u64;
    let too_complex =
        || format!("the shape is too complex to check: more than {CHECK_STEPS} steps");
    for (k, &(r1, i1, a, b)) in segments.iter().enumerate() {
        let max_x = a[0].max(b[0]);
        let tol = tolerance(&[a, b]);
        for &(r2, i2, c, d) in &segments[k + 1..] {
            if c[0].min(d[0]) > max_x + tol {
                break;
            }
            steps += 1;
            if steps > CHECK_STEPS {
                return Err(too_complex());
            }
            let relation = segment_relation(a, b, c, d);
            if matches!(relation, Relation::Apart) {
                continue;
            }
            let n = rings[r1].len();
            let adjacent = r1 == r2 && ((i1 + 1) % n == i2 || (i2 + 1) % n == i1);
            let bad = match relation {
                Relation::Apart => false,
                Relation::Overlap => true,
                Relation::Cross(_) => true,
                Relation::Touch => r1 == r2 && !adjacent,
            };
            if bad {
                let at_point = match relation {
                    Relation::Cross(t) => lerp(a, b, t),
                    _ => [c, d, a, b]
                        .into_iter()
                        .find(|&p| on_segment(p, a, b) && on_segment(p, c, d))
                        .unwrap_or(c),
                };
                return Err(format!(
                    "invalid geometry: Geometry has invalid self-intersections. A \
                     self-intersection point was found at {}",
                    point(at_point)
                ));
            }
        }
    }
    // Holes: inside the outer ring, and none inside another. A hole's first
    // point off `ring` says which side of it the hole is on (the rings do
    // not cross: checked above); each point tried costs `ring`'s length.
    // Only holes whose boxes meet are compared, in a sweep by least x.
    let mut off = |hole: &[P], ring: &[P]| -> Result<Option<bool>, String> {
        for &p in hole {
            steps += 2 * ring.len() as u64;
            if steps > CHECK_STEPS {
                return Err(too_complex());
            }
            if !ring_has_on(p, ring) {
                return Ok(Some(crossings(p, ring)));
            }
        }
        Ok(None)
    };
    for hole in &rings[1..] {
        if off(hole, &rings[0])? == Some(false) {
            return Err(
                "invalid geometry: Geometry has interior rings defined outside the outer boundary"
                    .into(),
            );
        }
    }
    let mut holes: Vec<(usize, [f64; 4])> =
        (1..rings.len()).map(|h| (h, bbox_of(&rings[h]))).collect();
    holes.sort_by(|x, y| x.1[0].total_cmp(&y.1[0]));
    for (k, &(h, hb)) in holes.iter().enumerate() {
        for &(g, gb) in &holes[k + 1..] {
            if gb[0] > hb[2] {
                break;
            }
            if !boxes_meet(hb, gb) {
                continue;
            }
            if off(&rings[h], &rings[g])? == Some(true) || off(&rings[g], &rings[h])? == Some(true)
            {
                return Err("invalid geometry: Geometry has nested interior rings".into());
            }
        }
    }
    let bbox = bbox_of(&rings[0]);
    Ok((sample_point(rings), bbox))
}

fn bbox_of(ring: &[P]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in ring {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

/// A point strictly inside a valid polygon: on a line across it at a height
/// no point of it has, the middle of the widest stretch inside.
fn sample_point(rings: &[Vec<P>]) -> P {
    let mut ys: Vec<f64> = rings.iter().flatten().map(|p| p[1]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    let (mut y, mut gap) = (ys[0], -1.0);
    for pair in ys.windows(2) {
        if pair[1] - pair[0] > gap {
            gap = pair[1] - pair[0];
            y = pair[0] + gap / 2.0;
        }
    }
    let mut xs: Vec<f64> = Vec::new();
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if (a[1] > y) != (b[1] > y) {
                xs.push(a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    let mut best = [xs.first().copied().unwrap_or(0.0), y];
    let mut widest = -1.0;
    for pair in xs.as_chunks::<2>().0 {
        if pair[1] - pair[0] > widest {
            widest = pair[1] - pair[0];
            best = [pair[0] + widest / 2.0, y];
        }
    }
    best
}

// ── Planar geometry ──────────────────────────────────────────────────────────
//
// Each test is decided with a tolerance scaled by the size of the
// coordinates involved, as Redis's is: near 1e9, a point a rounding step
// off an edge is on it.

fn tolerance(points: &[P]) -> f64 {
    let m = points
        .iter()
        .flat_map(|p| [p[0].abs(), p[1].abs()])
        .fold(0.0, f64::max);
    4.0 * f64::EPSILON * m
}

/// Which side of the line `a`→`b` the point `p` is on: 1 left, -1 right,
/// 0 on it.
fn side(a: P, b: P, p: P) -> i8 {
    let (u, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let v = u[0] * w[1] - u[1] * w[0];
    let len = u[0].abs().max(u[1].abs()).max(w[0].abs()).max(w[1].abs());
    let tol = tolerance(&[a, b, p]) * len;
    if v > tol {
        1
    } else if v < -tol {
        -1
    } else {
        0
    }
}

fn same_point(a: P, b: P) -> bool {
    let tol = tolerance(&[a, b]);
    (a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol
}

fn in_box(p: P, a: P, b: P) -> bool {
    let tol = tolerance(&[a, b, p]);
    p[0] >= a[0].min(b[0]) - tol
        && p[0] <= a[0].max(b[0]) + tol
        && p[1] >= a[1].min(b[1]) - tol
        && p[1] <= a[1].max(b[1]) + tol
}

fn on_segment(p: P, a: P, b: P) -> bool {
    in_box(p, a, b) && side(a, b, p) == 0
}

fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Where along `a`→`b` (0 at `a`, 1 at `b`) the point nearest `p` is.
fn param(p: P, a: P, b: P) -> f64 {
    let u = [b[0] - a[0], b[1] - a[1]];
    ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]) / (u[0] * u[0] + u[1] * u[1])
}

#[derive(Debug, Clone, Copy)]
enum Relation {
    Apart,
    /// They meet at a point that is an end of one of them.
    Touch,
    /// They cross, at this far along the first.
    Cross(f64),
    /// They share a stretch.
    Overlap,
}

fn segment_relation(a: P, b: P, c: P, d: P) -> Relation {
    let tol = tolerance(&[a, b, c, d]);
    if a[0].max(b[0]) + tol < c[0].min(d[0])
        || c[0].max(d[0]) + tol < a[0].min(b[0])
        || a[1].max(b[1]) + tol < c[1].min(d[1])
        || c[1].max(d[1]) + tol < a[1].min(b[1])
    {
        return Relation::Apart;
    }
    let (s1, s2) = (side(a, b, c), side(a, b, d));
    if s1 == 0 && s2 == 0 {
        let (tc, td) = (param(c, a, b), param(d, a, b));
        let (lo, hi) = (tc.min(td).max(0.0), tc.max(td).min(1.0));
        let len = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
        let slack = if len > 0.0 { tol / len } else { 0.0 };
        return if hi - lo > slack {
            Relation::Overlap
        } else if hi >= lo - slack {
            Relation::Touch
        } else {
            Relation::Apart
        };
    }
    let (s3, s4) = (side(c, d, a), side(c, d, b));
    if s1 * s2 < 0 && s3 * s4 < 0 {
        let (u, w, e) = (
            [b[0] - a[0], b[1] - a[1]],
            [d[0] - c[0], d[1] - c[1]],
            [c[0] - a[0], c[1] - a[1]],
        );
        let t = (e[0] * w[1] - e[1] * w[0]) / (u[0] * w[1] - u[1] * w[0]);
        return Relation::Cross(t.clamp(0.0, 1.0));
    }
    if (s1 == 0 && in_box(c, a, b))
        || (s2 == 0 && in_box(d, a, b))
        || (s3 == 0 && in_box(a, c, d))
        || (s4 == 0 && in_box(b, c, d))
    {
        return Relation::Touch;
    }
    Relation::Apart
}

/// Whether a ray from `p` towards +x crosses `ring` an odd number of times.
fn crossings(p: P, ring: &[P]) -> bool {
    let mut inside = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn ring_has_on(p: P, ring: &[P]) -> bool {
    let n = ring.len();
    (0..n).any(|i| on_segment(p, ring[i], ring[(i + 1) % n]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Inside,
    Boundary,
    Outside,
}

/// Where `p` is with respect to the polygon of `rings`.
fn locate(p: P, rings: &[Vec<P>], budget: &mut Budget) -> Result<Place, String> {
    budget.spend(rings.iter().map(Vec::len).sum())?;
    if rings.iter().any(|r| ring_has_on(p, r)) {
        return Ok(Place::Boundary);
    }
    if !crossings(p, &rings[0]) || rings[1..].iter().any(|h| crossings(p, h)) {
        return Ok(Place::Outside);
    }
    Ok(Place::Inside)
}

fn edges(rings: &[Vec<P>]) -> impl Iterator<Item = (P, P)> + '_ {
    rings
        .iter()
        .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
}

fn segment_count(rings: &[Vec<P>]) -> usize {
    rings.iter().map(Vec::len).sum()
}

/// The midpoints of the stretches `a`→`b` is cut into where the boundary of
/// `rings` meets it, each with `a` and `b`.
fn pieces(a: P, b: P, rings: &[Vec<P>]) -> Vec<P> {
    let mut cuts = vec![0.0, 1.0];
    for (c, d) in edges(rings) {
        match segment_relation(a, b, c, d) {
            Relation::Apart => {}
            Relation::Cross(t) => cuts.push(t),
            Relation::Touch | Relation::Overlap => {
                for p in [c, d] {
                    if on_segment(p, a, b) {
                        cuts.push(param(p, a, b).clamp(0.0, 1.0));
                    }
                }
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup();
    let mut out = vec![a, b];
    for pair in cuts.windows(2) {
        if pair[1] > pair[0] {
            out.push(lerp(a, b, (pair[0] + pair[1]) / 2.0));
        }
    }
    out
}

/// Whether every point of the boundary of `inner` is in `outer` or on its
/// boundary.
fn boundary_covered(
    inner: &[Vec<P>],
    outer: &[Vec<P>],
    budget: &mut Budget,
) -> Result<bool, String> {
    budget.spend(segment_count(inner).saturating_mul(segment_count(outer)))?;
    for (a, b) in edges(inner) {
        for p in pieces(a, b, outer) {
            if locate(p, outer, budget)? == Place::Outside {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether some point of the boundary of `of` is strictly inside `rings`.
fn boundary_enters(of: &[Vec<P>], rings: &[Vec<P>], budget: &mut Budget) -> Result<bool, String> {
    budget.spend(segment_count(of).saturating_mul(segment_count(rings)))?;
    for (a, b) in edges(of) {
        for p in pieces(a, b, rings) {
            if locate(p, rings, budget)? == Place::Inside {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn boxes_meet(a: [f64; 4], b: [f64; 4]) -> bool {
    let tol = tolerance(&[[a[0], a[1]], [a[2], a[3]], [b[0], b[1]], [b[2], b[3]]]);
    a[0] <= b[2] + tol && b[0] <= a[2] + tol && a[1] <= b[3] + tol && b[1] <= a[3] + tol
}

fn box_holds(outer: [f64; 4], inner: [f64; 4]) -> bool {
    let tol = tolerance(&[
        [outer[0], outer[1]],
        [outer[2], outer[3]],
        [inner[0], inner[1]],
        [inner[2], inner[3]],
    ]);
    inner[0] >= outer[0] - tol
        && inner[1] >= outer[1] - tol
        && inner[2] <= outer[2] + tol
        && inner[3] <= outer[3] + tol
}

impl Planar {
    fn bbox(&self) -> [f64; 4] {
        match self {
            Planar::Point(p) => [p[0], p[1], p[0], p[1]],
            Planar::Polygon { bbox, .. } => *bbox,
        }
    }
}

/// Whether `a` is within `b`: no point of `a` outside `b`, and some point of
/// `a`'s interior in `b`'s. As in Redis, a point is within no point.
fn within(a: &Planar, b: &Planar, budget: &mut Budget) -> Result<bool, String> {
    match (a, b) {
        (Planar::Point(_), Planar::Point(_)) | (Planar::Polygon { .. }, Planar::Point(_)) => {
            Ok(false)
        }
        (Planar::Point(p), Planar::Polygon { rings, .. }) => {
            Ok(locate(*p, rings, budget)? == Place::Inside)
        }
        (
            Planar::Polygon {
                rings: inner,
                sample,
                bbox,
            },
            Planar::Polygon {
                rings: outer,
                bbox: outer_box,
                ..
            },
        ) => Ok(box_holds(*outer_box, *bbox)
            && boundary_covered(inner, outer, budget)?
            && !boundary_enters(outer, inner, budget)?
            && locate(*sample, outer, budget)? != Place::Outside),
    }
}

fn intersects(a: &Planar, b: &Planar, budget: &mut Budget) -> Result<bool, String> {
    if !boxes_meet(a.bbox(), b.bbox()) {
        return Ok(false);
    }
    match (a, b) {
        (Planar::Point(p), Planar::Point(q)) => Ok(same_point(*p, *q)),
        (Planar::Point(p), Planar::Polygon { rings, .. })
        | (Planar::Polygon { rings, .. }, Planar::Point(p)) => {
            Ok(locate(*p, rings, budget)? != Place::Outside)
        }
        (Planar::Polygon { rings: r1, .. }, Planar::Polygon { rings: r2, .. }) => {
            budget.spend(segment_count(r1).saturating_mul(segment_count(r2)))?;
            for (a, b) in edges(r1) {
                for (c, d) in edges(r2) {
                    if !matches!(segment_relation(a, b, c, d), Relation::Apart) {
                        return Ok(true);
                    }
                }
            }
            Ok(locate(r1[0][0], r2, budget)? != Place::Outside
                || locate(r2[0][0], r1, budget)? != Place::Outside)
        }
    }
}

fn relate_planar(
    predicate: Predicate,
    doc: &Planar,
    query: &Planar,
    budget: &mut Budget,
) -> Result<bool, String> {
    match predicate {
        Predicate::Within => within(doc, query, budget),
        Predicate::Contains => within(query, doc, budget),
        Predicate::Intersects => intersects(doc, query, budget),
        Predicate::Disjoint => intersects(doc, query, budget).map(|x| !x),
    }
}

// ── The sphere ───────────────────────────────────────────────────────────────

fn unit(p: P) -> V {
    let (lon, lat) = (p[0].to_radians(), p[1].to_radians());
    [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
}

fn lon_lat(v: V) -> P {
    [
        v[1].atan2(v[0]).to_degrees(),
        v[2].atan2((v[0] * v[0] + v[1] * v[1]).sqrt()).to_degrees(),
    ]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: V) -> Option<V> {
    let n = dot(v, v).sqrt();
    (n > 1e-12).then(|| [v[0] / n, v[1] / n, v[2] / n])
}

fn angle(a: V, b: V) -> f64 {
    let c = cross(a, b);
    dot(c, c).sqrt().atan2(dot(a, b))
}

/// The most a shape compared on the sphere may reach from the point it is
/// projected about.
const REACH: f64 = 89.0 * std::f64::consts::PI / 180.0;

/// The middle of `points` and the angle from it to the farthest, if that is
/// within `reach` (radians).
fn cap(points: &[V], reach: f64) -> Option<(V, f64)> {
    let sum = points
        .iter()
        .fold([0.0; 3], |s, v| [s[0] + v[0], s[1] + v[1], s[2] + v[2]]);
    let centre = normalize(sum)?;
    let radius = points.iter().map(|&v| angle(centre, v)).fold(0.0, f64::max);
    (radius <= reach).then_some((centre, radius))
}

/// The gnomonic projection about a point: great circles become lines.
struct Gnomonic {
    centre: V,
    e1: V,
    e2: V,
}

impl Gnomonic {
    fn at(centre: V) -> Self {
        let pole = if centre[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let e1 = normalize(cross(pole, centre)).unwrap_or([1.0, 0.0, 0.0]);
        let e2 = cross(centre, e1);
        Self { centre, e1, e2 }
    }

    fn project(&self, v: &V) -> P {
        let w = dot(*v, self.centre);
        [dot(*v, self.e1) / w, dot(*v, self.e2) / w]
    }

    fn unproject(&self, p: P) -> V {
        let v = [
            self.centre[0] + p[0] * self.e1[0] + p[1] * self.e2[0],
            self.centre[1] + p[0] * self.e1[1] + p[1] * self.e2[1],
            self.centre[2] + p[0] * self.e1[2] + p[1] * self.e2[2],
        ];
        normalize(v).unwrap_or(self.centre)
    }

    fn planar(&self, shape: &Spherical) -> Planar {
        match shape {
            Spherical::Point(v) => Planar::Point(self.project(v)),
            Spherical::Polygon { rings, sample } => {
                let rings: Vec<Vec<P>> = rings
                    .iter()
                    .map(|r| r.iter().map(|v| self.project(v)).collect())
                    .collect();
                let bbox = bbox_of(&rings[0]);
                Planar::Polygon {
                    rings,
                    sample: self.project(sample),
                    bbox,
                }
            }
        }
    }
}

// ── A query's clause ─────────────────────────────────────────────────────────

/// What a query may spend on its shape clauses, one for all of them: its
/// steps ([`Allowance`]), and its `TIMEOUT`, if it has one.
#[derive(Debug)]
pub struct Budget {
    steps: u64,
    left: u64,
    deadline: Option<Instant>,
    calls: u32,
}

pub const TIMED_OUT: &str = "Timeout limit was reached";

/// What one parse of a query may give its shape clauses, together: steps,
/// clauses, and bytes of answers. A command that parses two queries
/// (`FT.HYBRID`) gives each half; one run alone, with every other command
/// waiting for it (in `MULTI`/`EXEC`, or a script run alone), a sixteenth
/// of the steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allowance {
    pub steps: u64,
    pub clauses: usize,
    pub bytes: usize,
}

impl Default for Allowance {
    fn default() -> Self {
        Self {
            steps: MAX_STEPS.load(std::sync::atomic::Ordering::Relaxed),
            clauses: MAX_CLAUSES,
            bytes: VERDICT_BYTES,
        }
    }
}

impl Allowance {
    /// Half of each: for one of two parses of one command.
    pub fn half(self) -> Self {
        Self {
            steps: self.steps / 2,
            clauses: self.clauses.div_ceil(2),
            bytes: self.bytes / 2,
        }
    }
}

impl Budget {
    #[cfg(test)]
    pub fn new(deadline: Option<Instant>) -> Self {
        Self::with_steps(QUERY_STEPS, deadline)
    }

    pub fn with_steps(steps: u64, deadline: Option<Instant>) -> Self {
        Self {
            steps,
            left: steps,
            deadline,
            calls: 0,
        }
    }

    fn spend(&mut self, steps: usize) -> Result<(), String> {
        let steps = steps as u64;
        if steps > self.left {
            return Err(format!(
                "SEARCH_GENERIC Geoshape query needs more than {} steps: use a smaller shape or \
                 narrow the query",
                self.steps
            ));
        }
        self.left -= steps;
        if let Some(deadline) = self.deadline {
            self.calls = self.calls.wrapping_add(1);
            if (self.calls.is_multiple_of(64) || steps > 4096) && Instant::now() >= deadline {
                return Err(TIMED_OUT.into());
            }
        }
        Ok(())
    }
}

/// What the bounding boxes (or caps) alone say of the predicate, if they
/// settle it.
fn settled(predicate: Predicate, doc: &Shape, query: &Shape) -> Option<bool> {
    let meet = match (doc, query) {
        (Shape::Flat(Planar::Point(p)), Shape::Flat(Planar::Point(q))) => {
            let same = same_point(*p, *q);
            return Some(match predicate {
                Predicate::Within | Predicate::Contains => false,
                Predicate::Intersects => same,
                Predicate::Disjoint => !same,
            });
        }
        (Shape::Flat(d), Shape::Flat(q)) => {
            let (db, qb) = (d.bbox(), q.bbox());
            match predicate {
                Predicate::Within if !box_holds(qb, db) => return Some(false),
                Predicate::Contains if !box_holds(db, qb) => return Some(false),
                _ => boxes_meet(db, qb),
            }
        }
        (
            Shape::Sphere {
                centre: c1,
                radius: r1,
                ..
            },
            Shape::Sphere {
                centre: c2,
                radius: r2,
                ..
            },
        ) => angle(*c1, *c2) <= r1 + r2 + 1e-12,
        _ => return Some(false),
    };
    match (predicate, meet) {
        (Predicate::Disjoint, false) => Some(true),
        (_, false) => Some(false),
        _ => None,
    }
}

/// Whether `doc` stands in `predicate` to `query` (`doc WITHIN query`, …).
fn relate(
    predicate: Predicate,
    doc: &Shape,
    query: &Shape,
    budget: &mut Budget,
) -> Result<bool, String> {
    if let Some(answer) = settled(predicate, doc, query) {
        return Ok(answer);
    }
    match (doc, query) {
        (Shape::Flat(d), Shape::Flat(q)) => relate_planar(predicate, d, q, budget),
        (
            Shape::Sphere {
                shape: d,
                centre: c1,
                radius: r1,
            },
            Shape::Sphere {
                shape: q,
                centre: c2,
                radius: r2,
            },
        ) => {
            // Projected about the point between the two middles that is as
            // far from each, with its radius, as from the other: both then
            // lie within (d + r1 + r2) / 2 of it, which caps that meet
            // (d <= r1 + r2) and radii of at most `SPHERE_REACH_DEG` (as
            // `parse` makes every SPHERICAL shape) keep within 89 degrees.
            let reach = |c: V| (angle(c, *c1) + r1).max(angle(c, *c2) + r2);
            let apart = angle(*c1, *c2);
            let centre = if apart < 1e-12 {
                *c1
            } else {
                let t = (((r2 - r1) / apart + 1.0) / 2.0).clamp(0.0, 1.0);
                let (a, b) = (((1.0 - t) * apart).sin(), (t * apart).sin());
                normalize([
                    c1[0] * a + c2[0] * b,
                    c1[1] * a + c2[1] * b,
                    c1[2] * a + c2[2] * b,
                ])
                .unwrap_or(*c1)
            };
            if reach(centre) > REACH {
                // Not met with the limits `parse` keeps on every SPHERICAL
                // shape; were it, the pair could not be decided, and the
                // query says so rather than guess.
                return Err(
                    "SEARCH_VALUE_BAD Error querying geoshape index: two SPHERICAL shapes too \
                     far apart to compare"
                        .into(),
                );
            }
            let plane = Gnomonic::at(centre);
            if let (Spherical::Point(p), Spherical::Point(q)) = (d, q) {
                let same = angle(*p, *q) <= 1e-12;
                return Ok(match predicate {
                    Predicate::Within | Predicate::Contains => false,
                    Predicate::Intersects => same,
                    Predicate::Disjoint => !same,
                });
            }
            relate_planar(predicate, &plane.planar(d), &plane.planar(q), budget)
        }
        _ => Ok(false),
    }
}

/// What a shape clause found: the ids of the documents whose kept shapes
/// stand in the predicate to the query's shape, as the index held them when
/// the clause was read, and the digests of their values, sorted. A bit and
/// 16 bytes a match.
///
/// A document is matched by the clause if its value is one of these (see
/// `filter::eval`), or by its id if the shape its id holds now is of one of
/// these values (`postings::Postings::shape_matching`). A value written
/// after the clause was read matches only if it is the same value as one
/// that does: the clause answers for the index as it was when the query
/// began.
#[derive(Debug, Default)]
pub struct Verdicts {
    ids: super::postings::Bits,
    digests: Vec<u128>,
}

impl Verdicts {
    /// Whether a document whose field holds `raw` matches.
    #[inline]
    pub fn admits(&self, raw: &[u8]) -> bool {
        !self.digests.is_empty() && self.holds(digest(raw))
    }

    /// Whether a value of this digest matches.
    #[inline]
    pub fn holds(&self, digest: u128) -> bool {
        self.digests.binary_search(&digest).is_ok()
    }

    /// The ids of the documents matched.
    pub fn ids(&self) -> &super::postings::Bits {
        &self.ids
    }

    fn bytes(&self) -> usize {
        self.ids.bytes() + self.digests.capacity() * std::mem::size_of::<u128>()
    }
}

/// The answer when a query's shape clauses would keep more than the
/// `bytes` of answers its allowance gives them.
pub fn too_many(bytes: usize) -> String {
    format!(
        "SEARCH_GENERIC Geoshape query matches more documents than its {bytes} bytes of answers \
         hold: narrow the query"
    )
}

/// The documents of `def` whose shape in `field` stands in `predicate` to
/// `query`, measured within `budget` (the query's, for all its shape
/// clauses), keeping at most `room` bytes of answers (taken off `room`).
///
/// Locks: the caller may hold the index map's read lock. This takes the
/// postings' read lock only to copy out the next [`BATCH`] ids' shapes (an
/// `Arc` each), and lets go of it before any of them is looked at: every
/// test, the bounding box's too, runs with no lock of the index held, and
/// is counted against `budget` and its deadline. No shard lock is taken
/// here, and none is held: a walk that holds a shard and waits for the
/// postings' write lock, a write (which never waits for the postings: it
/// queues), and this clause cannot wait on one another.
pub fn resolve(
    def: &super::IndexDef,
    field: &str,
    predicate: Predicate,
    query: &Shape,
    budget: &mut Budget,
    room: &mut usize,
    limit: usize,
) -> Result<Verdicts, String> {
    let mut out = Verdicts::default();
    let mut start = 0usize;
    loop {
        let batch: Vec<(u32, Arc<Kept>)> = {
            let postings = def.postings.read();
            let Some(shapes) = postings.shapes(field) else {
                break;
            };
            if start >= shapes.len() {
                break;
            }
            let end = (start + BATCH).min(shapes.len());
            shapes[start..end]
                .iter()
                .enumerate()
                .filter_map(|(i, kept)| Some(((start + i) as u32, Arc::clone(kept.as_ref()?))))
                .collect()
        };
        start += BATCH;
        budget.spend(batch.len().max(1))?;
        for (id, kept) in batch {
            let hit = match settled(predicate, &kept.shape, query) {
                Some(answer) => answer,
                None => relate(predicate, &kept.shape, query, budget)?,
            };
            if hit {
                out.ids.set(id);
                out.digests.push(kept.digest);
            }
        }
        if out.ids.bytes() + out.digests.len() * std::mem::size_of::<u128>() > *room {
            return Err(too_many(limit));
        }
    }
    out.digests.sort_unstable();
    out.digests.dedup();
    out.digests.shrink_to_fit();
    *room = room.saturating_sub(out.bytes());
    Ok(out)
}

/// A shape clause's verdicts measured without an index: for tests.
#[cfg(test)]
fn answer(predicate: Predicate, doc: &str, query: &str, flat: bool) -> bool {
    let doc = parse(doc.as_bytes(), flat).unwrap_or_else(|e| panic!("{doc}: {e}"));
    let query = parse(query.as_bytes(), flat).unwrap_or_else(|e| panic!("{query}: {e}"));
    relate(predicate, &doc, &query, &mut Budget::new(None)).unwrap()
}

// ── JSON ─────────────────────────────────────────────────────────────────────

/// What a JSON document's GEOSHAPE field is projected to: the string its path
/// selects; or, for a value that keeps the document out of the index, a NUL
/// and then why, as Redis 8.10 words it. `null` is no value.
pub(crate) fn json_bytes(
    values: &[std::borrow::Cow<'_, crate::json_tree::Value>],
) -> Option<Arc<[u8]>> {
    use crate::json_tree::Value;
    let refused = |why: &str| {
        let mut bytes = vec![0u8];
        bytes.extend_from_slice(why.as_bytes());
        Some(Arc::from(bytes))
    };
    match values {
        [] => None,
        [one] => match one.as_ref() {
            Value::Null => None,
            Value::String(s) => Some(Arc::from(s.as_bytes())),
            Value::Number(_) => refused(
                "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Numeric type can represent only \
                 NUMERIC field",
            ),
            Value::Bool(_) => refused(
                "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Boolean type can be represent only \
                 TAG field",
            ),
            Value::Array(_) => refused(
                "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Array type cannot represent GEOMETRY \
                 field",
            ),
            _ => refused("SEARCH_GENERIC Object type is not supported"),
        },
        _ => refused("SEARCH_GENERIC Unsupported field type"),
    }
}

/// Why a JSON projection ([`json_bytes`]) keeps its document out, if it does.
pub(crate) fn json_refusal(raw: &[u8]) -> Option<String> {
    raw.strip_prefix(&[0u8])
        .map(|why| String::from_utf8_lossy(why).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(wkt: &str) -> String {
        parse(wkt.as_bytes(), true)
            .err()
            .unwrap_or_else(|| panic!("{wkt} was taken"))
    }

    /// Each as Redis 8.10.3 answered it (`Error indexing geoshape: …`).
    #[test]
    fn values_are_read_and_refused_as_redis_reads_them() {
        for ok in [
            "POINT(5 5)",
            "POINT (3 3)",
            "POINT( 3 3 )",
            "POINT(3  3)",
            "POINT(3\t3)",
            "POINT(+3 -3)",
            "POINT(.5 5.)",
            "POINT(1)",
            "POINT()",
            "POINT(1e100 1)",
            "POINT(1e9 1e9)",
            "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))",
            "POLYGON((0 0, 0 10, 10 10, 10 0, 0 0))",
            "POLYGON((0 0, 10 0, 10 10, 0 10))",
            "POLYGON ((0 0, 1 0, 1 1, 0 0))",
            "POLYGON((0 0, 1 0, 1 1, 0 1, 0 0, 0 0))",
            "POLYGON((0 0, 1 0, 1 0, 1 1, 0 0))",
            "POLYGON((0 0, 1 0, 1 1 0 0))",
            "POLYGON((0 0, 1 0, 1 1, 0 1, 0 0)) ",
            "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 4 2, 4 4, 2 4, 2 2))",
            "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (0 0, 4 1, 1 4, 0 0))",
        ] {
            assert!(
                parse(ok.as_bytes(), true).is_ok(),
                "{ok}: {:?}",
                parse(ok.as_bytes(), true).err()
            );
        }
        let unknown = "unknown geometry type";
        for wkt in [
            "LINESTRING(0 0, 1 1)",
            "MULTIPOINT((1 1), (2 2))",
            "not wkt",
            "point(3 3)",
            "",
            "  POINT(3 3)",
            "Polygon((0 0, 1 0, 1 1, 0 0))",
            "GEOMETRYCOLLECTION(POINT(1 1))",
        ] {
            assert_eq!(err(wkt), unknown, "{wkt}");
        }
        assert_eq!(err("POINT(3 3 3)"), "Expected ')' at '3' in 'POINT(3 3 3)'");
        assert_eq!(err("POINT(1,2)"), "Expected ')' at ',' in 'POINT(1,2)'");
        assert_eq!(
            err("POINT(3 3) junk"),
            "Too many tokens at 'junk' in 'POINT(3 3) junk'"
        );
        assert_eq!(
            err("POINT(3 3)\n"),
            "Too many tokens at '\n' in 'POINT(3 3)\n'"
        );
        assert_eq!(err("POINT 3 3"), "Expected '(' at '3' in 'POINT 3 3'");
        assert_eq!(err("POINT"), "Expected '(' in 'POINT'");
        assert_eq!(err("POINT(3 3"), "Expected ')' in 'POINT(3 3'");
        assert_eq!(
            err("POINTX(1 1)"),
            "Should start with 'POINT'' in (POINTX(1 1))"
        );
        assert_eq!(
            err("POINT(1e400 1)"),
            "bad lexical cast: source type value could not be interpreted as target at '1e400' in 'POINT(1e400 1)'"
        );
        assert_eq!(
            err("POINT(0x10 1)"),
            "bad lexical cast: source type value could not be interpreted as target at '0x10' in 'POINT(0x10 1)'"
        );
        assert_eq!(
            err("POLYGON((0 0, 1 0, 1 1, 0 0)"),
            "Expected ')' in 'POLYGON((0 0, 1 0, 1 1, 0 0)'"
        );
        assert_eq!(
            err("POLYGON(0 0, 1 0, 1 1, 0 0)"),
            "Expected '(' at '0' in 'POLYGON(0 0, 1 0, 1 1, 0 0)'"
        );
        assert_eq!(err("POINT(1 nan)"), INVALID_COORDINATES);
        assert_eq!(err("POINT(inf 1)"), INVALID_COORDINATES);
        assert_eq!(err("POINT EMPTY"), INVALID_COORDINATES);
        assert_eq!(err("POLYGON EMPTY"), TOO_FEW);
        assert_eq!(err("POLYGON((0 0, 1 0, 0 0))"), TOO_FEW);
        assert_eq!(err("POLYGON((0 0, 1 0))"), TOO_FEW);
        assert_eq!(
            err("POLYGON((0 0, 10 10, 10 0, 0 10, 0 0))"),
            WRONG_ORIENTATION
        );
        assert_eq!(
            err("POLYGON((0 0, 2 0, 1 0, 1 1, 0 0))"),
            "invalid geometry: Geometry has spikes. A spike point was found with apex at (2, 0)"
        );
        assert_eq!(
            err("POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (20 20, 30 20, 30 30, 20 30, 20 20))"),
            "invalid geometry: Geometry has interior rings defined outside the outer boundary"
        );
        assert_eq!(
            err(
                "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 4 2, 4 4, 2 4, 2 2), (3 3, 3.5 3, 3.5 3.5, 3 3))"
            ),
            "invalid geometry: Geometry has nested interior rings"
        );
        assert!(
            err("POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (0 0, 4 0, 4 4, 0 4, 0 0))")
                .starts_with("invalid geometry: Geometry has invalid self-intersections")
        );
        assert!(
            err("POLYGON((0 0, 10 0, 10 5, 5 -5, 0 0))")
                .starts_with("invalid geometry: Geometry has invalid self-intersections")
        );
    }

    #[test]
    fn a_shape_has_at_most_max_points() {
        let ring = |n: usize| {
            let points: Vec<String> = (0..n)
                .map(|i| {
                    let a = i as f64 / n as f64 * std::f64::consts::TAU;
                    format!("{} {}", a.cos(), a.sin())
                })
                .collect();
            format!("POLYGON(({}))", points.join(", "))
        };
        assert!(parse(ring(MAX_POINTS - 1).as_bytes(), true).is_ok());
        assert_eq!(
            err(&ring(MAX_POINTS + 1)),
            format!("a shape may have at most {MAX_POINTS} points")
        );
    }

    const SQUARE: &str = "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))";
    const HOLED: &str = "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (4 4, 6 4, 6 6, 4 6, 4 4))";

    /// The documents of Redis 8.10.3's answers, FLAT, and what it answered
    /// for each predicate and query.
    #[test]
    fn predicates_answer_as_redis_answers() {
        let docs = [
            ("inner_touch", "POLYGON((0 0, 5 0, 5 5, 0 5, 0 0))"),
            ("outer_touch", "POLYGON((10 0, 20 0, 20 10, 10 10, 10 0))"),
            (
                "corner_touch",
                "POLYGON((10 10, 20 10, 20 20, 10 20, 10 10))",
            ),
            ("pt_in", "POINT(5 5)"),
            ("pt_edge", "POINT(10 5)"),
            ("pt_vertex", "POINT(0 0)"),
            ("pt_out", "POINT(11 5)"),
            ("big", "POLYGON((-1 -1, 11 -1, 11 11, -1 11, -1 -1))"),
            ("same", SQUARE),
            ("same_cw", "POLYGON((0 0, 0 10, 10 10, 10 0, 0 0))"),
        ];
        let found = |p: Predicate, q: &str| -> Vec<&str> {
            let mut out: Vec<&str> = docs
                .iter()
                .filter(|(_, wkt)| answer(p, wkt, q, true))
                .map(|(name, _)| *name)
                .collect();
            out.sort();
            out
        };
        use Predicate::*;
        assert_eq!(
            found(Within, SQUARE),
            ["inner_touch", "pt_in", "same", "same_cw"]
        );
        for q in ["POINT(5 5)", "POINT(10 5)", "POINT(0 0)", HOLED] {
            assert!(found(Within, q).is_empty(), "{q}");
        }
        assert_eq!(found(Contains, SQUARE), ["big", "same", "same_cw"]);
        assert_eq!(found(Contains, "POINT(5 5)"), ["big", "same", "same_cw"]);
        assert_eq!(found(Contains, "POINT(10 5)"), ["big"]);
        assert_eq!(found(Contains, "POINT(0 0)"), ["big"]);
        assert_eq!(found(Contains, HOLED), ["big", "same", "same_cw"]);
        assert_eq!(
            found(Intersects, SQUARE),
            [
                "big",
                "corner_touch",
                "inner_touch",
                "outer_touch",
                "pt_edge",
                "pt_in",
                "pt_vertex",
                "same",
                "same_cw"
            ]
        );
        assert_eq!(
            found(Intersects, "POINT(5 5)"),
            ["big", "inner_touch", "pt_in", "same", "same_cw"]
        );
        assert_eq!(
            found(Intersects, "POINT(10 5)"),
            ["big", "outer_touch", "pt_edge", "same", "same_cw"]
        );
        assert_eq!(
            found(Intersects, "POINT(0 0)"),
            ["big", "inner_touch", "pt_vertex", "same", "same_cw"]
        );
        assert_eq!(
            found(Intersects, HOLED),
            [
                "big",
                "corner_touch",
                "inner_touch",
                "outer_touch",
                "pt_edge",
                "pt_vertex",
                "same",
                "same_cw"
            ]
        );
        assert_eq!(found(Disjoint, SQUARE), ["pt_out"]);
        assert_eq!(found(Disjoint, HOLED), ["pt_in", "pt_out"]);
        assert_eq!(
            found(Disjoint, "POINT(5 5)"),
            [
                "corner_touch",
                "outer_touch",
                "pt_edge",
                "pt_out",
                "pt_vertex"
            ]
        );
    }

    /// A polygon's hole is no part of it: the square of the hole is not
    /// contained by the holed polygon, as in Redis.
    #[test]
    fn a_hole_is_outside() {
        let holed = "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 4 2, 4 4, 2 4, 2 2))";
        let hole = "POLYGON((2 2, 4 2, 4 4, 2 4, 2 2))";
        assert!(!answer(Predicate::Contains, holed, hole, true));
        assert!(answer(Predicate::Contains, SQUARE, hole, true));
        assert!(!answer(Predicate::Within, "POINT(3 3)", holed, true));
        assert!(answer(Predicate::Within, "POINT(5 5)", holed, true));
        assert!(answer(Predicate::Intersects, hole, holed, true));
    }

    /// Near 1e9, a point a rounding step inside an edge is on it: not
    /// within, but intersecting, as Redis 8.10.3 answered.
    #[test]
    fn the_tolerance_grows_with_the_coordinates() {
        let square = "POLYGON((1000000000 1000000000, 1000000001 1000000000, 1000000001 1000000001, 1000000000 1000000001, 1000000000 1000000000))";
        let inside = "POINT(1000000000.5 1000000000.5)";
        let edge = "POINT(1000000001 1000000000.5)";
        let ulp = "POINT(1000000000.0000001 1000000000.5)";
        assert!(answer(Predicate::Within, inside, square, true));
        for p in [edge, ulp] {
            assert!(!answer(Predicate::Within, p, square, true), "{p}");
            assert!(answer(Predicate::Intersects, p, square, true), "{p}");
        }
        // Small coordinates keep a small tolerance.
        assert!(answer(
            Predicate::Within,
            "POINT(0.0000001 0.5)",
            "POLYGON((0 0, 1 0, 1 1, 0 1, 0 0))",
            true
        ));
    }

    /// A FLAT coordinate beyond the bounds is refused, so no decision is made
    /// from an overflowed product; SPHERICAL takes any finite angle.
    #[test]
    fn flat_coordinates_are_bounded() {
        let flat = |w: &str| parse(w.as_bytes(), true);
        for bad in [
            "POINT(1e101 0)",
            "POINT(0 -1e200)",
            "POINT(1e300 1e300)",
            "POINT(1e-101 0)",
            "POINT(0 5e-324)",
            "POLYGON((0 0, 1e200 1e200, 0 1e200, 0 0))",
            "POLYGON((0 0, 1e100 0, 1e100 1e-150, 0 0))",
        ] {
            assert_eq!(flat(bad).err().as_deref(), Some(FLAT_RANGE), "{bad}");
        }
        for good in [
            "POINT(0 0)",
            "POINT(1e100 -1e100)",
            "POINT(-1e-100 0)",
            "POLYGON((0 0, 1e100 0, 1e100 1e100, 0 1e100, 0 0))",
            "POLYGON((0 0, 1e-100 0, 1e-100 1e-100, 0 1e-100, 0 0))",
        ] {
            assert!(flat(good).is_ok(), "{good}");
        }
        // Mixed magnitudes at the bounds stay decided.
        let big = "POLYGON((0 0, 1e100 0, 1e100 1e100, 0 1e100, 0 0))";
        assert!(answer(Predicate::Within, "POINT(5e99 5e99)", big, true));
        assert!(!answer(
            Predicate::Within,
            "POINT(1e-100 -1e-100)",
            big,
            true
        ));
        assert!(answer(
            Predicate::Intersects,
            "POINT(1e-100 1e-100)",
            big,
            true
        ));
        // SPHERICAL has no such bound.
        assert!(parse(b"POLYGON((0 0, 1e200 1e200, 0 1e200, 0 0))", false).is_ok());
        assert!(parse(b"POINT(9e199 1e199)", false).is_ok());
    }

    /// SPHERICAL edges are great-circle arcs: a point north of a long edge
    /// at 60 degrees is inside the polygon on the sphere, outside it in the
    /// plane. Redis 8.10.3 put the edge's top at lon 45 between 67.8 and
    /// 67.85; the great circle's is at 67.79. Points are kept clear of that.
    #[test]
    fn spherical_edges_are_great_circles() {
        // The edge from (0 60) to (60 60) tops out at 63.43 at lon 30.
        let q = "POLYGON((0 0, 60 0, 60 60, 0 60, 0 0))";
        for lat in ["60.5", "62", "63", "63.3"] {
            let p = format!("POINT(30 {lat})");
            assert!(answer(Predicate::Within, &p, q, false), "{p}");
            assert!(!answer(Predicate::Within, &p, q, true), "{p}");
        }
        for lat in ["63.6", "65"] {
            let p = format!("POINT(30 {lat})");
            assert!(!answer(Predicate::Within, &p, q, false), "{p}");
        }
        // Redis's own query, (0 0, 90 0, 90 60, 0 60), reaches 56.8 degrees
        // from its middle: past what a SPHERICAL shape may.
        assert!(
            parse(b"POLYGON((0 0, 90 0, 90 60, 0 60, 0 0))", false)
                .unwrap_err()
                .contains("must fit within 44.5 degrees")
        );
        // Two shapes at the limit whose caps meet are still compared.
        let wide = |lon: f64| {
            format!(
                "POLYGON(({a} -30, {b} -30, {b} 30, {a} 30, {a} -30))",
                a = lon - 30.0,
                b = lon + 30.0
            )
        };
        assert!(answer(
            Predicate::Intersects,
            &wide(0.0),
            &wide(55.0),
            false
        ));
        assert!(answer(Predicate::Disjoint, &wide(0.0), &wide(65.0), false));
        // Across the antimeridian, either way round, as Redis answered.
        for q in [
            "POLYGON((-170 10, 170 10, 170 20, -170 20, -170 10))",
            "POLYGON((170 10, -170 10, -170 20, 170 20, 170 10))",
        ] {
            assert!(answer(Predicate::Within, "POINT(179 15)", q, false));
            assert!(!answer(Predicate::Within, "POINT(0 15)", q, false));
        }
        let paris = "POLYGON((2.3 48.8, 2.4 48.8, 2.4 48.9, 2.3 48.9, 2.3 48.8))";
        assert!(answer(
            Predicate::Within,
            paris,
            "POLYGON((2 48, 3 48, 3 49, 2 49, 2 48))",
            false
        ));
        assert!(answer(
            Predicate::Contains,
            paris,
            "POINT(2.35 48.85)",
            false
        ));
        assert!(answer(
            Predicate::Disjoint,
            "POINT(3.5 48.85)",
            "POLYGON((2 48, 3 48, 3 49, 2 49, 2 48))",
            false
        ));
        // No range check on the coordinates, as in Redis.
        assert!(parse(b"POINT(500 0)", false).is_ok());
        assert!(parse(b"POINT(0 95)", false).is_ok());
        assert_eq!(
            parse(b"POLYGON((0 0, 10 10, 10 0, 0 10, 0 0))", false)
                .err()
                .as_deref(),
            Some(WRONG_ORIENTATION)
        );
    }

    #[test]
    fn the_budget_ends_a_clause() {
        let mut budget = Budget::new(None);
        budget.left = 10;
        let q = parse(SQUARE.as_bytes(), true).unwrap();
        let d = parse(b"POLYGON((1 1, 9 1, 9 9, 1 9, 1 1))", true).unwrap();
        assert!(
            relate(Predicate::Within, &d, &q, &mut budget)
                .unwrap_err()
                .contains("steps")
        );
        let mut budget = Budget::new(Some(Instant::now()));
        let big: Vec<String> = (0..2000)
            .map(|i| {
                let a = i as f64 / 2000.0 * std::f64::consts::TAU;
                format!("{} {}", 5.0 + 4.0 * a.cos(), 5.0 + 4.0 * a.sin())
            })
            .collect();
        let d = parse(format!("POLYGON(({}))", big.join(", ")).as_bytes(), true).unwrap();
        assert_eq!(
            relate(Predicate::Within, &d, &q, &mut budget).unwrap_err(),
            TIMED_OUT
        );
    }

    /// Thousands of small holes, none nested: checked within the cap, each
    /// against the holes whose boxes meet its own only.
    #[test]
    fn many_holes_are_checked_within_the_cap() {
        let mut rings = vec!["(0 0, 1100 0, 1100 1000, 0 1000, 0 0)".to_string()];
        for i in 0..50 {
            for j in 0..60 {
                let (x, y) = (20 * i + 5, 15 * j + 5);
                rings.push(format!(
                    "({x} {y}, {} {y}, {} {}, {x} {}, {x} {y})",
                    x + 2,
                    x + 2,
                    y + 2,
                    y + 2
                ));
            }
        }
        let wkt = format!("POLYGON({})", rings.join(", "));
        let started = Instant::now();
        assert!(parse(wkt.as_bytes(), true).is_ok());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        // One hole inside another, among them, is found.
        rings.push("(6 6, 6.5 6, 6.5 6.5, 6 6)".to_string());
        let nested = format!("POLYGON({})", rings.join(", "));
        assert_eq!(
            err(&nested),
            "invalid geometry: Geometry has nested interior rings"
        );
    }

    /// A query keeps at most so many bytes of answers.
    #[test]
    fn a_clause_keeps_answers_within_its_room() {
        use crate::vector::{FieldOptions, FieldType, IndexOn, IndexSchema, SchemaField};
        let def = IndexSchema {
            name: "idx".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec![],
            fields: vec![SchemaField {
                name: "g".into(),
                field_type: FieldType::GeoShape { flat: true },
                options: FieldOptions::default(),
            }],
            aliases: vec![],
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def();
        {
            let mut p = def.postings.write();
            for i in 0..100 {
                let id = p.write(&format!("d{i}"), &[], true);
                let kept = keep(format!("POINT({i} 0)").as_bytes(), true).unwrap();
                p.set_shape("g", id, Some(kept));
            }
        }
        let query = parse(SQUARE.as_bytes(), true).unwrap();
        let mut room = 1 << 20;
        let found = resolve(
            &def,
            "g",
            Predicate::Intersects,
            &query,
            &mut Budget::new(None),
            &mut room,
            1 << 20,
        )
        .unwrap();
        assert_eq!(found.ids().count(), 11);
        assert!(found.admits(b"POINT(3 0)") && !found.admits(b"POINT(30 0)"));
        assert!(room < 1 << 20);
        let mut room = 64;
        let refused = resolve(
            &def,
            "g",
            Predicate::Disjoint,
            &query,
            &mut Budget::new(None),
            &mut room,
            1 << 20,
        );
        assert!(refused.unwrap_err().contains("narrow the query"));
        // The budget is the query's, over its clauses: spent, it stays spent.
        let mut budget = Budget::with_steps(150, None);
        let mut room = 1 << 20;
        assert!(
            resolve(
                &def,
                "g",
                Predicate::Intersects,
                &query,
                &mut budget,
                &mut room,
                1 << 20,
            )
            .is_ok()
        );
        assert!(
            resolve(
                &def,
                "g",
                Predicate::Intersects,
                &query,
                &mut budget,
                &mut room,
                1 << 20,
            )
            .unwrap_err()
            .contains("steps")
        );
    }

    #[test]
    fn digests_tell_values_apart() {
        assert_eq!(digest(b"POINT(1 1)"), digest(b"POINT(1 1)"));
        assert_ne!(digest(b"POINT(1 1)"), digest(b"POINT(1 2)"));
    }
}
