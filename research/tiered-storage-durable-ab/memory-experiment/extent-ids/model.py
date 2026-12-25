"""A model of 4-byte extent ids: allocation, holds, retirement, generations and recovery.

Ids and generations are a few bits wide here, so exhaustion and wraparound take a handful of
steps. Each flag on Store or Engine breaks one rule, and test_model.py shows what goes wrong.
There is no I/O, timing or KiviDB code: segments are Python lists, and one step runs at a time.
"""
from dataclasses import dataclass


@dataclass
class Record:
    id: int
    gen: int
    key: str
    value: str


@dataclass
class Slot:
    gen: int = 0
    seg: int = 0
    off: int = 0
    holders: int = 0
    state: str = "free"  # free, live, retiring (no holders, still named), exhausted


GARBAGE = Record(0, 0, None, None)


class Store:
    """The disk module: an extent table over append-only segments."""

    def __init__(self, id_bits=3, gen_bits=2, *, wrap_ids=False, ignore_holds=False, wrap_gens=False,
                 early_reuse=False, reclaim_pinned=False, reclaim_named=False, volatile_allocator=False):
        self.id_bits, self.gen_bits = id_bits, gen_bits
        self.capacity = (1 << id_bits) - 1  # id 0 means "no extent"
        self.max_gen = (1 << gen_bits) - 1
        self.flags = dict(wrap_ids=wrap_ids, ignore_holds=ignore_holds, wrap_gens=wrap_gens, early_reuse=early_reuse,
                          reclaim_pinned=reclaim_pinned, reclaim_named=reclaim_named,
                          volatile_allocator=volatile_allocator)
        self.slots = {}
        self.free = []
        self.retiring = set()
        self.next_id = 1
        self.cursor = 0
        self.segments = [[]]
        self.pins = {}
        self.dead = set()
        self.checkpointed = None
        # Survives a crash: the generation high-water, persisted before each record is written.
        self.allocator = {"gens": {}, "next_id": 1}

    def allocate(self):
        while self.free:
            i = self.free.pop()
            slot = self.slots[i]
            if slot.gen < self.max_gen or self.flags["wrap_gens"]:
                slot.gen = (slot.gen + 1) & self.max_gen
                return self.persist(i)
            slot.state = "exhausted"  # its next generation would repeat an old one
        if self.next_id <= self.capacity:
            self.slots[self.next_id] = Slot()
            self.next_id += 1
            return self.persist(self.next_id - 1)
        if self.flags["wrap_ids"]:
            self.cursor = self.cursor % self.capacity + 1
            slot = self.slots[self.cursor]
            slot.gen = (slot.gen + 1) & self.max_gen
            return self.persist(self.cursor)
        return None

    def persist(self, i):
        self.allocator["gens"][i] = self.slots[i].gen
        self.allocator["next_id"] = self.next_id
        return i

    def append(self, key, value):
        """Writes a record and returns its id, or None when every id is taken."""
        i = self.allocate()
        if i is None:
            return None
        slot = self.slots[i]
        self.segments[-1].append(Record(i, slot.gen, key, value))
        slot.seg, slot.off = len(self.segments) - 1, len(self.segments[-1]) - 1
        slot.holders, slot.state = 1, "live"
        return i

    def retain(self, i):
        self.slots[i].holders += 1

    def release(self, i):
        slot = self.slots[i]
        slot.holders = 0 if self.flags["ignore_holds"] else slot.holders - 1
        assert slot.holders >= 0, f"extent {i} released more often than held"
        if slot.holders:
            return
        if self.named(i) and not self.flags["early_reuse"]:
            slot.state = "retiring"
            self.retiring.add(i)
        else:
            self.retire(i)

    def named(self, i):
        return bool(self.checkpointed) and self.checkpointed["named"].get(i) == self.slots[i].gen

    def retire(self, i):
        self.slots[i].state = "free"
        self.retiring.discard(i)
        self.free.append(i)

    def submit(self, i):
        """Sends a read to wherever slot i points now. The segment stays pinned until completion."""
        slot = self.slots[i]
        if slot.state == "lost":
            return i, slot.gen, None, None
        self.pins[slot.seg] = self.pins.get(slot.seg, 0) + 1
        return i, slot.gen, slot.seg, slot.off

    def complete(self, io):
        """The read's record, or None if it is not the one the slot named (checksum and identity check)."""
        i, gen, seg, off = io
        if seg is None:
            return None
        rec = self.segments[seg][off]
        self.pins[seg] -= 1
        self.reclaim()
        return rec if (rec.id, rec.gen) == (i, gen) else None

    def seal(self):
        self.segments.append([])

    def compact(self, seg):
        """Moves a sealed segment's live records to the open one. Ids and generations don't change."""
        assert seg < len(self.segments) - 1, "only sealed segments are compacted"
        for off, rec in enumerate(self.segments[seg]):
            slot = self.slots.get(rec.id)
            if slot and slot.state == "live" and (slot.seg, slot.off) == (seg, off):
                self.segments[-1].append(rec)
                slot.seg, slot.off = len(self.segments) - 1, len(self.segments[-1]) - 1
        self.dead.add(seg)
        self.reclaim()

    def reclaim(self):
        manifest = self.checkpointed["manifest"] if self.checkpointed else set()
        for seg in sorted(self.dead):
            if seg in manifest and not self.flags["reclaim_named"]:
                continue  # a restart from the last checkpoint reads these bytes
            if self.pins.get(seg) and not self.flags["reclaim_pinned"]:
                continue
            self.segments[seg] = [GARBAGE] * len(self.segments[seg])
            self.dead.discard(seg)

    def checkpoint(self, cold):
        """Completes a checkpoint whose snapshot names the ids in cold."""
        self.seal()
        named = {i: self.slots[i].gen for i in cold}
        refs = {i: cold.count(i) for i in named}  # COPY: one record, several keys
        self.checkpointed = {"named": named, "refs": refs, "manifest": {self.slots[i].seg for i in named}}
        for i in list(self.retiring):
            if not self.named(i):
                self.retire(i)
        self.reclaim()

    def recover(self, bind="generation"):
        """A restart: a new extent table from the last checkpoint, its segments and the allocator state."""
        cp = self.checkpointed
        new = Store(self.id_bits, self.gen_bits, **self.flags)
        new.segments = self.segments
        new.checkpointed = cp
        allocator = self.allocator
        if self.flags["volatile_allocator"]:
            allocator = {"gens": dict(cp["named"]), "next_id": max(cp["named"], default=0) + 1}
        new.allocator = {"gens": dict(allocator["gens"]), "next_id": allocator["next_id"]}
        new.next_id = allocator["next_id"]
        for i in range(1, new.next_id):
            new.slots[i] = Slot(gen=allocator["gens"].get(i, 0))
        for i, gen in cp["named"].items():
            if bind == "generation":
                found = [(s, o) for s in sorted(cp["manifest"]) for o, r in enumerate(self.segments[s])
                         if (r.id, r.gen) == (i, gen)]
            else:  # "latest": the last record with this id anywhere, as footers alone would give
                found = [(s, o) for s in range(len(self.segments)) for o, r in enumerate(self.segments[s]) if r.id == i]
            slot = new.slots[i]
            if bind == "generation" and len({(self.segments[s][o].key, self.segments[s][o].value) for s, o in found}) > 1:
                found = []  # two different records claim this id and generation: no safe choice
            if found:
                slot.seg, slot.off = found[-1]
                slot.gen = self.segments[slot.seg][slot.off].gen
            slot.holders, slot.state = cp["refs"][i], "live" if found else "lost"
        for i, slot in new.slots.items():
            if slot.state == "free":
                if slot.gen >= new.max_gen and not self.flags["wrap_gens"]:
                    slot.state = "exhausted"
                else:
                    new.free.append(i)
        return new

    def allocated(self):
        return sum(1 for s in self.slots.values() if s.state in ("live", "retiring", "lost"))


