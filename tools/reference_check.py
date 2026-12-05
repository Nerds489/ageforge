#!/usr/bin/env python3
"""Reference check: the Python engine (realm_of_ages/) against the Rust engine (core/, game/).

core/PORT.md checks the port on numbers, not event for event: the calibration table, event counts by kind per
century, realm, town and population counts, and run time, each over several seeds. This tool measures those
numbers on both engines and prints them side by side.

    python3 tools/reference_check.py --seeds 1 4 7 --years 300 --out realm_run/reference-check

For every seed it:
  1. founds and steps a Python world (`realm_of_ages.world.Realm`) in a child process with PYTHONHASHSEED fixed,
     so the same command gives the same Python world every time (the Python rules iterate sets of strings);
  2. runs the Rust game without its interface (`ageforge run --years N --seed S --dir D`) into a folder that does
     not exist yet (the game deletes a `--dir` that has no meta.json, so this tool never hands it an existing one);
  3. reads the Rust numbers from the world's metrics.json where it has them (the counts, the population and the
     calibration bands, read straight off the world), from the books for the rest (summary.md, calibration.md, the
     chronicle; see RUST_FROM_METRICS and run_rust for which and why), and the Python numbers from the world object
     (the old `output.write_calibration` formulas);
  4. counts chronicle events on both sides with one set of phrases and one classifier (`realm_of_ages.events`).

Needs Python 3.10+, NumPy and SciPy (requirements.txt) and a built game (`cargo build --release -p ageforge`).
Exit status: 0 the check ran; 1 with --strict when a comparable quantity lies outside the Python engine's spread
and no documented Rust-only change explains it; 2 when it refused to start (a run folder exists, no built game),
an engine failed, or the tool's own cross-checks did.
"""
import argparse
import concurrent.futures
import json
import operator
import os
import re
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
TIER_WORDS = ["cantrip", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"]

# One phrase per event, written the same way by both engines (the Rust text was ported from the Python text).
PHRASES = [
    ("wars_declared", r"^\*\*War\.\*\* .* declares war on "),
    ("wars_joined", r" joins the fight against "),
    ("battles", r"^((\*\*)?The Battle of .*\) breaks|A skirmish .*\) drives off) .* fall\.$"),   # a skirmish is a battle told small
    ("sieges", r" after a siege\.$"),
    ("naval_battles", r" break the fleet of "),
    ("famines", r"The harvest fails across .* go hungry and some "),
    ("risings", r"^\*\*A rising\.\*\* "),
    ("tyranny_risings", r"the rising is put down in blood"),
    ("great_pandemics", r"^\*\*A great pestilence\.\*\* "),
    ("bankruptcies", r"^\*\*.* is bankrupt\.\*\* "),
    ("forced_loans", r"^\*\*A forced loan in "),
    ("new_realms", r"^\*\*A new realm\.\*\* "),
    ("free_communes", r"^\*\*A free commune\.\*\* "),
    ("realms_fallen", r" (?:is|are) no more\.\*\* (?:Its|Their) last town has fallen\."),     # "The Doldun Clans are no more"
]
COMPILED = [(k, re.compile(p)) for k, p in PHRASES]
EVENT_LINE = re.compile(r"^- \*\*Year (-?\d+)\.\*\* (.*)$")

# (key, label, how to print, note). A key ending in "!" is a row only the Rust engine can produce; "?" is a row
# neither side can produce today.
ROWS = [
    ("#", "World at the last year", None, ""),
    ("realms_alive", "Realms alive (with a ruler)", "int", ""),
    ("towns", "Towns", "int", "D1"),
    ("population", "Population", "int", "D1"),
    ("migrants", "Migrants since the beginning", "int", "D1"),
    ("breakaways", "New realms (breakaways and free communes)", "int", ""),
    ("realms_fallen", "Realms that lost their last town", "int", ""),
    ("highest_tier", "Highest tier of magic ever cast", "int", ""),
    ("#", "War (chronicle counts, same phrases both sides)", None, ""),
    ("wars_declared", "Wars declared", "int", ""),
    ("wars_joined", "Realms joining a declared war", "int", ""),
    ("battles", "Field battles", "int", ""),
    ("sieges", "Sieges won", "int", ""),
    ("naval_battles", "Naval battles", "int", ""),
    ("tyranny_risings", "Risings against a tyrant, put down", "int", ""),
    ("#", "Calibration table (calibration.md)", None, ""),
    ("cal_cohort", "Humans in the calibration cohort", "int", ""),
    ("cal_infant_pct", "Infant deaths, first year (%)", "f0", ""),
    ("cal_child_pct", "Deaths before 15 (%)", "f0", ""),
    ("cal_age_at_death", "Mean age at death, reaching 15", "f0", "X1"),
    ("cal_age_at_death_20!", "Mean age at death, reaching 20", "f0", "R3"),
    ("cal_children", "Children per married woman", "f1", ""),
    ("cal_childbed", "Deaths in childbirth", "int", "R4"),
    ("great_pandemics", "Great pandemics", "int", ""),
    ("small_epidemics", "Small epidemics", "int", ""),
    ("famines", "Famines killing over 1,000", "int", "D2"),
    ("risings", "Peasant risings", "int", ""),
    ("bankruptcies", "Bankrupt crowns", "int", ""),
    ("forced_loans", "Forced loans", "int", ""),
    ("cal_farm_pct", "Share of workers on the land (%)", "f0", ""),
    ("cal_poor_pct", "Poor, below subsistence (%)", "f0", ""),
    ("cal_lower_pct", "Lower class (%)", "f0", ""),
    ("cal_middle_pct", "Middle class (%)", "f0", ""),
    ("cal_upper_pct", "Upper class (%)", "f0", ""),
    ("cal_upper_wealth_pct", "Wealth held by the upper class (%)", "f0", ""),
    ("cal_food_per_head!", "Food grown per head (after seed, beasts and losses)", "f2", "R1"),
    ("cal_overcrowded_pct!", "Townsfolk in overcrowded housing (%)", "f0", "R1"),
    ("works!", "Works of art, books, heirlooms, monuments", "int", "R2"),
    ("tier_rarity?", "Tier rarity, dragon kills, guild seals", "int", "N1"),
    ("#", "Run time (seconds) and memory", None, ""),
    ("t_found", "Founding the world, wall clock", "f1", "T1"),
    ("t_step", "Stepping the years, wall clock", "f1", "T2"),
    ("t_wall", "Whole process, wall clock", "f1", "T3"),
    ("t_cpu", "Whole process, CPU time", "f1", "T4"),
    ("peak_mb", "Peak memory (MB)", "int", ""),
    ("load", "Load average when the run started", "f1", "T5"),
]
NOTES = {
    "D1": "documented difference: PORT.md 'Built in Rust only', housing and food strain (crowding drives people out; "
          "the Rust world ends about half as populous)",
    "D2": "documented difference: PORT.md 'Built in Rust only', a harvest loses seed grain and spoilage before anyone "
          "eats",
    "R1": "cannot be compared: Rust only (housing and food strain, economy.rs); the Python engine has no such state",
    "R2": "cannot be compared: Rust only (works.rs); the Python engine makes no works",
    "R3": "Rust only: the Rust band counts the notables who reached 20 (books.rs `calibration_bands`), where the Python "
          "formula counts those who reached 15",
    "R4": "not the same count: the Python formula counts the calibration cohort's childbirth deaths, the Rust band every "
          "human death in childbirth after year 50, set against the births after it (books.rs `calibration_bands`)",
    "X1": "Python only: the Rust engine no longer measures from 15 (see the next row); the Rust column is empty",
    "N1": "not compared: PORT.md names them, but the Rust side prints no total for them in a book and the Python "
          "book writers that defined them (output.py) are gone",
    "T1": "Rust: not separable from its books; founding is inside the wall clock row",
    "T2": "Python: Realm.step() only. Rust: meta.json 'advances' seconds, which include writing the chronicle and one "
          "map PNG per century",
    "T3": "Python: import, founding, stepping, writing its chronicle. Rust: founding, stepping, fourteen books, maps",
    "T4": "user plus system seconds of the engine's process. Less distorted than a wall clock on a busy machine, but "
          "not clean either (measured: 5 times higher under a load of 14 on 8 cores); time the engines on a quiet "
          "machine with --jobs 1",
    "T5": "the one-minute load average; above about half the machine's cores, the run time rows of that run are inflated",
}
DOCUMENTED = {k for k, _, _, n in ROWS if n in ("D1", "D2")}
NEAR = 0.10


# ---------------------------------------------------------------- the chronicle, both sides
def read_events(folder):
    """Every chronicle entry in a run folder: [(year, major, text)], and how many lines could not be read."""
    out, bad = [], 0
    for name, major in (("chronicle.md", True), ("details.md", False)):
        path = Path(folder) / name
        if not path.exists():
            continue
        for line in path.read_text(encoding="utf-8").splitlines():
            m = EVENT_LINE.match(line)
            if m:
                out.append((int(m.group(1)), major, m.group(2)))
            elif line.strip() and not line.startswith("# "):
                bad += 1
    return out, bad


def count_events(events):
    """Phrase counts, and counts by kind per century, with the Python engine's classifier on both sides."""
    if str(REPO) not in sys.path:
        sys.path.insert(0, str(REPO))
    from realm_of_ages.events import CATEGORIES, classify               # needs nothing but the standard library
    phrases = {k: 0 for k, _ in PHRASES}
    kinds = {}
    for year, _major, text in events:
        for k, rx in COMPILED:
            if rx.search(text):
                phrases[k] += 1
        century = (max(year, 1) - 1) // 100
        row = kinds.setdefault(century, {c: 0 for c in CATEGORIES})
        row[classify(text)] += 1
    return phrases, {c: kinds[c] for c in sorted(kinds)}, len(events)


# ---------------------------------------------------------------- running an engine
def run_engine(cmd, log, timeout, env=None):
    """Run one engine to its end, its output into `log`. Returns its exit status and what it cost: wall clock, CPU
    seconds and peak memory (the last two where the platform has wait4), and the load average it ran under."""
    load = os.getloadavg()[0] if hasattr(os, "getloadavg") else None
    t0 = time.perf_counter()
    with open(log, "w", encoding="utf-8") as fh:
        p = subprocess.Popen(cmd, env=env, stdout=fh, stderr=subprocess.STDOUT)
        timer = threading.Timer(timeout, p.kill)
        timer.start()
        try:
            if hasattr(os, "wait4"):
                _, status, ru = os.wait4(p.pid, 0)
                code = p.returncode = os.waitstatus_to_exitcode(status)
                cpu = ru.ru_utime + ru.ru_stime
                peak = ru.ru_maxrss / (1024 * 1024 if sys.platform == "darwin" else 1024)
            else:
                code, cpu, peak = p.wait(), None, None
        finally:
            timer.cancel()
    cost = {"t_wall": time.perf_counter() - t0, "t_cpu": cpu, "peak_mb": peak, "load": load}
    return code, cost


def tail(log, n=600):
    return Path(log).read_text(encoding="utf-8", errors="replace").strip()[-n:]


# ---------------------------------------------------------------- the Python side
def python_world_metrics(realm):
    """The comparable numbers of a Python world, from the world object. The calibration block is the old
    `output.write_calibration` (last present in commit 75d6772), with the same cohort and the same formulas."""
    year = realm.year
    human = [c for c in realm.chars.values() if c.people == 0 and 50 < c.born < year - 80
             and (c.father is not None or c.mother is not None)]
    born = len(human)
    dead = [c for c in human if not c.alive]
    ages = [c.died - c.born for c in dead if c.died - c.born >= 15]
    births = [len(c.children) for c in dead if c.female and c.spouse is not None and c.died - c.born > 44]
    towns = realm.alive_towns()
    great = [e for e in realm.epidemics if e.great]
    alive = [k for k in realm.kingdoms if not realm.extinct[k.id]]
    m = {
        "year": year,
        "realms_alive": sum(1 for k in alive if realm.chars.get(k.ruler) is not None),
        "realms_alive_any": len(alive),
        "towns": len(towns),
        "population": sum(t.pop for t in towns),
        "migrants": realm.migrants,
        "breakaways": len(realm.breakaways),
        "highest_tier": realm.world_tier,
        "cal_cohort": born,
        "cal_infant_pct": 100 * sum(1 for c in dead if c.died - c.born < 1) / born if born else None,
        "cal_child_pct": 100 * sum(1 for c in dead if c.died - c.born < 15) / born if born else None,
        "cal_age_at_death": sum(ages) / len(ages) if ages else None,
        "cal_children": sum(births) / len(births) if births else None,
        "cal_childbed": sum(1 for c in human if c.cause == "died in childbirth") if born else None,
        "great_pandemics": len(great),
        "small_epidemics": len(realm.epidemics) - len(great),
        "famines": len(realm.famines),
        "risings": len(realm.risings),
        "bankruptcies": len(realm.bankruptcies),
        "forced_loans": len(getattr(realm, "econ_stats", {}).get("forced", [])),
        "battles": len(realm.battles_fought),
        "sieges": realm.sieges_won,
        "naval_battles": len(realm.naval_battles),
    }
    ks = [k for k in alive if getattr(k, "econ", None)]
    if ks:
        pops = {k.id: sum(t.pop for t in realm.alive_towns(k.id)) for k in ks}
        pop = sum(pops.values()) or 1
        working = [t for t in towns if getattr(t, "jobs", None)]
        m["cal_farm_pct"] = 100 * sum(t.jobs["farm"] for t in working) / max(1.0, sum(sum(t.jobs.values()) for t in working))
        m["cal_poor_pct"] = 100 * sum(k.econ["poverty"] * pops[k.id] for k in ks) / pop
        for c in ("lower", "middle", "upper"):
            m[f"cal_{c}_pct"] = 100 * sum(k.econ["classes"][c]["people"] for k in ks) / pop
        m["cal_upper_wealth_pct"] = 100 * sum(k.econ["classes"]["upper"]["wealth_share"] * pops[k.id] for k in ks) / pop
    return {k: plain(v) for k, v in m.items()}


def plain(v):
    """A number JSON can hold: whole numbers (NumPy's too) stay whole."""
    if v is None:
        return None
    try:
        return operator.index(v)
    except TypeError:
        return float(v)


def python_child(args):
    """Runs inside the child process: found the world, step it, write its chronicle and its numbers."""
    out = Path(args.python_child)
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(REPO))
    t0 = time.perf_counter()
    from realm_of_ages import world
    realm = world.Realm(args.width, args.height, args.seeds[0])
    t1 = time.perf_counter()
    error = None
    try:
        for _ in range(args.years):
            realm.step()
    except Exception as e:                                                # the reference engine has crashed before
        import traceback                                                 # (PORT.md, 'Python bugs'): say where
        error = f"year {realm.year}: {type(e).__name__}: {e}\n{traceback.format_exc(limit=4)}"
    t2 = time.perf_counter()
    with open(out / "chronicle.md", "w", encoding="utf-8") as cf, open(out / "details.md", "w", encoding="utf-8") as df:
        cf.write(f"# The Chronicle of the Python reference world (seed {realm.seed})\n\n")
        for y, text, minor in realm.chron:
            (df if minor else cf).write(f"- **Year {y}.** {text}\n")
    m = python_world_metrics(realm)
    import numpy
    import scipy
    m.update(t_found=t1 - t0, t_step=t2 - t1, error=error, seed=args.seeds[0], width=args.width, height=args.height,
             hashseed=os.environ.get("PYTHONHASHSEED"), rust_core=world._core is not None,
             versions=f"Python {sys.version.split()[0]}, NumPy {numpy.__version__}, SciPy {scipy.__version__}")
    (out / "metrics.json").write_text(json.dumps(m, indent=1))
    return 0


