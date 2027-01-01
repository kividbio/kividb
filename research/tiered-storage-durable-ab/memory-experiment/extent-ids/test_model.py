"""Tests for model.py: every rule holds in the correct store, and each broken variant fails.

Usage: python3 -I -B test_model.py
"""
import importlib.util
import os
import random
import unittest

spec = importlib.util.spec_from_file_location("model", os.path.join(os.path.dirname(os.path.abspath(__file__)), "model.py"))
model = importlib.util.module_from_spec(spec)
spec.loader.exec_module(model)

SEEDS = 300


def engine(store_flags=None, **engine_flags):
    return model.Engine(model.Store(**(store_flags or {})), **engine_flags)


def cold(e, key, value):
    e.set(key, value)
    assert e.demote(key)


class Exhaustion(unittest.TestCase):
    def test_a_full_table_refuses_demotion_and_keeps_the_value_in_memory(self):
        e = engine()
        for k in range(7):
            cold(e, f"k{k}", f"v{k}")
        e.set("k7", "v7")
        self.assertFalse(e.demote("k7"))
        self.assertEqual(e.keys["k7"], ("hot", "v7"))
        self.assertEqual(e.store.allocated(), 7)
        e.store.seal()
        e.store.compact(0)
        e.checkpoint()
        e.restart()
        self.assertEqual([e.get(f"k{k}") for k in range(8)], [f"v{k}" for k in range(8)])

    def test_deletes_free_ids_once_no_checkpoint_names_them(self):
        e = engine()
        for k in range(7):
            cold(e, f"k{k}", f"v{k}")
        e.checkpoint()
        e.delete("k0")
        e.set("k7", "v7")
        self.assertFalse(e.demote("k7"), "the last checkpoint still names k0's id")
        e.checkpoint()
        self.assertTrue(e.demote("k7"))
        self.assertEqual(e.get("k7"), "v7")

    def test_an_unchecked_counter_wraps_onto_a_live_id(self):
        e = engine({"wrap_ids": True})
        for k in range(8):
            cold(e, f"k{k}", f"v{k}")
        self.assertEqual(e.get("k0"), "v7")

    def test_a_generation_that_would_repeat_retires_its_id(self):
        e = engine({"gen_bits": 1})
        for round_ in range(2):
            for k in range(7):
                cold(e, f"k{k}", f"v{k}")
            for k in range(7):
                e.delete(f"k{k}")
        e.set("x", "y")
        self.assertFalse(e.demote("x"), "every id has used both of its generations")
        self.assertTrue(all(s.state == "exhausted" for s in e.store.slots.values()))


class Holds(unittest.TestCase):
    def read_across_delete_and_reuse(self, **flags):
        e = engine(flags)
        cold(e, "k1", "v1")
        op = e.begin_get("k1")
        e.delete("k1")
        cold(e, "k2", "v2")
        e.submit(op)
        return e, e.end_get(op)

    def test_a_read_in_flight_keeps_its_id(self):
        e, value = self.read_across_delete_and_reuse()
        self.assertEqual(value, "v1")
        self.assertEqual(e.store.allocated(), 1, "k1's id is freed once the read completes")

    def test_freeing_on_delete_returns_another_keys_value(self):
        self.assertEqual(self.read_across_delete_and_reuse(ignore_holds=True)[1], "v2")

    def cancel_then_reuse(self, **engine_flags):
        e = engine(**engine_flags)
        cold(e, "k1", "v1")
        op = e.begin_get("k1")
        e.submit(op)
        e.cancel(op)
        self.assertIsNone(e.end_get(op))
        cold(e, "k2", "v2")
        return e.get("k1")

    def test_a_cancelled_read_releases_once_when_its_io_completes(self):
        self.assertEqual(self.cancel_then_reuse(), "v1")

    def test_releasing_at_cancel_and_completion_frees_a_live_id(self):
        self.assertEqual(self.cancel_then_reuse(release_on_cancel=True), "v2")

    def test_copy_keeps_the_record_until_both_keys_go(self):
        e = engine()
        cold(e, "k1", "v1")
        e.copy("k1", "k2")
        e.delete("k1")
        self.assertEqual(e.get("k2"), "v1")
        e.delete("k2")
        self.assertEqual(e.store.allocated(), 0)

    def test_a_small_generation_in_the_entry_detects_reuse_only_until_it_wraps(self):
        detected = engine({"ignore_holds": True, "gen_bits": 1}, entry_generation=True)
        cold(detected, "k1", "v1")
        op = detected.begin_get("k1")
        detected.delete("k1")
        cold(detected, "k2", "v2")
        detected.submit(op)
        self.assertIsNone(detected.end_get(op), "generation 1 is not generation 0")
        wrapped = engine({"ignore_holds": True, "gen_bits": 1, "wrap_gens": True}, entry_generation=True)
        cold(wrapped, "k1", "v1")
        op = wrapped.begin_get("k1")
        wrapped.delete("k1")
        cold(wrapped, "k2", "v2")
        wrapped.delete("k2")
        cold(wrapped, "k3", "v3")
        wrapped.submit(op)
        self.assertEqual(wrapped.end_get(op), "v3", "the generation came back to 0")


