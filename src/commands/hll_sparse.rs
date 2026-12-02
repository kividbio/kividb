// Sparse HyperLogLog updates, following Valkey's hyperloglog.c (BSD 3-Clause; see NOTICE).

use super::{
    HLL_DENSE_ENCODING, HLL_HEADER_SIZE, HLL_MAGIC, HLL_REGISTERS, HLL_SPARSE_ENCODING,
    HLL_TOTAL_SIZE, get_register, set_register, sparse_walk,
};

const VAL_MAX_VALUE: u8 = 32;
const VAL_MAX_RUN: usize = 4;
const ZERO_MAX_RUN: usize = 64;
const MERGE_WINDOW: usize = 5;

struct Run {
    at: usize,
    len: usize,
    prev: Option<usize>,
    first: usize,
    count: usize,
    value: u8,
}

// (value, registers covered, bytes) of the opcode at `at`; value 0 is a zero run.
fn decode(bytes: &[u8], at: usize) -> Option<(u8, usize, usize)> {
    let opcode = *bytes.get(at)?;
    Some(match opcode & 0xC0 {
        0x00 => (0, (opcode & 0x3F) as usize + 1, 1),
        0x40 => {
            let low = *bytes.get(at + 1)?;
            (0, (((opcode & 0x3F) as usize) << 8 | low as usize) + 1, 2)
        }
        _ => (((opcode >> 2) & 0x1F) + 1, (opcode & 0x03) as usize + 1, 1),
    })
}

fn val_opcode(value: u8, count: usize) -> u8 {
    0x80 | (value - 1) << 2 | (count - 1) as u8
}

fn encode(out: &mut [u8], value: u8, count: usize) -> usize {
    if count == 0 {
        0
    } else if value != 0 {
        out[0] = val_opcode(value, count);
        1
    } else if count <= ZERO_MAX_RUN {
        out[0] = (count - 1) as u8;
        1
    } else {
        out[0] = 0x40 | ((count - 1) >> 8) as u8;
        out[1] = (count - 1) as u8;
        2
    }
}

fn locate(body: &[u8], index: usize) -> Result<Run, ()> {
    let (mut at, mut prev, mut first) = (0, None, 0);
    loop {
        let (value, count, len) = decode(body, at).ok_or(())?;
        if index < first + count {
            return Ok(Run {
                at,
                len,
                prev,
                first,
                count,
                value,
            });
        }
        prev = Some(at);
        at += len;
        first += count;
    }
}

fn merge_values(value: &mut Vec<u8>, mut at: usize) {
    for _ in 0..MERGE_WINDOW {
        let Some((v, count, len)) = decode(value, at) else {
            break;
        };
        if v == 0 {
            at += len;
            continue;
        }
        match decode(value, at + 1) {
            Some((next, next_count, _)) if next == v && count + next_count <= VAL_MAX_RUN => {
                value[at] = val_opcode(v, count + next_count);
                value.remove(at + 1);
            }
            _ => at += 1,
        }
    }
}

// False when the value would outgrow `max_bytes` and has to turn dense instead.
fn split(value: &mut Vec<u8>, run: &Run, index: usize, rank: u8, max_bytes: usize) -> bool {
    let before = index - run.first;
    let after = run.count - before - 1;
    let mut replacement = [0u8; 5];
    let mut len = 0;
    for (v, count) in [(run.value, before), (rank, 1), (run.value, after)] {
        len += encode(&mut replacement[len..], v, count);
    }
    // Redis checks the limit before merging, which decides where values turn dense.
    if len > run.len && value.len() + len - run.len > max_bytes {
        return false;
    }

    let at = HLL_HEADER_SIZE + run.at;
    value.splice(at..at + run.len, replacement[..len].iter().copied());
    merge_values(value, HLL_HEADER_SIZE + run.prev.unwrap_or(0));
    true
}

fn to_dense(value: &[u8]) -> Result<Vec<u8>, ()> {
    let mut dense = vec![0u8; HLL_TOTAL_SIZE];
    dense[..HLL_HEADER_SIZE].copy_from_slice(&value[..HLL_HEADER_SIZE]);
    dense[4] = HLL_DENSE_ENCODING;
    sparse_walk(
        &value[HLL_HEADER_SIZE..],
        false,
        Some(&mut dense[HLL_HEADER_SIZE..]),
    )?;
    Ok(dense)
}