def run_folders(args, seed):
    """Where one seed's runs live: (folder, the tool's note of what the run cost) for Python, then for Rust. The note
    is written last, beside the folder, so a folder with its note is a finished run."""
    stem = f"s{seed}-y{args.years}"
    return [(args.out / f"{side}-{stem}", args.out / f"{side}-{stem}.run.json") for side in ("python", "rust")]


def preflight(args):
    """Refuse before anything runs: the Rust game deletes a --dir that has no meta.json, so it only ever gets a path
    that does not exist; and a finished run is never overwritten."""
    problems = []
    for seed in args.seeds:
        finished = []
        for folder, note in run_folders(args, seed):
            finished.append(folder.exists() and note.exists())
            if finished[-1] and not args.reuse:
                problems.append(f"{folder} is a finished run: pass a new --out, or --reuse to read it")
            elif (folder.exists() or note.exists()) and not finished[-1]:
                problems.append(f"{folder} is an unfinished run (interrupted?): pass a new --out")
        if not (args.reuse and finished[1]) and not os.access(args.rust_bin, os.X_OK):
            problems.append(f"no game at {args.rust_bin}: build it (cargo build --release -p ageforge) or pass --rust-bin")
    return list(dict.fromkeys(problems))


def run_python(args, seed):
    folder, note = run_folders(args, seed)[0]
    if not (args.reuse and folder.exists() and note.exists()):
        folder.mkdir(parents=True)                                       # fails if it exists: never run over a run
        cmd = [sys.executable, "-B", str(Path(__file__).resolve()), "--python-child", str(folder), "--seeds", str(seed),
               "--years", str(args.years), "--width", str(args.width), "--height", str(args.height)]
        log = folder / "run.log"
        code, cost = run_engine(cmd, log, args.timeout, {**os.environ, "PYTHONHASHSEED": str(args.py_hashseed)})
        if code or not (folder / "metrics.json").exists():
            return {"error": f"the Python engine did not run (exit {code}): {tail(log)}"}
        note.write_text(json.dumps(cost, indent=1))
    m = json.loads((folder / "metrics.json").read_text())
    if (m["seed"], m["width"], m["height"], m["hashseed"]) != (seed, args.width, args.height, str(args.py_hashseed)):
        return {"error": f"{folder} holds a different world; pass a new --out"}
    m.update(json.loads(note.read_text()))
    events, bad = read_events(folder)
    phrases, kinds, n = count_events(events)
    for k, v in phrases.items():
        if m.get(k) is None:                                             # the world object's number where it has one
            m[k] = v
    m.update(phrases=phrases, kinds=kinds, events=n, unread_lines=bad)
    return m


