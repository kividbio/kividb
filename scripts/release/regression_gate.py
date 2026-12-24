#!/usr/bin/env python3
"""The release gate's logic (scripts/release/check-regression-results.sh runs
it; benchmarks/*/regressions/lib/test_compare.py tests it).

A stable tag needs committed regression-suite results that, together, cover
every suite in the judged tree's suites/ with a passing run:

- the full run (FULL=1, full scale, all engines, no --only) on the baseline's
  machine (Standard_D4s_v5). Suites that declare `Suite(..., min_cpus=N)`
  with N above that machine's CPUs are not run there (env.json
  `needs_more_cpus`), and their metrics are "not run": allowed for those
  suites only;
- for those suites, a `run-all.sh --min-cpus-only` run (FULL=1, full scale,
  all engines) on a machine with at least N CPUs (Standard_D8s_v5 for 8), or
  `--only` runs of them there: a run with `--only` counts when every suite it
  ran declares min_cpus and ran on a machine that big, and then for those
  suites alone. Any other run with `--only` is a partial run and is refused.

Every counted run is judged again from its raw.tar.gz against the judged
tree's baseline.json with its compare.py (the committed summary.json is not
trusted), and needs verdict "ok", no failed gate, no failure, no row without
a recorded value ("new"), no configuration skipped for want of
--candidate-full, no suite run below its min_cpus, no override
(ALLOW_VM_CHANGE, REGRESS_ALLOW_RUSTC), the machine size each covered suite
was recorded on, and a candidate commit that is an ancestor of the judged
commit with src/, Cargo.toml, Cargo.lock and rust-toolchain.toml unchanged
since (the package version line aside) and the suite directory unchanged
apart from added results/ directories. A suite with no rows in baseline.json
fails the gate outright, unless every gate it emits is session-relative
(vs_v1_2_2, vs_redis, info: session_only()), which needs nothing recorded.
A run covers such a suite only if it passed at least one of its vs_v1_2_2 /
vs_redis gates and skipped none (all-info rows judge nothing); one that no
run judged is refused like an unrecorded suite.

A row that failed against its recorded value counts as passed only if the run
cleared it beside the previous release (run-all.sh --previous): that second
judgement is made here again too, from raw/paired.jsonl, by the tree's
compare.py (apply_paired()). A run must hold it for the configurations that
always run this way (compare.PAIR_ALWAYS), and the previous release must be
the newest stable one before the version judged, by tag and by commit.

    regression_gate.py --previous-of X.Y.Z < <tags, one a line>

prints that release's tag (the regression-suite workflow asks).
"""
import json
import os
import re
import subprocess
import sys