class Compaction(unittest.TestCase):
    def read_across_compaction(self, **flags):
        e = engine(flags)
        cold(e, "k1", "v1")
        e.store.seal()
        op = e.begin_get("k1")
        e.submit(op)
        e.store.compact(0)
        return e, e.end_get(op)

    def test_compaction_keeps_ids_and_waits_for_reads_of_the_old_location(self):
        e, value = self.read_across_compaction()
        self.assertEqual(value, "v1")
        self.assertEqual((e.keys["k1"][1], e.store.slots[1].seg), (1, 1))
        self.assertEqual(e.get("k1"), "v1")

    def test_reclaiming_a_segment_under_a_read_loses_the_read(self):
        self.assertIsNone(self.read_across_compaction(reclaim_pinned=True)[1])


class Recovery(unittest.TestCase):
    def reuse_after_checkpoint(self, flags, bind):
        e = engine(flags)
        cold(e, "k1", "v1")
        e.checkpoint()
        e.delete("k1")
        cold(e, "k2", "v2")
        e.restart(bind)
        return e.get("k1")

    def test_an_id_the_checkpoint_names_is_not_reused_before_the_next_one(self):
        self.assertEqual(self.reuse_after_checkpoint({}, "latest"), "v1")

    def test_binding_by_generation_survives_early_reuse(self):
        self.assertEqual(self.reuse_after_checkpoint({"early_reuse": True}, "generation"), "v1")

    def test_early_reuse_with_ids_alone_restores_another_keys_value(self):
        self.assertEqual(self.reuse_after_checkpoint({"early_reuse": True}, "latest"), "v2")

    def restart_after_compaction(self, **flags):
        e = engine(flags)
        cold(e, "k1", "v1")
        e.checkpoint()
        e.store.compact(0)
        e.restart()
        return e.get("k1")

    def test_a_restart_finds_records_in_the_segments_the_checkpoint_named(self):
        self.assertEqual(self.restart_after_compaction(), "v1")

    def test_reclaiming_those_segments_before_the_next_checkpoint_loses_the_key(self):
        self.assertIsNone(self.restart_after_compaction(reclaim_named=True))

    def wrapped_generation(self, **flags):
        e = engine(dict(gen_bits=1, **flags))
        cold(e, "k1", "v1")
        e.delete("k1")
        cold(e, "k2", "v2")
        e.delete("k2")
        cold(e, "k3", "v3")
        e.checkpoint()
        e.restart()
        return e.get("k3")

    def test_a_retired_generation_keeps_recovery_unambiguous(self):
        self.assertEqual(self.wrapped_generation(), "v3")

    def test_a_wrapped_generation_makes_recovery_ambiguous(self):
        self.assertIsNone(self.wrapped_generation(wrap_gens=True))

    def high_water_after_restart(self, **flags):
        e = engine(flags)
        cold(e, "k1", "v1")
        e.checkpoint()
        cold(e, "k2", "v2")
        e.restart()
        cold(e, "k3", "v3")
        e.checkpoint()
        e.restart()
        return e.get("k3")

    def test_the_generation_high_water_survives_a_restart(self):
        self.assertEqual(self.high_water_after_restart(), "v3")

    def test_forgetting_it_issues_an_id_and_generation_twice(self):
        self.assertIsNone(self.high_water_after_restart(volatile_allocator=True))