# ---------------------------------------------------------------- the Rust side
# What the Rust side reads from metrics.json (`ageforge run` writes it beside the books): this tool's key, the
# section and the name there. The counts include what the world has let pass out of its memory, as the Python
# world's lists do (it forgets nothing); the bands are unrounded.
RUST_FROM_METRICS = [
    ("year", "", "year"),
    ("rules", "", "rules"),
    ("population", "numbers", "population"),
    ("towns", "numbers", "towns"),
    ("highest_tier", "numbers", "world_tier"),
    ("battles", "numbers", "battles"),
    ("sieges", "numbers", "sieges_won"),
    ("naval_battles", "numbers", "naval_battles"),
    ("famines", "numbers", "famines"),
    ("risings", "numbers", "risings"),
    ("bankruptcies", "numbers", "bankruptcies"),
    ("works", "numbers", "works"),
    ("cal_infant_pct", "bands", "infant_deaths_pct"),
    ("cal_child_pct", "bands", "deaths_before_15_pct"),
    ("cal_age_at_death_20", "bands", "age_at_death_from_20"),
    ("cal_children", "bands", "children_per_mother"),
    ("cal_farm_pct", "bands", "land_workers_pct"),
    ("cal_food_per_head", "bands", "food_per_head"),
]


def from_metrics(path):
    """The Rust numbers metrics.json holds ({} when there is no metrics.json: a folder from an older build). A band
    with no value (too young a world) is None, as a row the book leaves out was."""
    if not path.exists():
        return {}
    j = json.loads(path.read_text(encoding="utf-8"))
    m = {key: (j.get(name) if not section else j.get(section, {}).get(name)) for key, section, name in RUST_FROM_METRICS}
    samples = j.get("band_samples", {})
    if "infant_deaths_pct" in samples:
        m["cal_cohort"] = samples["infant_deaths_pct"]                  # the cohort is the infant band's sample
    births, share = samples.get("childbed_deaths_pct"), j.get("bands", {}).get("childbed_deaths_pct")
    if births is not None:                                               # the band is a share of births: back to a count
        m["cal_childbed"] = round(share * births / 100) if share is not None else (0 if births == 0 else None)
    return m