IN_CI = os.environ.get("GITHUB_ACTIONS") == "true"
WATCHED = ["src", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"]


def say(msg):
    print(msg, flush=True)


def error(msg):
    say(("::error::" if IN_CI else "ERROR: ") + msg)


def suite_of(key):
    return key.split("/", 1)[0]


# Gates judged within the run itself, against what it measured of another
# engine in the same session: none of them reads a recorded value.
SESSION_GATES = {"vs_v1_2_2", "vs_redis", "info"}


def session_only(rows):
    """Suites all of whose rows, in the runs judged (rejudge()'s rows), carry
    only session-relative gates (SESSION_GATES). Such a suite needs nothing
    recorded: every gate of its compares the candidate with v1.2.2 or Redis
    measured in the same run. One row with another gate (rel, ratio, bound)
    and the suite needs its recorded values like any other."""
    kinds = {}
    for r in rows:
        ks = kinds.setdefault(suite_of(r["key"]), set())
        gates = r.get("gates") or []
        if not gates:
            ks.add(None)
        for g in gates:
            ks.add((g.get("gate") or {}).get("kind"))
    return {s for s, ks in kinds.items() if ks and ks <= SESSION_GATES}


# The session gates that compare with another engine (info judges nothing).
VS_GATES = SESSION_GATES - {"info"}


def session_unjudged(rows, exempt):
    """{suite: why} for the session-only suites (`exempt`, from
    session_only()) that these rows, one run's, did not judge. A suite whose
    rows are all `info` (suite 29 turns a client-limited row into info, and
    emits only info below its CPUs), or whose vs_v1_2_2 / vs_redis gates were
    skipped (no v1.2.2 or Redis value), would pass with no gate judged. A run
    covers such a suite only if it passed at least one of its vs gates and
    skipped none."""
    passed, skipped, seen = set(), set(), set()
    for r in rows:
        s = suite_of(r["key"])
        if s not in exempt:
            continue
        seen.add(s)
        for g in r.get("gates") or []:
            if (g.get("gate") or {}).get("kind") in VS_GATES:
                if g.get("status") == "skip":
                    skipped.add(s)
                elif g.get("status") in ("pass", "cleared"):
                    passed.add(s)
    out = {}
    for s in sorted(seen):
        if s in skipped:
            out[s] = "a vs_v1_2_2/vs_redis gate was skipped (v1.2.2 or Redis not measured)"
        elif s not in passed:
            out[s] = "no vs_v1_2_2/vs_redis gate passed (every row was info)"
    return out


def session_exempt(runs):
    """runs: {label: that run's rows (rejudge())}. -> (the session-only
    suites at least one run judged, which need nothing recorded; {label:
    {suite: why}} for runs that ran a session-only suite without judging it,
    which do not cover it). A session-only suite no run judged is refused like
    an unrecorded one."""
    exempt = session_only([r for rows in runs.values() for r in rows])
    unjudged = {}
    judged = set()
    for label, rows in runs.items():
        u = session_unjudged(rows, exempt)
        if u:
            unjudged[label] = u
        judged |= {suite_of(r["key"]) for r in rows if suite_of(r["key"]) in exempt} - set(u)
    return judged, unjudged


def unrecorded(suites, baseline, session=()):
    """Suites of the tree with no metric in baseline.json: nothing of theirs
    can be judged (every gate would say "new"), so they cannot count. A suite
    whose gates are all session-relative (`session`, from session_only()) is
    judged without recorded values and is not refused for having none."""
    have = {suite_of(k) for k in (baseline or {}).get("metrics", {})}
    return sorted(s for s in suites if s not in have and s not in session)


def previous_release(version, tags):
    """The newest vX.Y.Z of `tags` before `version` ("1.4.1", "v1.4.1-rc2":
    the numbers alone count), or None. Release candidates are not releases."""
    def numbers(v):
        m = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)(-.+)?", v.strip())
        return (tuple(int(x) for x in m.group(1, 2, 3)), bool(m.group(4))) if m else (None, True)
    now = numbers(version)[0]
    if now is None:
        return None
    older = [(n, t.strip()) for t in tags for n, rc in [numbers(t)]
             if n is not None and not rc and t.strip().startswith("v") and n < now]
    return max(older)[1] if older else None


def pair_reasons(env, rows, always, previous):
    """Why the run's second judgement does not count. always: the
    configurations that have to have one (compare.PAIR_ALWAYS); previous: the
    (tag, commit) it must have been made beside."""
    info = env.get("paired")
    if not info:
        lack = sorted({"%s/%s" % (r["suite"], r["config"]) for r in rows} & set(always))
        return ["not run beside the previous release (run-all.sh --previous), which these always are: %s"
                % ", ".join(lack)] if lack else []
    tag, commit = previous
    if not tag:
        return ["no stable release before this one is among the repository's tags (git fetch --tags)"]
    if info.get("previous_tag") != tag:
        return ["judged again beside %s, but the release before this one is %s" % (info.get("previous_tag"), tag)]
    if not commit or info.get("previous_commit") != commit:
        return ["judged again beside a %s of commit %s, but the tag is commit %s" % (
            tag, str(info.get("previous_commit"))[:12], str(commit)[:12])]
    return []