// How many registers hold each value, read from the opcodes of a validated body.
pub(super) fn histogram(body: &[u8]) -> [u32; 64] {
    let mut histogram = [0u32; 64];
    let mut at = 0;
    while let Some((value, count, len)) = decode(body, at) {
        histogram[value as usize] += count as u32;
        at += len;
    }
    histogram
}

pub(super) fn empty() -> Vec<u8> {
    let mut value = vec![0u8; HLL_HEADER_SIZE + 2];
    value[..4].copy_from_slice(HLL_MAGIC);
    value[4] = HLL_SPARSE_ENCODING;
    encode(&mut value[HLL_HEADER_SIZE..], 0, HLL_REGISTERS);
    value
}

// Raises registers in order, as Redis does; callers validate the whole value first.
pub(super) fn update(
    value: &[u8],
    updates: impl IntoIterator<Item = (usize, u8)>,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, ()> {
    if value.len() < HLL_HEADER_SIZE {
        return Err(());
    }
    let mut updates = updates.into_iter();
    // Each update grows the value by three bytes at most.
    let room = (updates.size_hint().0.saturating_mul(3)).min(max_bytes.saturating_sub(value.len()));
    let mut updated: Option<Vec<u8>> = None;
    let mut promoted_at = None;
    for (index, rank) in updates.by_ref() {
        let current = updated.as_deref().unwrap_or(value);
        let run = locate(&current[HLL_HEADER_SIZE..], index)?;
        if run.value >= rank {
            continue;
        }
        let updated = updated.get_or_insert_with(|| {
            let mut copy = Vec::with_capacity(value.len() + room);
            copy.extend_from_slice(value);
            copy
        });
        if rank > VAL_MAX_VALUE || !split(updated, &run, index, rank, max_bytes) {
            promoted_at = Some((index, rank));
            break;
        }
    }
    let Some(mut updated) = updated else {
        return Ok(None);
    };

    if let Some(first) = promoted_at {
        updated = to_dense(&updated)?;
        let registers = &mut updated[HLL_HEADER_SIZE..];
        for (index, rank) in std::iter::once(first).chain(updates) {
            if rank > get_register(registers, index) {
                set_register(registers, index, rank);
            }
        }
    }

    // Adjacent zero runs at this size would be read back as the legacy dense format.
    if updated[4] == HLL_SPARSE_ENCODING
        && updated.len() == HLL_TOTAL_SIZE
        && sparse_walk(&updated[HLL_HEADER_SIZE..], true, None).is_err()
    {
        updated = to_dense(&updated)?;
    }
    updated[15] |= 0x80;
    Ok(Some(updated))
}

#[cfg(test)]
mod tests {
    use super::super::{
        HLL_DENSE_SIZE, HllFormat, classify_hll, redis_hll_hash, redis_position, sparse_to_dense,
    };
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    enum Set {
        Unchanged,
        Updated,
        Promote,
    }

    fn set(value: &mut Vec<u8>, index: usize, rank: u8, max_bytes: usize) -> Set {
        let run = locate(&value[HLL_HEADER_SIZE..], index).unwrap();
        if run.value >= rank {
            Set::Unchanged
        } else if split(value, &run, index, rank, max_bytes) {
            Set::Updated
        } else {
            Set::Promote
        }
    }

    fn next(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    fn sparse_value(runs: &[(u8, usize)]) -> Vec<u8> {
        let mut value = empty();
        value.truncate(HLL_HEADER_SIZE);
        for &(v, count) in runs {
            let mut op = [0u8; 2];
            let len = encode(&mut op, v, count);
            value.extend_from_slice(&op[..len]);
        }
        value
    }

    fn registers(value: &[u8]) -> Vec<u8> {
        match value[4] {
            HLL_DENSE_ENCODING => value[HLL_HEADER_SIZE..].to_vec(),
            _ => sparse_to_dense(&value[HLL_HEADER_SIZE..]).unwrap(),
        }
    }

    fn assert_histogram_matches_registers(value: &[u8]) {
        let registers = registers(value);
        let mut expected = [0u32; 64];
        for i in 0..HLL_REGISTERS {
            expected[get_register(&registers, i) as usize] += 1;
        }
        assert_eq!(histogram(&value[HLL_HEADER_SIZE..]), expected);
    }

    fn model(value: &[u8], updates: &[(usize, u8)]) -> Vec<u8> {
        let mut expected = registers(value);
        for &(index, rank) in updates {
            if rank > get_register(&expected, index) {
                set_register(&mut expected, index, rank);
            }
        }
        expected
    }

    #[test]
    fn a_new_value_is_the_one_redis_creates() {
        assert_eq!(
            empty(),
            b"HYLL\x01\0\0\0\0\0\0\0\0\0\0\0\x7f\xff",
            "HYLL, sparse, a valid zero cache, XZERO 16384"
        );
        assert_eq!(classify_hll(&empty()), Ok(HllFormat::Sparse));
    }

    #[test]
    fn a_zero_run_splits_into_zero_or_xzero_parts_by_length() {
        let mut value = empty();
        assert_eq!(set(&mut value, 64, 3, 3000), Set::Updated);
        assert_eq!(value, sparse_value(&[(0, 64), (3, 1), (0, 16319)]));
        assert_eq!(&value[HLL_HEADER_SIZE..][..2], &[0x3f, 0x88]);

        let mut value = empty();
        assert_eq!(set(&mut value, 65, 1, 3000), Set::Updated);
        assert_eq!(value, sparse_value(&[(0, 65), (1, 1), (0, 16318)]));
        assert_eq!(&value[HLL_HEADER_SIZE..][..2], &[0x40, 0x40]);
    }

    #[test]
    fn a_value_run_splits_around_the_raised_register() {
        let mut value = sparse_value(&[(2, 4), (0, 16380)]);
        assert_eq!(set(&mut value, 1, 3, 3000), Set::Updated);
        assert_eq!(value, sparse_value(&[(2, 1), (3, 1), (2, 2), (0, 16380)]));

        assert_eq!(set(&mut value, 0, 2, 3000), Set::Unchanged);
        assert_eq!(set(&mut value, 1, 3, 3000), Set::Unchanged);
        assert_eq!(set(&mut value, 4, 1, 3000), Set::Updated);
        assert_eq!(
            value,
            sparse_value(&[(2, 1), (3, 1), (2, 2), (1, 1), (0, 16379)])
        );
    }

    #[test]
    fn a_split_xzero_of_one_register_shrinks() {
        let mut value = empty();
        value.truncate(HLL_HEADER_SIZE);
        value.extend_from_slice(&[0x40, 0x00, 0x7f, 0xfe]);
        assert_eq!(set(&mut value, 0, 5, 3000), Set::Updated);
        assert_eq!(value, sparse_value(&[(5, 1), (0, 16383)]));
    }

    #[test]
    fn the_limit_is_checked_before_merging() {
        let original = sparse_value(&[(3, 1), (2, 2), (0, 16381)]);
        let limit = original.len();

        let mut value = original.clone();
        assert_eq!(set(&mut value, 1, 3, limit), Set::Promote);
        assert_eq!(value, original);

        assert_eq!(set(&mut value, 1, 3, limit + 1), Set::Updated);
        assert_eq!(value, sparse_value(&[(3, 2), (2, 1), (0, 16381)]));
        assert_eq!(value.len(), limit);
    }

    #[test]
    fn merging_stops_after_five_opcodes() {
        let mut runs = vec![(0, 7)];
        runs.extend([(1, 1); 10]);
        runs.push((0, 16384 - 17));
        let mut value = sparse_value(&runs);

        assert_eq!(set(&mut value, 7, 2, 3000), Set::Updated);
        let mut expected = vec![(0, 7), (2, 1), (1, 4)];
        expected.extend([(1, 1); 5]);
        expected.push((0, 16384 - 17));
        assert_eq!(value, sparse_value(&expected));

        let tail = [(3, 1), (4, 1), (5, 1), (1, 1), (1, 1), (0, 16384 - 13)];
        let mut value = sparse_value(&[&[(0, 7), (1, 1)], &tail[..]].concat());
        assert_eq!(set(&mut value, 7, 2, 3000), Set::Updated);
        assert_eq!(
            value,
            sparse_value(&[&[(0, 7), (2, 1)], &tail[..]].concat())
        );
    }

    #[test]
    fn a_batch_that_promotes_finishes_dense_and_keeps_the_header() {
        let mut value = empty();
        value[5..16].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0x0b]);
        let updates = [(9, 1), (100, 33), (200, 4), (9, 2), (16383, 51)];

        let updated = update(&value, updates, 3000).unwrap().unwrap();
        assert_eq!(updated.len(), HLL_TOTAL_SIZE);
        assert_eq!(&updated[..5], b"HYLL\0");
        assert_eq!(&updated[5..15], &value[5..15]);
        assert_eq!(updated[15], 0x8b);
        assert_eq!(registers(&updated), model(&value, &updates));
    }

    #[test]
    fn rank_32_stays_sparse_and_33_promotes() {
        let value = update(&empty(), [(0, 32)], 3000).unwrap().unwrap();
        assert_eq!(value[4], HLL_SPARSE_ENCODING);
        let value = update(&value, [(1, 33)], 3000).unwrap().unwrap();
        assert_eq!(value[4], HLL_DENSE_ENCODING);
        assert_eq!(get_register(&value[HLL_HEADER_SIZE..], 0), 32);
        assert_eq!(get_register(&value[HLL_HEADER_SIZE..], 1), 33);
    }

    #[test]
    fn nothing_raised_leaves_the_value_alone() {
        let value = update(&empty(), [(5, 3), (6, 1)], 3000).unwrap().unwrap();
        assert_eq!(update(&value, [(5, 2), (6, 1), (5, 3)], 3000), Ok(None));
        assert_eq!(update(&value, [], 3000), Ok(None));
    }

    #[test]
    fn the_cache_is_invalidated_and_its_bytes_kept() {
        let mut value = empty();
        value[8..16].copy_from_slice(&7u64.to_le_bytes());
        let updated = update(&value, [(0, 1)], 3000).unwrap().unwrap();
        assert_eq!(&updated[8..15], &value[8..15]);
        assert_eq!(updated[15], 0x80);
    }

    #[test]
    fn a_value_longer_than_the_limit_grows_only_by_turning_dense() {
        let mut runs = Vec::new();
        for i in 0..2000 {
            runs.push((1 + (i % 2) as u8, 1));
        }
        runs.push((0, 16384 - 2000));
        let value = sparse_value(&runs);
        assert!(value.len() > 1000);

        let same_size = update(&value, [(0, 5)], 1000).unwrap().unwrap();
        assert_eq!(same_size[4], HLL_SPARSE_ENCODING);
        assert_eq!(same_size.len(), value.len());

        let grown = update(&value, [(5000, 1)], 1000).unwrap().unwrap();
        assert_eq!(grown[4], HLL_DENSE_ENCODING);
        assert_eq!(registers(&grown), model(&value, &[(5000, 1)]));
    }

    #[test]
    fn adjacent_zero_runs_at_the_legacy_size_are_written_dense() {
        let mut runs = vec![(0, 1), (0, 3)];
        for i in 0..12282 {
            runs.push((1 + (i % 2) as u8, 1));
        }
        runs.push((0, 16384 - 4 - 12282));
        let value = sparse_value(&runs);
        assert_eq!(value.len(), HLL_TOTAL_SIZE - 2);
        assert_eq!(classify_hll(&value), Ok(HllFormat::Sparse));

        let updated = update(&value, [(2, 1)], 16000).unwrap().unwrap();
        assert_eq!(updated[4], HLL_DENSE_ENCODING);
        assert_eq!(registers(&updated), model(&value, &[(2, 1)]));
        assert_eq!(classify_hll(&updated), Ok(HllFormat::Dense));
    }

    #[test]
    fn a_redis_sparse_value_of_the_legacy_size_stays_sparse() {
        let value = include_bytes!("../../tests/fixtures/redis-8.0-hll-sparse-12304.bin");
        let body = &value[HLL_HEADER_SIZE..];
        let (v, _, _) = decode(body, 0).unwrap();
        let target = (0, v + 1);

        let updated = update(value, [target], 16000).unwrap().unwrap();
        assert_eq!(classify_hll(&updated), Ok(HllFormat::Sparse));
        assert_eq!(registers(&updated), model(value, &[target]));
    }

    #[test]
    fn truncated_values_are_refused_and_garbage_does_not_panic() {
        let truncated = sparse_value(&[(0, 100)]);
        let mut half_xzero = truncated.clone();
        half_xzero.push(0x7f);
        let short_header = b"HYLL\x01".to_vec();
        for value in [truncated, half_xzero, short_header] {
            assert_eq!(update(&value, [(16383, 1)], 3000), Err(()));
        }

        let seed = &mut 0x1120u64;
        for _ in 0..2000 {
            let mut value = empty();
            value.truncate(HLL_HEADER_SIZE);
            let len = next(seed) % 64;
            value.extend((0..len).map(|_| next(seed) as u8));
            let index = (next(seed) % HLL_REGISTERS as u64) as usize;
            let rank = (next(seed) % 40 + 1) as u8;
            let _ = update(&value, [(index, rank)], (next(seed) % 200) as usize);
        }
    }

    #[test]
    fn edited_values_never_panic_and_accepted_ones_update_correctly() {
        let seed = &mut 0xed17_1120u64;
        let mut base = empty();
        for _ in 0..300 {
            let index = (next(seed) % HLL_REGISTERS as u64) as usize;
            let rank = (next(seed) % 5 + 1) as u8;
            if let Some(updated) = update(&base, [(index, rank)], 3000).unwrap() {
                base = updated;
            }
        }
        assert_eq!(base[4], HLL_SPARSE_ENCODING);

        let mut accepted = 0;
        for _ in 0..6000 {
            let mut value = base.clone();
            for _ in 0..1 + next(seed) % 4 {
                let at =
                    HLL_HEADER_SIZE + (next(seed) as usize) % (value.len() - HLL_HEADER_SIZE + 1);
                match next(seed) % 4 {
                    0 if at < value.len() => value[at] ^= 1 << (next(seed) % 8),
                    1 => value.insert(at, next(seed) as u8),
                    2 if at < value.len() => drop(value.remove(at)),
                    _ => value.truncate(at),
                }
            }
            let updates: Vec<(usize, u8)> = (0..1 + next(seed) % 8)
                .map(|_| {
                    let index = (next(seed) % HLL_REGISTERS as u64) as usize;
                    (index, (next(seed) % 40 + 1) as u8)
                })
                .collect();
            let original = value.clone();
            let result = update(
                &value,
                updates.iter().copied(),
                (next(seed) % 4000) as usize,
            );
            assert_eq!(value, original);
            if classify_hll(&value) == Ok(HllFormat::Sparse) {
                let updated = result.unwrap().unwrap_or(value.clone());
                assert_eq!(registers(&updated), model(&value, &updates));
                accepted += 1;
            }
        }
        assert!(accepted > 100, "{accepted}");
    }

    #[test]
    fn random_batches_match_the_register_model() {
        let seed = &mut 0x5eed_1120u64;
        for round in 0..300 {
            let limit = [0, 30, 100, 300, 3000][round % 5];
            let mut value = empty();
            for _ in 0..20 {
                let batch: Vec<(usize, u8)> = (0..1 + next(seed) % 40)
                    .map(|_| {
                        let index = (next(seed) % 600) as usize;
                        let rank = if next(seed).is_multiple_of(500) {
                            33 + (next(seed) % 19) as u8
                        } else {
                            (next(seed) % 6 + 1) as u8
                        };
                        (index, rank)
                    })
                    .collect();
                let expected = model(&value, &batch);
                let Some(updated) = update(&value, batch.iter().copied(), limit).unwrap() else {
                    assert_eq!(registers(&value), expected);
                    continue;
                };
                assert_eq!(registers(&updated), expected);
                if updated[4] == HLL_SPARSE_ENCODING {
                    assert!(updated.len() <= limit.max(value.len()));
                    assert!(sparse_walk(&updated[HLL_HEADER_SIZE..], true, None).is_ok());
                    assert_histogram_matches_registers(&updated);
                }
                if updated[4] == HLL_DENSE_ENCODING {
                    break;
                }
                value = updated;
            }
        }
    }

    fn fnv(state: u64, bytes: &[u8]) -> u64 {
        bytes.iter().fold(state, |hash, &byte| {
            (hash ^ byte as u64).wrapping_mul(0x100000001b3)
        })
    }

    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn positions(elements: &[Vec<u8>]) -> Vec<(usize, u8)> {
        elements
            .iter()
            .map(|element| redis_position(redis_hll_hash(element)))
            .collect()
    }

    const REDIS: &str = include_str!("../../tests/fixtures/redis_8_10_3_hll_sparse.tsv");

    #[test]
    fn pfadd_streams_write_what_redis_writes() {
        let (mut streams, mut legacy_size) = (0, 0);
        for line in REDIS.lines().filter(|line| line.starts_with("stream\t")) {
            let fields: Vec<&str> = line.split('\t').collect();
            let [_, limit, batch, commands, promoted, checkpoints] = fields[..] else {
                panic!("{line}");
            };
            let (limit, batch): (usize, usize) = (limit.parse().unwrap(), batch.parse().unwrap());
            let commands: usize = commands.parse().unwrap();
            let checkpoints: Vec<&str> = checkpoints.split(',').collect();

            let mut value: Option<Vec<u8>> = None;
            let mut state = 0xcbf29ce484222325u64;
            let mut promoted_at = 0;
            for command in 1..=commands {
                let elements: Vec<Vec<u8>> = ((command - 1) * batch..command * batch)
                    .map(|n| format!("hll:{n}").into_bytes())
                    .collect();
                let current = value.clone().unwrap_or_else(empty);
                let reply = match update(&current, positions(&elements), limit).unwrap() {
                    Some(updated) => {
                        value = Some(updated);
                        1u8
                    }
                    None => 0,
                };
                let bytes = value.as_ref().unwrap();
                if promoted_at == 0 && bytes[4] == HLL_DENSE_ENCODING {
                    promoted_at = command;
                }
                if bytes.len() == HLL_TOTAL_SIZE && bytes[4] == HLL_SPARSE_ENCODING {
                    assert_eq!(classify_hll(bytes), Ok(HllFormat::Sparse));
                    legacy_size += 1;
                }
                state = fnv(state, &[reply]);
                state = fnv(state, &(bytes.len() as u32).to_le_bytes());
                state = fnv(state, bytes);
                if command % 64 == 0 || command == commands {
                    if bytes[4] == HLL_SPARSE_ENCODING {
                        assert_histogram_matches_registers(bytes);
                    }
                    let want = checkpoints[(command - 1) / 64];
                    assert_eq!(
                        format!("{state:016x}"),
                        want,
                        "T={limit} B={batch}: bytes differ within commands {}..={command}",
                        (command - 1) / 64 * 64 + 1
                    );
                }
            }
            assert_eq!(promoted_at.to_string(), promoted, "T={limit} B={batch}");
            streams += 1;
        }
        assert!(streams >= 18, "{streams} streams");
        assert!(legacy_size > 0, "no sparse value of the legacy size");
    }

    #[test]
    fn crafted_values_update_as_redis_updates_them() {
        let mut cases = 0;
        for line in REDIS.lines().filter(|line| line.starts_with("case\t")) {
            let fields: Vec<&str> = line.split('\t').collect();
            let [_, name, limit, value, elements, reply, result] = fields[..] else {
                panic!("{line}");
            };
            let value = unhex(value);
            let elements: Vec<Vec<u8>> = elements.split(',').map(unhex).collect();
            let limit: usize = limit.parse().unwrap();

            let updated = update(&value, positions(&elements), limit).unwrap();
            assert_eq!(updated.is_some(), reply == "1", "{name}");
            let updated = updated.unwrap_or(value);
            match result.strip_prefix("dense:") {
                Some(hash) => {
                    assert_eq!(updated.len(), HLL_HEADER_SIZE + HLL_DENSE_SIZE, "{name}");
                    let state = fnv(0xcbf29ce484222325, &updated);
                    assert_eq!(format!("{state:016x}"), hash, "{name}");
                }
                None => assert_eq!(updated, unhex(result), "{name}"),
            }
            cases += 1;
        }
        assert!(cases >= 8, "{cases} cases");
    }
}