def _num(text):
    return float(text.replace(",", ""))


def parse_calibration(text):
    rows = {}
    for line in text.splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        # three columns (measure, reference, this run) in the old books; the Rust book's banded rows add a verdict
        if line.startswith("|") and len(cells) in (3, 4):
            rows[cells[0]] = cells[2]
    m = {}

    def take(key, labels, pattern, group=1):
        for label in (labels if isinstance(labels, tuple) else (labels,)):
            hit = re.search(pattern, rows.get(label, ""))
            if hit:
                m[key] = _num(hit.group(group))
                return
        m[key] = None

    # old rows: "17% of 1,771"; banded rows (Rust, rules 3): "17 (of 1771)"
    take("cal_infant_pct", ("Infant deaths (first year)", "Infant deaths (first year), %"), r"([\d.]+)%? \(?of ([\d,]+)")
    take("cal_cohort", ("Infant deaths (first year)", "Infant deaths (first year), %"), r"([\d.]+)%? \(?of ([\d,]+)", 2)
    take("cal_child_pct", ("Deaths before 15", "Deaths before 15, %"), r"([\d.]+)")
    take("cal_age_at_death", "Mean age at death, for those reaching 15", r"([\d.]+)")
    take("cal_children", "Children per married woman (completed)", r"([\d.]+)")
    take("cal_childbed", "Deaths in childbirth", r"([\d,]+) of")
    if m["cal_childbed"] is None:
        take("cal_childbed_pct", "Deaths in childbirth, % of births", r"([\d.]+)")
        if m["cal_childbed_pct"] is not None and m["cal_cohort"]:
            m["cal_childbed"] = round(m["cal_childbed_pct"] * m["cal_cohort"] / 100)
        del m["cal_childbed_pct"]
    take("great_pandemics", "Great pandemics (Black Death scale)", r"^(\d+)(?: in \d+ years| \()")
    take("small_epidemics", "Small epidemics", r"(\d+)")
    take("famines", "Famines (killing over 1,000)", r"(\d+)")
    take("risings", "Peasant risings", r"(\d+)")
    take("bankruptcies", "Bankrupt crowns", r"(\d+)")
    take("forced_loans", "Forced loans (seizing merchants' gold)", r"(\d+)")
    take("cal_farm_pct", ("Share of workers on the land", "Share of workers on the land, %"), r"(\d+)%?")
    take("cal_food_per_head", "Food grown per head (after seed, beasts and losses), in years of need", r"([\d.]+)")
    take("cal_overcrowded_pct", "Townsfolk in overcrowded housing", r"(\d+)%")
    take("cal_poor_pct", "Poor (below subsistence)", r"(\d+)%")
    for i, c in enumerate(("lower", "middle", "upper"), 1):
        take(f"cal_{c}_pct", "Classes (lower / middle / upper)", r"(\d+)% / (\d+)% / (\d+)%", i)
    take("cal_upper_wealth_pct", "Wealth held by the upper class", r"(\d+)%")
    if m["cal_cohort"] is None:                                          # no cohort yet: the game leaves those rows out
        m["cal_cohort"] = 0.0
    # metrics.json has no count of migrants, so it is read from the book's sentence (older and newer wordings)
    hit = re.search(r"Population now: ([\d,]+) in ([\d,]+) towns; ([\d,]+) have migrated", text)
    if hit:
        m["population"], m["towns"], m["migrants"] = (_num(g) for g in hit.groups())
    hit = re.search(r"Population now: ([\d,]+) in ([\d,]+) towns, .*?moved from town to town ([\d,]+) times", text)
    if hit:
        m["population"], m["towns"], m["migrants"] = (_num(g) for g in hit.groups())
    return m