def rejudge(compare, env, results, baseline, paired=None):
    """The run judged again from its own raw files (env.json, results.jsonl)
    against the judged tree's baseline.json, with the judged tree's
    compare.py: what the committed summary.json says is not trusted (it may
    have been edited, or judged against a baseline loosened since)."""
    smoke = str(env.get("scale", "1")) not in ("1", "1.0")
    # No override is honoured here (ALLOW_VM_CHANGE, REGRESS_ALLOW_RUSTC):
    # judge() refuses a run that used one.
    saved = os.environ.pop("REGRESS_ALLOW_RUSTC", None)
    try:
        env_strict = dict(env, rustc_override=False)
        problems = compare.validity_problems(env_strict, baseline, results, smoke, False)
        rows, not_run, hf = compare.evaluate(results, baseline, smoke)
    finally:
        if saved is not None:
            os.environ["REGRESS_ALLOW_RUSTC"] = saved
    problems = problems + hf.get("problems", [])
    if not smoke and hasattr(compare, "apply_paired"):
        problems += compare.apply_paired(rows, paired or {}, env_strict)
    failed = [r["key"] for r in rows if r["status"] == "FAIL"]
    verdict = "INVALID" if problems else "SMOKE" if smoke else "REGRESSED" if failed else "ok"
    return {"verdict": verdict, "rows": rows, "not_run": not_run, "problems": problems, "failed": failed}


def judge(env, summ, suites, code_reasons=lambda env: [], baseline=None, pairs=lambda env, rows: []):
    """(reasons this run does not count, the suites it covers if it counts).

    summ: the run as judged (by rejudge(): the committed summary.json is not
    trusted). code_reasons(env) gives the candidate-commit reasons (git).
    baseline: the judged tree's baseline.json, for each covered suite's
    recorded machine size."""
    why = []
    if summ.get("verdict") != "ok":
        why.append("verdict is %r, not 'ok'" % summ.get("verdict"))
    if summ.get("failed") or summ.get("problems"):
        why.append("the run has failed gates or problems: %s" % "; ".join(
            (summ.get("failed") or []) + (summ.get("problems") or []))[:600])
    if env.get("run_failed") or env.get("failures"):
        why.append("env.json records failures")
    # Overrides change what a run is judged against; a release run uses none.
    if env.get("rustc_override"):
        why.append("run with REGRESS_ALLOW_RUSTC=1 (a candidate built by another rustc than v1.2.2's)")
    if env.get("allow_vm_change"):
        why.append("run with ALLOW_VM_CHANGE=1 (on another VM size than the recorded one)")
    skipped = env.get("skipped_configs") or []
    if skipped:
        why.append("configurations skipped (run-all.sh needs --candidate-full <lua,tls build> for them): %s"
                   % ", ".join(skipped))
    below = env.get("ran_below_min_cpus") or {}
    if below:
        why.append("suites run on fewer CPUs than they declare (not valid for the gate): %s" % ", ".join(
            "%s needs %s" % kv for kv in sorted(below.items())))
    # Absent is a refusal, not a default: a run from an older run-all.sh
    # cannot show it was a full run.
    missing = [k for k in ("scale", "only", "engines_selected", "full") if k not in env]
    min_only = bool(env.get("min_cpus_only"))
    ran = set((env.get("suite_seconds") or {}).keys())
    declared = dict(env.get("suite_min_cpus") or {})
    nproc = int(env.get("nproc") or 0)
    # A run with --only that ran nothing but suites declaring min_cpus, on a
    # machine big enough for each, is a piece of the --min-cpus-only run and
    # counts for the suites it ran. Every other condition applies to it.
    only_min = bool(env.get("only")) and bool(ran) and all(
        s in declared and int(declared[s]) <= nproc for s in ran)
    if missing:
        why.append("env.json lacks %s (run it again with the current run-all.sh)" % ", ".join(missing))
    else:
        if str(env["scale"]) not in ("1", "1.0"):
            why.append("SCALE=%s: a smoke run" % env["scale"])
        if env["only"] and not only_min:
            why.append("--only %s: a partial run" % env["only"])
        if not {"v1_2_2", "candidate", "redis"} <= set(env["engines_selected"]):
            why.append("not all three engines ran (%s)" % ",".join(env["engines_selected"]))
        if str(env["full"]) not in ("1", "true"):
            why.append("FULL=%s: the long configurations were not run" % env["full"])
    needs_more = env.get("needs_more_cpus") or {}
    not_run = summ.get("not_run") or []
    if min_only or only_min:
        # Only the suites that declare min_cpus, each on a machine that big.
        covers = {s for s in ran if s in declared and int(declared[s]) <= nproc}
    else:
        covers = set(ran)
        bad = sorted({suite_of(k) for k in not_run} - set(needs_more))
        if bad:
            why.append("%d recorded metrics were not run (%s): a run without FULL=1 or with --only, or a "
                       "skipped configuration" % (len([k for k in not_run if suite_of(k) in bad]), ", ".join(bad)))
        unexplained = sorted(set(suites) - ran - set(needs_more))
        if unexplained:
            why.append("suites not run: %s" % ", ".join(unexplained))
    # Nothing judged is not a pass: a row with no recorded value ("new").
    new = sorted(r["key"] for r in summ.get("rows") or [] if r.get("status") == "new" and suite_of(r["key"]) in covers)
    if new:
        why.append("rows with no recorded value, so not judged (%s): %s" % (
            ", ".join(sorted({suite_of(k) for k in new})), ", ".join(new[:8]) + (" ..." if len(new) > 8 else "")))
    # Each suite on the machine size its baseline was recorded on.
    if baseline is not None:
        wrong = {}
        for k, m in baseline.get("metrics", {}).items():
            s = suite_of(k)
            vm = (m.get("recorded") or {}).get("vm")
            if s in covers and vm and vm != env.get("vm"):
                wrong.setdefault(s, vm)
        if wrong:
            why.append("run on %s, but recorded on another machine size: %s" % (
                env.get("vm"), ", ".join("%s (%s)" % kv for kv in sorted(wrong.items()))))
    why += pairs(env, summ.get("rows") or [])
    why += code_reasons(env)
    return why, (set() if why else covers & set(suites))