def scenario(seed, store_flags=None, engine_flags=None, bind="generation"):
    """Random operations against a dict. Returns the first wrong result, or None."""
    rng = random.Random(seed)
    e = engine(dict(id_bits=3, gen_bits=2, **(store_flags or {})), **(engine_flags or {}))
    ref, snapshot, pending = {}, {}, []
    keys = [f"k{i}" for i in range(10)]
    try:
        return run_steps(rng, e, ref, snapshot, pending, keys, bind)
    except AssertionError as exc:
        return f"assertion: {exc}"


def run_steps(rng, e, ref, snapshot, pending, keys, bind):
    for step in range(400):
        k = rng.choice(keys)
        action = rng.random()
        if action < 0.15:
            v = f"{k}.{step}"
            e.set(k, v)
            ref[k] = v
        elif action < 0.22 and k in ref:
            e.delete(k)
            del ref[k]
        elif action < 0.42 and k in ref:
            e.demote(k)
        elif action < 0.47 and k in ref:
            dst = rng.choice(keys)
            if dst != k:
                e.copy(k, dst)
                ref[dst] = ref[k]
        elif action < 0.62 and k in ref:
            pending.append([e.begin_get(k), k, ref[k], False])
        elif action < 0.70 and pending:
            p = rng.choice(pending)
            if p[0].get("io") is None:
                e.submit(p[0])
        elif action < 0.78 and pending:
            p = rng.choice([p for p in pending if p[0].get("io") is not None or "value" in p[0]] or [None])
            if p:
                pending.remove(p)
                got = e.end_get(p[0])
                if not p[3] and got != p[2]:
                    return f"step {step}: GET {p[1]} returned {got!r}, expected {p[2]!r}"
        elif action < 0.81 and pending:
            p = rng.choice(pending)
            if p[0].get("io") is not None and not p[3] and "id" in p[0]:
                e.cancel(p[0])
                p[3] = True
        elif action < 0.86:
            e.store.seal()
        elif action < 0.92 and len(e.store.segments) > 1:
            e.store.compact(rng.randrange(len(e.store.segments) - 1))
        elif action < 0.97 and not pending:
            e.checkpoint()
            snapshot = dict(ref)
        elif not pending and e.store.checkpointed:
            e.restart(bind)
            ref = dict(snapshot)
            for key, v in ref.items():
                got = e.get(key)
                if got != v:
                    return f"step {step}: after restart {key} is {got!r}, expected {v!r}"
    return None


class Random(unittest.TestCase):
    def test_the_correct_store_never_returns_wrong_data(self):
        for seed in range(SEEDS):
            self.assertIsNone(scenario(seed), f"seed {seed}")

    def test_either_recovery_rule_is_enough(self):
        for store_flags, bind in (({}, "latest"), ({"early_reuse": True}, "generation")):
            for seed in range(SEEDS):
                self.assertIsNone(scenario(seed, store_flags, {}, bind), f"{bind}, seed {seed}")

    def test_every_broken_variant_returns_wrong_data_for_some_seed(self):
        variants = {
            "wrap_ids": ({"wrap_ids": True}, {}, "generation"),
            "ignore_holds": ({"ignore_holds": True}, {}, "generation"),
            "release_on_cancel": ({}, {"release_on_cancel": True}, "generation"),
            "reclaim_pinned": ({"reclaim_pinned": True}, {}, "generation"),
            "reclaim_named": ({"reclaim_named": True}, {}, "generation"),
            "early_reuse with ids alone": ({"early_reuse": True}, {}, "latest"),
        }  # volatile_allocator needs a reuse inside one segment across two restarts: see Recovery.
        for name, (store_flags, engine_flags, bind) in variants.items():
            failures = [s for s in range(SEEDS) if scenario(s, store_flags, engine_flags, bind)]
            self.assertTrue(failures, f"{name} was never caught")


if __name__ == "__main__":
    unittest.main()