def parse_summary(text):
    m = {"realms_alive": 0, "breakaways": 0, "summary_towns": 0}
    section = None
    for line in text.splitlines():
        if line.startswith("## "):
            section = line[3:].strip()
        elif section == "The realms" and line.startswith("| ") and not line.startswith("| People"):
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            m["realms_alive"] += 1
            m["summary_towns"] += int(_num(cells[8]))
        elif section == "Realms born of breakaway" and line.startswith("- Year "):
            m["breakaways"] += 1
    hit = re.search(r"Highest tier of magic ever cast: \*\*(\w+)\*\*", text)
    m["highest_tier"] = TIER_WORDS.index(hit.group(1)) if hit and hit.group(1) in TIER_WORDS else None
    return m


def run_rust(args, seed):
    folder, note = run_folders(args, seed)[1]
    if not (args.reuse and folder.exists() and note.exists()):
        if folder.exists():                                              # the game would delete it; preflight said no
            return {"error": f"{folder} exists; not handing it to the game"}
        cmd = [str(args.rust_bin), "run", "--years", str(args.years), "--seed", str(seed), "--width", str(args.width),
               "--height", str(args.height), "--dir", str(folder)]
        log = folder.with_suffix(".log")                                 # beside the folder: the game makes the folder itself
        code, cost = run_engine(cmd, log, args.timeout)
        if code or not (folder / "calibration.md").exists():
            return {"error": f"the Rust game did not run (exit {code}): {tail(log)}"}
        note.write_text(json.dumps(cost, indent=1))
    meta = json.loads((folder / "meta.json").read_text())
    if (meta["seed"], meta["width"], meta["height"]) != (seed, args.width, args.height):
        return {"error": f"{folder} holds a different world; pass a new --out"}
    m = {"year": meta["year"], "rules": meta.get("rules"), "t_step": sum(a["seconds"] for a in meta["advances"]),
         "error": None, **json.loads(note.read_text())}
    # The books first, then metrics.json over them wherever it has the number. What only the books give, and why:
    # - migrants (calibration.md) and realms with a ruler and breakaways (summary.md): metrics.json has no such count;
    # - great pandemics and small epidemics: metrics.json counts epidemics of both kinds together;
    # - forced loans: metrics.json has no count of them;
    # - the poor, the classes, the upper class's wealth and overcrowding: the calibration book works them out in its
    #   own text, and they are not calibration bands, so metrics.json does not carry them;
    # - wars declared, wars joined and tyranny risings: counted from the chronicle on both sides with one set of
    #   phrases, by design (and metrics.json's wars_declared counts the wars that have ended, not those declared).
    m.update(parse_calibration((folder / "calibration.md").read_text(encoding="utf-8")))
    m.update(parse_summary((folder / "summary.md").read_text(encoding="utf-8")))
    works = folder / "works.md"
    hit = re.search(r"^([\d,]+) works remembered", works.read_text(encoding="utf-8"), re.M) if works.exists() else None
    m["works"] = _num(hit.group(1)) if hit else None
    m["cal_age_at_death"] = None                                         # the Rust band is from 20 (row R3), not 15
    m.update(from_metrics(folder / "metrics.json"))
    events, bad = read_events(folder)
    phrases, kinds, n = count_events(events)
    for k, v in phrases.items():
        if m.get(k) is None:                                             # the calibration book's number where it has one
            m[k] = v
    m.update(phrases=phrases, kinds=kinds, events=n, unread_lines=bad)
    return m