def coverage(suites, judged):
    """judged: {label: (why, covers)}. -> (labels used, suites no run covers)."""
    used, covered = [], set()
    for label, (why, covers) in sorted(judged.items()):
        if not why and covers - covered:
            used.append(label)
            covered |= covers
    return used, sorted(set(suites) - covered)


def needs(judged_envs):
    """The CPUs each declaring suite needs, from the runs' env.json."""
    out = {}
    for env in judged_envs:
        for s, n in list((env.get("suite_min_cpus") or {}).items()) + list((env.get("needs_more_cpus") or {}).items()):
            out[s] = max(out.get(s, 0), int(n))
    return out


def main(argv):
    tag, ref, repo, only_runs = None, None, ".", None
    args = list(argv)
    if args[:1] == ["--previous-of"] and len(args) == 2:
        before = previous_release(args[1], sys.stdin.read().split())
        if before:
            say(before)
        return 0 if before else 1
    while args:
        a = args.pop(0)
        if a == "--ref" and args:
            ref = args.pop(0)
        elif a == "--repo" and args:
            repo = args.pop(0)
        elif a == "--runs" and args:
            only_runs = [r for r in args.pop(0).split(",") if r]
        elif a.startswith("-") or tag:
            say("usage: check-regression-results.sh <tag> [--ref <git-ref>] [--repo <dir>] [--runs a,b]")
            return 2
        else:
            tag = a
    if not tag:
        say("usage: check-regression-results.sh <tag> [--ref <git-ref>] [--repo <dir>] [--runs a,b]")
        return 2
    ref = ref or tag

    def git(*a, check=True):
        p = subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True)
        if check and p.returncode != 0:
            raise RuntimeError("git %s failed: %s" % (" ".join(a), p.stderr.strip()))
        return p

    def show(rev, path):
        p = git("show", "%s:%s" % (rev, path), check=False)
        return p.stdout if p.returncode == 0 else None

    def ls(rev, path, dirs_only=False):
        a = ["ls-tree", "--name-only"] + (["-d"] if dirs_only else []) + ["%s:%s" % (rev, path)]
        p = git(*a, check=False)
        return p.stdout.split("\n")[:-1] if p.returncode == 0 else None

    m = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)(-.+)?", tag)
    if not m:
        error("%r is not a version tag (vX.Y.Z)" % tag)
        return 2
    if m.group(4):
        say("%s is a release candidate: the regression gate applies to stable tags only." % tag)
        return 0
    major, minor = m.group(1), m.group(2)
    head = git("rev-parse", "--verify", "--quiet", ref + "^{commit}", check=False).stdout.strip()
    if not head:
        error("cannot resolve %r to a commit in %s" % (ref, repo))
        return 2
    base = "benchmarks/%s.%s.0/regressions" % (major, minor)
    if ls(head, base) is None:
        say("No regression suite for %s.%s (%s is not in %s): nothing to check." % (major, minor, base, ref))
        return 0
    suites = sorted(n[:-3] for n in (ls(head, base + "/suites") or []) if re.fullmatch(r"\d\d-.*\.py", n))
    runs = sorted(ls(head, base + "/results", dirs_only=True) or [])
    if only_runs is not None:
        absent = [r for r in only_runs if r not in runs]
        if absent:
            error("--runs names runs that are not committed under %s/results: %s" % (base, ", ".join(absent)))
            return 1
        runs = only_runs
    say("Regression gate for %s: %s has %d suites and %d runs to judge; judging %s (%s)." % (
        tag, base, len(suites), len(runs), ref, head[:12]))
    if not suites:
        error("%s/suites has no suite" % base)
        return 1
    if not runs:
        error("%s/results has no committed run. Run the suite on the final release candidate and commit "
              "results/<label>/ (docs/RELEASING.md, \"Before tagging\")." % base)
        return 1

    def strip_version(path, text):
        out, in_block, done = [], False, False
        for line in text.split("\n"):
            s = line.strip()
            if path == "Cargo.toml":
                if s.startswith("["):
                    in_block = s == "[package]"
            else:
                if s == "[[package]]":
                    in_block = False
                elif s == 'name = "kividb"':
                    in_block = True
            if in_block and not done and re.match(r'version\s*=', s):
                done = True
                continue
            out.append(line)
        return "\n".join(out)

    def code_reasons(env):
        cand = (env.get("candidate_commit") or "").strip()
        c = git("rev-parse", "--verify", "--quiet", cand + "^{commit}", check=False).stdout.strip() \
            if re.fullmatch(r"[0-9a-fA-F]{7,40}", cand) else ""
        if not c:
            return ["candidate_commit %r is not a commit of this repository (pass --candidate-commit to "
                    "run-all.sh)" % cand]
        if git("merge-base", "--is-ancestor", c, head, check=False).returncode != 0:
            return ["candidate commit %s is not an ancestor of %s" % (c[:12], head[:12])]
        changed = []
        for n in filter(None, git("diff", "--name-only", c, head, "--", *WATCHED).stdout.split("\n")):
            if n in ("Cargo.toml", "Cargo.lock"):
                a, b = show(c, n), show(head, n)
                if a is not None and b is not None and strip_version(n, a) == strip_version(n, b):
                    continue
            changed.append(n)
        if changed:
            return ["code changed since the candidate commit %s: %s" % (
                c[:12], ", ".join(changed[:6]) + (" ..." if len(changed) > 6 else ""))]
        # The harness that measured it must be the one released: the suites,
        # lib/ and baseline.json unchanged; only results/ may be added to.
        harness = [n for n in git("diff", "--name-only", c, head, "--", base).stdout.split("\n")
                   if n and not n.startswith(base + "/results/")]
        if harness:
            return ["the regression suite changed since the candidate commit %s (only results/ may be added "
                    "to): %s" % (c[:12], ", ".join(harness[:6]) + (" ..." if len(harness) > 6 else ""))]
        return []

    # The judged tree's own compare.py and baseline.json.
    import importlib.util
    import tarfile
    import tempfile
    tmp = tempfile.mkdtemp(prefix="regression-gate-")
    src = show(head, base + "/lib/compare.py")
    raw_baseline = show(head, base + "/baseline.json")
    if src is None or raw_baseline is None:
        error("%s/lib/compare.py or baseline.json is missing in %s" % (base, ref))
        return 1
    with open(os.path.join(tmp, "compare.py"), "w") as f:
        f.write(src)
    spec = importlib.util.spec_from_file_location("gate_compare", os.path.join(tmp, "compare.py"))
    compare = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(compare)
    baseline = json.loads(raw_baseline)

    def raw_files(run):
        """env.json and results.jsonl from the run's raw.tar.gz."""
        p = subprocess.run(["git", "-C", repo, "show", "%s:%s/results/%s/raw.tar.gz" % (head, base, run)],
                           capture_output=True)
        if p.returncode != 0:
            raise ValueError("raw.tar.gz is missing")
        path = os.path.join(tmp, run + ".tar.gz")
        with open(path, "wb") as f:
            f.write(p.stdout)
        with tarfile.open(path) as t:
            env = json.load(t.extractfile("raw/env.json"))
            lines = t.extractfile("raw/results.jsonl").read().decode()
            pairs = t.extractfile("raw/paired.jsonl").read().decode() if "raw/paired.jsonl" in t.getnames() else None
        rpath = os.path.join(tmp, run + ".results.jsonl")
        with open(rpath, "w") as f:
            f.write(lines)
        paired = None
        if pairs is not None and hasattr(compare, "load_paired"):
            ppath = os.path.join(tmp, run + ".paired.jsonl")
            with open(ppath, "w") as f:
                f.write(pairs)
            paired = compare.load_paired(ppath)
        return env, compare.load_results(rpath), paired

    before = previous_release("%s.%s.%s" % m.group(1, 2, 3), git("tag", "-l", "v*").stdout.split())
    previous = (before, git("rev-parse", "--verify", "--quiet", before + "^{commit}", check=False).stdout.strip()
                if before else None)
    judged, envs, run_rows = {}, [], {}
    for run in runs:
        try:
            env, results, paired = raw_files(run)
        except (ValueError, KeyError, OSError, tarfile.TarError) as e:
            judged[run] = (["cannot be judged again from its raw.tar.gz (%s)" % e], set())
            continue
        envs.append(env)
        summ = rejudge(compare, env, results, baseline, paired)
        run_rows[run] = summ.get("rows") or []
        judged[run] = judge(env, summ, suites, code_reasons, baseline, lambda env, rows: pair_reasons(
            env, rows, getattr(compare, "PAIR_ALWAYS", {}), previous))
    exempt, unjudged = session_exempt(run_rows)
    # A run covers a session-only suite only if it judged a gate of it.
    for run, u in unjudged.items():
        why, covers = judged[run]
        judged[run] = (why, covers - set(u))
    missing = unrecorded(suites, baseline, exempt)
    if missing:
        error("%s/baseline.json has no recorded values for: %s. A suite must be recorded (run-all.sh --record "
              "on the machine it declares) before a release can count it." % (base, ", ".join(missing)))
        for run, u in sorted(unjudged.items()):
            for s, w in sorted(u.items()):
                if s in missing:
                    say("  %s: %s has only session-relative gates, and this run judged none: %s" % (run, s, w))
        return 1
    used, uncovered = coverage(suites, judged)
    if not uncovered:
        say("OK: %s together cover every suite (candidate commit matches the code being released)." % (
            ", ".join("%s/results/%s" % (base, u) for u in used)))
        return 0
    for run, (why, covers) in sorted(judged.items()):
        if why:
            say("  %s: %s" % (run, "; ".join(why)))
        else:
            say("  %s: counts, for %d suites" % (run, len(covers)))
        for s, w in sorted(unjudged.get(run, {}).items()):
            say("  %s: does not cover %s (session-relative gates only): %s" % (run, s, w))
    need = needs(envs)
    named = ", ".join("%s (needs a %s-CPU run: run-all.sh --min-cpus-only)" % (s, need[s]) if s in need else s
                      for s in uncovered)
    error("No passing run in %s/results covers: %s. Run the regression suite on the final release candidate "
          "(.github/workflows/regression-suite.yml: the Standard_D4s_v5 run and, for suites that declare "
          "min_cpus, the Standard_D8s_v5 run), commit its results/<label>/ and tag from that commit "
          "(docs/RELEASING.md, \"Before tagging\")." % (base, named))
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