class Engine:
    """The engine side: keys in memory, values in memory or on disk."""

    def __init__(self, store, *, entry_generation=False, release_on_cancel=False):
        self.store = store
        self.entry_generation = entry_generation
        self.release_on_cancel = release_on_cancel
        self.keys = {}
        self.snapshot = {}

    def set(self, key, value):
        self.drop(key)
        self.keys[key] = ("hot", value)

    def delete(self, key):
        self.drop(key)
        self.keys.pop(key, None)

    def drop(self, key):
        entry = self.keys.get(key)
        if entry and entry[0] == "cold":
            self.store.release(entry[1])

    def demote(self, key):
        """Moves a value to disk. False when no id is free: the value stays in memory."""
        entry = self.keys[key]
        if entry[0] != "hot":
            return True
        i = self.store.append(key, entry[1])
        if i is None:
            return False
        self.keys[key] = ("cold", i, self.store.slots[i].gen)
        return True

    def copy(self, src, dst):
        entry = self.keys[src]
        self.drop(dst)
        if entry[0] == "cold":
            self.store.retain(entry[1])
        self.keys[dst] = entry

    def begin_get(self, key):
        """A cold GET that leaves the shard lock holds its entry, and so its id, until it completes."""
        entry = self.keys[key]
        if entry[0] == "hot":
            return {"value": entry[1]}
        self.store.retain(entry[1])
        return {"id": entry[1], "gen": entry[2], "io": None, "cancelled": False}

    def submit(self, op):
        if "id" in op:
            op["io"] = self.store.submit(op["id"])

    def cancel(self, op):
        op["cancelled"] = True
        if self.release_on_cancel:
            self.store.release(op["id"])

    def end_get(self, op):
        """The value read, or None for an error. A cancelled read still waits for its I/O."""
        if "value" in op:
            return op["value"]
        rec = self.store.complete(op["io"])
        self.store.release(op["id"])
        if rec is None or op["cancelled"]:
            return None
        if self.entry_generation and rec.gen != op["gen"]:
            return None
        return rec.value

    def get(self, key):
        op = self.begin_get(key)
        self.submit(op)
        return self.end_get(op)

    def checkpoint(self):
        self.snapshot = dict(self.keys)
        self.store.checkpoint([e[1] for e in self.keys.values() if e[0] == "cold"])

    def restart(self, bind="generation"):
        self.store = self.store.recover(bind)
        self.keys = dict(self.snapshot)
        for key, entry in self.keys.items():
            if entry[0] == "cold":
                self.keys[key] = ("cold", entry[1], self.store.slots[entry[1]].gen)