# ---------------------------------------------------------------- cross-checks of the tool itself
def self_checks(seed, py, rust):
    """Each engine counts an event twice: in its state (or its books) and in its chronicle. They must agree, or the
    phrases this tool counts are wrong and the war rows mean nothing."""
    bad = []

    def same(side, what, a, b):
        if a is not None and b is not None and int(a) != int(b):
            bad.append(f"seed {seed}, {side}: {what}: {int(a)} against {int(b)} in the chronicle")

    if py and not py.get("error"):
        p = py["phrases"]
        same("Python", "breakaways", py["breakaways"], p["new_realms"] + p["free_communes"])
        for k in ("battles", "sieges", "naval_battles", "famines", "risings", "bankruptcies", "great_pandemics",
                  "forced_loans"):
            same("Python", f"the world's {k}", py.get(k), p[k])
        if py["unread_lines"]:
            bad.append(f"seed {seed}, Python: {py['unread_lines']} chronicle lines not read")
    if rust and not rust.get("error"):
        p = rust["phrases"]
        for k in ("battles", "sieges", "naval_battles", "famines", "risings", "bankruptcies"):
            same("Rust", f"metrics.json {k}", rust.get(k), p[k])
        for k in ("great_pandemics", "forced_loans"):
            same("Rust", f"calibration.md {k}", rust.get(k), p[k])
        same("Rust", "summary.md towns", rust.get("summary_towns"), rust.get("towns"))
        if rust["unread_lines"]:
            bad.append(f"seed {seed}, Rust: {rust['unread_lines']} chronicle lines not read")
    return bad


# ---------------------------------------------------------------- the tables
def fmt(v, how):
    if v is None:
        return "-"
    if how == "int":
        return f"{round(v):,}"
    return f"{v:,.{int(how[1])}f}"


def ratio(a, b):
    if a is None or b is None:
        return "-"
    if a == 0:
        return "=" if b == 0 else "-"
    return f"{b / a:.2f}"


def seed_table(seed, args, py, rust):
    L = [f"## Seed {seed}, {args.years} years, {args.width} x {args.height}", ""]
    for side, m in (("Python", py), ("Rust", rust)):
        if m.get("error"):
            L += [f"**{side} engine failed:** {m['error'].splitlines()[0]}", ""]
        elif m.get("year") != args.years:
            L += [f"**{side} world stopped at year {m.get('year')}, not {args.years}: its column is not comparable.**", ""]
    L += ["| Quantity | Python | Rust | Rust / Python | Note |", "|---|---:|---:|---:|---|"]
    for key, label, how, note in ROWS:
        if key == "#":
            L.append(f"| **{label}** | | | | |")
            continue
        k = key.rstrip("!?")
        a, b = py.get(k), rust.get(k)
        if key.endswith("?"):
            L.append(f"| {label} | n/c | n/c | n/c | {note} |")
        elif key.endswith("!"):
            L.append(f"| {label} | n/c | {fmt(b, how)} | n/c | {note} |")
        elif k == "t_found":
            L.append(f"| {label} | {fmt(a, how)} | n/c | n/c | {note} |")
        elif k == "load":
            L.append(f"| {label} | {fmt(a, how)} | {fmt(b, how)} | - | {note} |")
        elif k == "highest_tier":
            a, b = (None if v is None else TIER_WORDS[int(v)] for v in (a, b))
            L.append(f"| {label} | {a or '-'} | {b or '-'} | {'=' if a == b else '-'} | {note} |")
        else:
            L.append(f"| {label} | {fmt(a, how)} | {fmt(b, how)} | {ratio(a, b)} | {note} |")
    L += ["", f"### Seed {seed}: events by kind per century", ""]
    if py.get("kinds") and rust.get("kinds"):
        cents = sorted(set(py["kinds"]) | set(rust["kinds"]), key=int)
        head = [f"{int(c) * 100 + 1}-{int(c) * 100 + 100}" for c in cents] + ["all"]
        L.append("| Kind | " + " | ".join(f"Py {h} | Rust {h}" for h in head) + " |")
        L.append("|---|" + "---:|" * (2 * len(head)))
        cats = list(next(iter(py["kinds"].values())))
        tot = [0] * (2 * len(head))
        for cat in cats:
            cells = []
            for c in cents:
                cells += [py["kinds"].get(c, {}).get(cat, 0), rust["kinds"].get(c, {}).get(cat, 0)]
            cells += [sum(cells[0::2]), sum(cells[1::2])]
            tot = [t + c for t, c in zip(tot, cells)]
            L.append(f"| {cat} | " + " | ".join(f"{c:,}" for c in cells) + " |")
        L.append("| **all kinds** | " + " | ".join(f"{c:,}" for c in tot) + " |")
    else:
        L.append("n/c: one side has no chronicle.")
    return L


def spread_table(args, results):
    """Each quantity across the seeds: is the Rust engine inside the Python engine's own seed-to-seed spread?"""
    good = [s for s in args.seeds if not results[s][0].get("error") and not results[s][1].get("error")
            and results[s][0].get("year") == args.years == results[s][1].get("year")]
    L = [f"## Across seeds {', '.join(map(str, good))}: the Rust engine against the Python engine's spread", "",
         "inside: the Rust mean lies within the Python engine's lowest and highest seed. overlap: it does not, but the "
         "two ranges touch. near: the ranges are apart and the means are within 10% (the tolerance PORT.md used for "
         "population). outside: apart and further than that. Calibration rates are judged at the precision the Rust "
         "book prints them.", "",
         "| Quantity | Python mean (low to high) | Rust mean (low to high) | Rust / Python | Verdict |", "|---|---:|---:|---:|---|"]
    outside = []
    if len(good) < 2:
        return L + ["| (needs at least two seeds that both engines finished) | | | | |"], outside
    rows = [(k, label, how, note) for k, label, how, note in ROWS if k != "#" and k[-1] not in "!?"
            and k not in ("highest_tier", "t_found", "peak_mb", "load")]
    rows += [(f"kind:{c}", f"Events of kind '{c}'", "int", "") for c in next(iter(results[good[0]][0]["kinds"].values()))]
    rows.append(("events", "Events of every kind", "int", ""))

    def val(m, k):
        if k.startswith("kind:"):
            return sum(row.get(k[5:], 0) for row in m["kinds"].values())
        return m.get(k)

    for k, label, how, note in rows:
        a = [val(results[s][0], k) for s in good]
        b = [val(results[s][1], k) for s in good]
        if any(v is None for v in a + b):
            L.append(f"| {label} | - | - | - | n/c: missing on a seed{' (' + note + ')' if note else ''} |")
            continue
        if k.startswith("cal_") and how != "int":                        # judged at the precision the table prints, the
            a = [round(v, int(how[1])) for v in a]                       # same on both sides (metrics.json's bands are
            b = [round(v, int(how[1])) for v in b]                       # unrounded; the book printed them rounded)
        ma, mb = statistics.fmean(a), statistics.fmean(b)
        if k.startswith("t_"):
            verdict = "run time, not judged"
        elif min(a) <= mb <= max(a):
            verdict = "inside"
        elif max(b) >= min(a) and min(b) <= max(a):
            verdict = "overlap"
        elif abs(mb - ma) <= NEAR * abs(ma):
            verdict = "near"
        else:
            verdict = "outside"
        if verdict != "inside" and k in DOCUMENTED:
            verdict += " (documented, " + note + ")"
        elif verdict == "outside":
            outside.append(label)                                        # what --strict fails on
        L.append(f"| {label} | {fmt(ma, how)} ({fmt(min(a), how)} to {fmt(max(a), how)}) | "
                 f"{fmt(mb, how)} ({fmt(min(b), how)} to {fmt(max(b), how)}) | {ratio(ma, mb)} | {verdict} |")
    return L, outside


def busy_line(args, results):
    """Whether the run time rows can be trusted: they cannot when runs shared the machine."""
    loads = [m["load"] for pair in results.values() for m in pair if m.get("load") is not None]
    cores = os.cpu_count() or 1
    text = f"Load average when the runs started: {min(loads):.1f} to {max(loads):.1f} on {cores} cores" if loads else \
        "Load average: unknown on this platform"
    if args.jobs > 1 or (loads and max(loads) > cores / 2):
        text += (f"; {args.jobs} runs at once" if args.jobs > 1 else "") + \
            ". **The machine was busy: the run time rows are not to be trusted.**"
    return text


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--seeds", type=int, nargs="+", default=[1, 4, 7])
    ap.add_argument("--years", type=int, default=300)
    ap.add_argument("--width", type=int, default=480)
    ap.add_argument("--height", type=int, default=270)
    ap.add_argument("--rust-bin", type=Path, default=Path(os.environ.get("AGEFORGE_BIN", REPO / "target/release/ageforge")),
                    help="the built game (default: $AGEFORGE_BIN, else target/release/ageforge)")
    ap.add_argument("--out", type=Path, default=None,
                    help="a folder for the runs (default: realm_run/reference-check-<time>, which git ignores)")
    ap.add_argument("--reuse", action="store_true", help="read runs already finished in --out instead of refusing")
    ap.add_argument("--py-hashseed", type=int, default=0,
                    help="PYTHONHASHSEED for the Python world (default 0); another value is another, equally valid, world")
    ap.add_argument("--jobs", type=int, default=1, help="runs at once (default 1; more makes the wall clock rows unfair)")
    ap.add_argument("--timeout", type=int, default=3600, help="seconds allowed for one run of one engine")
    ap.add_argument("--strict", action="store_true",
                    help="exit 1 if a quantity is outside the Python spread with no documented reason")
    ap.add_argument("--python-child", metavar="DIR", help=argparse.SUPPRESS)
    args = ap.parse_args()
    if args.python_child:
        return python_child(args)
    args.out = (args.out or REPO / "realm_run" / f"reference-check-{time.strftime('%Y%m%d-%H%M%S')}").resolve()
    args.rust_bin = args.rust_bin.resolve()
    problems = preflight(args)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 2
    args.out.mkdir(parents=True, exist_ok=True)

    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        jobs = {(s, i): pool.submit(fn, args, s) for s in args.seeds for i, fn in enumerate((run_python, run_rust))}
        results = {s: (jobs[s, 0].result(), jobs[s, 1].result()) for s in args.seeds}

    first = next((results[s][0] for s in args.seeds if not results[s][0].get("error")), {})
    L = ["# Reference check: Python engine against Rust engine", "",
         f"- Seeds {', '.join(map(str, args.seeds))}; {args.years} years; {args.width} x {args.height}",
         f"- Python: `realm_of_ages.world.Realm`, PYTHONHASHSEED={first.get('hashseed', args.py_hashseed)}, "
         f"{first.get('versions', 'versions unknown')}, Rust extension `_core` "
         f"{'loaded' if first.get('rust_core') else 'not loaded (pure Python)'}",
         f"- Rust: `{args.rust_bin}` (rules version {results[args.seeds[0]][1].get('rules', '?')})",
         f"- Runs kept in `{args.out}`", f"- {busy_line(args, results)}", ""]
    failed, checks = [], []
    for s in args.seeds:
        py, rust = results[s]
        L += seed_table(s, args, py, rust) + [""]
        failed += [f"seed {s}, {side}: {m['error'].splitlines()[0]}" for side, m in (("Python", py), ("Rust", rust))
                   if m.get("error")]
        checks += self_checks(s, py, rust)
    table, outside = spread_table(args, results)
    L += table + ["", "## Notes", "", "n/c: cannot be compared. A dash: the engine printed no value (for the calibration "
                  "cohort, the world is younger than 132 years)."] + [f"- {n}: {text}" for n, text in NOTES.items()]
    L += ["", "## The tool's own cross-checks", ""]
    L += [f"- FAILED: {c}" for c in checks] or ["- all passed: each engine's chronicle counts equal its own counters "
                                               "(battles, sieges, naval battles, breakaways, famines, risings, "
                                               "bankruptcies, pandemics, forced loans), and every chronicle line was read"]
    if failed:
        L += ["", "## Engines that failed", ""] + [f"- {f}" for f in failed]
    print("\n".join(L))
    (args.out / "reference-check.md").write_text("\n".join(L) + "\n", encoding="utf-8")
    (args.out / "reference-check.json").write_text(json.dumps({str(s): {"python": results[s][0], "rust": results[s][1]}
                                                               for s in args.seeds}, indent=1), encoding="utf-8")
    if failed or checks:
        return 2
    if args.strict and outside:
        print(f"\nstrict: outside the Python spread with no documented reason: {', '.join(outside)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
