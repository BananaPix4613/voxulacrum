# Performance Baseline

**Status:** Living record. One section per minor version; earlier sections are
never edited, so figures stay comparable across releases (roadmap §7.4: "perf
baselines recorded and compared").
**Companions:** `roadmap.md` §7.3 (the budgets), `pre-phase-10-audit.md` §4.8–4.11
(the investigations these figures came from), `engine-design.md` §12.

---

## How to reproduce a reading

Getting this wrong invalidates the numbers, and it did once during 0.3.0 — see
"Measurement hazards" below.

### With the scripted benchmark (from M3)

Baselines and comparisons from M3 on are taken this way. A scenario in `bench/`
fixes the camera path, the input and the measured window, so a reading repeats.

1. **Conditions.** AC power, Windows Best performance mode, other heavy
   applications closed. Leave the machine alone while runs go: a run ignores the
   keyboard and mouse, but closing its window fails it.
2. **Build once, then start the built binary**, so no rebuild comes right before
   a run. The M3 baseline's one outlying S2 run followed a rebuild.

   ```
   cargo build --release -p voxulacrum-app --bin voxulacrum-app
   .\target\release\voxulacrum-app.exe --bench s1-rest-launch --runs 5
   ```

   `--bench` takes a file name in `bench/` without `.ron`, or a path to a `.ron`
   file. Append `--gpu low-power` for the integrated GPU.
3. **Five runs per scenario**, 30 s apart by default (`--cooldown <seconds>`).
   Each runs in its own process, from a freshly generated world.
4. **Compare medians, not runs.** The console table and
   `target\bench\<name>-runs.json` give each figure per run, its median and its
   spread. M3's gate compares the median of five runs with the baseline.
5. **Copy `target\bench` aside before the next set.** Every set rewrites
   `<name>.json` and `<name>-runs.json` there.

### From the Performance panel

For exploratory readings only: a panel reading is one second of one session,
not a baseline (hazard 5).

1. **Release build only.** `cargo run -p voxulacrum-app --bin voxulacrum-app --release`.
   The dev profile runs roughly 7× slower (0.3.0 measured 22 ms/frame against
   ~3 ms), so a debug reading is not a slow version of the truth, it is a
   different number entirely. Append `-- --gpu low-power` to run on the
   integrated GPU of a machine with two; the Performance panel's first line
   names the GPU every reading came from.
2. **Let the view settle for 15+ seconds.** `FrameTimings` aggregates over a
   one-second window, so a reading taken right after a camera move reports the
   *fill*, not the resting state.
3. **Confirm the engine is actually at rest** before reading: the job inspector
   should show `0/N threads busy` and the streaming panel `missing 0`,
   `in-flight 0`.
4. Read the Performance panel (F1 toggles the UI). It carries the per-stage
   figures, the job and streaming panels, and — from 0.4.0 — the
   generation-frontier sample, which has no other form.

   *Through 0.3.0 the same per-second figures were also written to the console.
   They were removed during 0.4.0: they published every second and drowned the
   log, and everything they carried is in the panel.*

**The metric that matters is `CPU worst`, not FPS or wall-clock frame time.**
Under `PresentMode::Fifo`, wall-clock frame time measures blocking and moves
*inversely* to engine cost — a faster engine waits longer in
`get_current_texture()`. `FrameTimings` reports CPU work as
`schedule span − present block` precisely so the budget is stated against work.

---

## 0.3.0 — Consolidation & Observability

**Measured:** 2026-07-28, branch `mc-revision`.

### Hardware and build

| | |
|---|---|
| Machine | Lenovo ThinkPad P16 Gen 3 |
| CPU | Intel Core Ultra 7 155H @ 1.40 GHz (engine detected 20 usable worker threads) |
| GPU | NVIDIA RTX 500 Ada Generation Laptop + Intel integrated |
| Memory | 32 GB DDR5 |
| Display | 1920×1200, ~60 Hz |
| OS | Windows 11 |
| Build | release: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1` |
| Present mode | `Fifo` (vsync) |

### §7.3 budget status

All figures at **radius 15 — the worst case inside the supported range** (see
below). Cost is monotonic in radius, so this bounds the whole range.

| Budget | Target | Measured | Status |
|---|---|---|---|
| Frame CPU, supported range | 16.6 ms sustained | **5.5 ms** at r=15 | **pass** — 3× margin |
| Recurring hitch > 4 ms | none without attributed cause | none; the reported ~28 ms at-rest hitch **did not exist** — it was a debug build plus a wall-clock metric that inverts under vsync | **pass** |
| Streaming fill after camera rest | < 2 s at any supported zoom | **177 ms for 111 chunks** at r=15 | **pass** — 11× margin |
| Memory: per-chunk resident budget | documented | **~7 KB CPU per resident chunk**, plus ~222 KB GPU per *meshed* chunk | **documented** |
| Memory: session growth | flat after warm-up | repeated round trips return CPU and GPU totals to the same range; session peak stops climbing | **pass** |
| Worst case at generation frontier | < 33 ms | **not separately measured** — frame cost during an active fill was not captured at rest-quality conditions | *open, carried to 0.4.0* |
| Frame CPU beyond the supported range | — | 31.4 ms at r=25 | over budget, and outside the range by design — see "Why the range stops at 15" |

**Reading the r=15 figures.** `render` reports a 14.49 ms stage mean against a
5.5 ms `CPU worst`, because the stage span includes the present block: roughly
11 ms of it is the CPU idling in `get_current_texture()` waiting for vsync with
5.5 ms of real work behind it. This is the clearest single illustration of why
the budget is stated against CPU work rather than frame time.

### Frame breakdown — radius 25, steady state (outside the supported range)

Recorded with `zoom_max` raised past its shipped value, so this is a diagnostic
reading rather than a baseline one. It is kept because it identifies *which*
stage grows with zoom, and therefore what LOD at 0.5.0 has to address.

4,388 resident chunks, 2,210 meshed, 1,465 visible, 4.6M triangles.

```
FPS 32   CPU worst 31.4 ms / 16.6 budget   Present mean 7.4 ms
stages mean/max ms:
  input   0.02 / 0.07
  sim     5.33 / 7.08
  mesh    0.99 / 2.55
  uniform 0.43 / 1.25
  render 24.25 / 29.89     ← 78 % of frame CPU
  post    0.01 / 0.01
```

**`render` dominates, and it is draw-call recording.** Terrain is drawn by three
passes — shadow, main scene, and the reflection pass — each issuing
`set_vertex_buffer` + `set_index_buffer` + `draw_indexed` per chunk, so ~1,465
visible chunks become ~4,400 chunk draws plus foliage and scatter, at roughly
5 µs each. The worker pool is idle (`0/20 busy`) and per-job costs are flat
across every radius measured, so generation, meshing and the scheduler are not
implicated.

**`sim` at 5.33 ms is ~4× its low-resident-set figure** (1.4 ms). Several systems
in that stage scan the whole resident set every frame with no bound —
`fluid_tick_system` sums `active.len()` across every chunk;
`param_change_detection_system` deep-clones and compares all of `EngineParams`.

### Supported zoom range — declared

**Streaming radius 6 to 15.** Enforced by the shipped camera limits: `zoom_min =
1.0`, `zoom_max = 100.0`, `initial_zoom = 40.0` (`params.rs`, `CameraParams`).
100.0 corresponds to just under radius 15, so **the engine as configured cannot
leave the supported range** — reaching wider radii requires raising `zoom_max` in
the params panel.

| | radius | note |
|---|---|---|
| Minimum | 6 | The camera can zoom in until roughly one chunk fills the view, but the streamed radius floors at 6 |
| Default on launch | 9 | `initial_zoom = 40.0` |
| **Maximum supported** | **15** | `zoom_max = 100.0` |

**Why the range stops at 15.** Not a performance limit — a legibility one. At
1920×1200, radius 15 is around the point where a voxel occupies a handful of
pixels; past it no fine detail is discernible, so rendering full voxel geometry
buys nothing. That is LOD territory, and LOD is §11 / 0.5.0. The engine still
*permits* wider zooms, and they are useful for diagnostics, but they are outside
what this version supports and outside what the budgets are stated against.

| radius | resident | visible | CPU worst | render mean | fill | verdict |
|---|---|---|---|---|---|---|
| **15** (max supported) | 1,220 | 342 / 486 meshed | **5.5 ms** | 14.49 ms (incl. ~11 ms present) | **177 ms / 111 chunks** | **pass** |
| 25 (diagnostic only) | 4,388 | 1,465 / 2,210 | 31.4 ms | 24.25 ms (incl. 7.4 ms present) | 8,704 ms / 2,619 chunks | unsupported |

Radius 15 bounds the range because frame and fill cost are both monotonic in
resident and visible chunk count, so no supported zoom is more expensive than the
row measured. The r=25 row is retained deliberately: it is the evidence for where
the range stops, and it is the measured input to decision D8.

### Job system

| kind | mean | notes |
|---|---|---|
| generate | 8.5–9.0 ms | flat across every radius measured |
| mesh | 3.5–4.9 ms | flat |
| chunk-io | — | no consumer; writes remain main-thread (~0.1 ms/chunk) |

Concurrency is one global budget of 20 dispatched by priority. The previous
static split reserved `usable/3` to generation, capping it at 4 threads while 10
sat reserved for meshing that was usually idle.

### Memory

Maximum zoom, 4,388 resident chunks:

```
29.9 MB CPU + 490.5 MB GPU     (2,396 of 4,388 chunks uniform — 55 %)
  voxel 15.6   detail 9.6   scatter 0.4   fluid 2.5   overrides 1.76   [MB]
```

**GPU mesh buffers are 16× the CPU footprint.** At a 32-byte `FaceVertex`, one
quad costs 152 bytes, so 490 MB is ≈ **3.4M quads / 6.8M triangles** across 2,210
meshed chunks — about 1,530 quads per chunk. That is one-quad-per-exposed-face:
design §10 specifies side and bottom faces as greedy-merged and drift 1.6 records
that as unimplemented.

**This is the first measured input to decision D8** (greedy meshing, due at 0.4.0
exit, to be decided "against measured triangle budgets"). It is also the same
root cause as the render finding — draw-call count and vertex volume are both
downstream of naive meshing, so D8 and the render cost are one decision.

Forward note for the 0.11.0 min-spec, whose audience is explicitly modest
hardware: 490 MB of mesh buffers at maximum zoom, or roughly 310 MB extrapolated
to mid-range, is a real constraint on a 2 GB card.

### Mesh disk cache

| | before 0.3.0 | after |
|---|---|---|
| Warm-run hit rate | 66 % | **100 %** |
| Stale (re-key) misses | ~1,400 | **0** |
| Warm-run total misses | 1,611 | **8** |

The key hashed the snapshot's edge and corner border cells, which are
load-order dependent and which the mesher never reads. Keying on interior plus
the six face planes — exactly the data meshing waits for — makes it load-order
independent by construction.

### Determinism

- Workspace suite: 281 tests green, including a slab-bearing generation test that
  fails loudly if the shipped world stops producing slabs, and scatter
  seed-derivation tests pinning world-absolute cell seeding from both directions.
- Headless CLI: 64 chunks generated twice **in parallel** and compared
  bit-for-bit, run in CI on every push. Parallel execution is the point — §12's
  determinism rules include "no thread-order-dependent generation."
- In-engine checker: regenerates resident chunks and diffs, reporting skips
  explicitly (chunks carrying overrides are not comparable).

---

## 0.4.0 — Worldgen Completeness & Authoring

*In progress. Sections are added as measurements are taken, and the comparison
against 0.3.0 — the first this project can make — is assembled at the close.*

### Generation frontier — pre-content baseline

**Measured:** 2026-07-31, branch `v0.4.0`, Phase 11 Substep 2. Same machine and
build profile as the 0.3.0 section above. **Taken deliberately before this
version's content lands**, so the post-content reading at Substep 30 has
something to compare against rather than standing alone.

This is the budget row 0.3.0 recorded as *not separately measured* and carried
forward. It was not measurable before this substep: `CPU worst` is a one-second
aggregate, a fill at the supported maximum radius lasts ~180 ms, so ~80 % of the
frames in that window are at-rest frames and the aggregate's maximum is usually
not a frontier frame at all. The sample below is conditioned on the streamed set
being unsatisfied (`missing > 0 || in_flight > 0`) and is session-scoped with an
explicit reset.

| # | Motion | CPU worst | over 33 ms | frames | CPU mean |
|---|---|---|---|---|---|
| 1 | Pan across unvisited terrain, default zoom (40) | 15.5 ms | 0 / 238 | 238 | 7.3 ms |
| 2 | Pan across unvisited terrain, max supported zoom (100 ≈ r=15) | **59.1 ms** | **17 / 701** | 701 | 13.8 ms |
| 3 | Single zoom-out, minimum → 100 | 15.1 ms | 0 / 74 | 74 | 8.2 ms |
| 4 | Cold-start fill, no reset | 15.7 ms | 0 / 21 | 21 | 10.2 ms |

**Verdict: the budget is breached, at the top of the supported range only.**
Three of four motions sit at less than half the 33 ms budget. Reading 2 breaches
it on 2.4 % of its frames.

**Worst-frame stage split, per motion (ms):**

```
        input   sim    mesh   uniform  render  post
  #1     0.0    1.7    12.5     0.0     1.4    0.0
  #2     0.0    4.7    42.4     0.3    12.0    0.0
  #3     0.0    1.2    12.5     0.0     4.1    0.0
  #4     0.0    4.3     8.6     0.1     2.9    0.0
```

**`mesh` owns the worst frame in every reading**, and in reading 2 it is 42.4 of
the 59.1 ms. Note that `FrameStage::Meshing` is not only meshing: it contains
`streaming_tick_system` (result drain and chunk insertion), `seam_smoothing_system`
(cross-chunk seam finalization, up to 16 chunks per frame), `job_pump_system`, and
`meshing_tick_system` (snapshot extraction, capped at `max_mesh_per_frame = 32`,
plus GPU buffer upload). The 0.3.0 figures show `mesh 0.99 / 2.55` at r=25, but
those were taken **at rest**, where three of those four systems have nothing to do.

**Observed by the author, and load-bearing for this version:** the frames over
budget occurred only in a region with more biome-border blending than usual;
before reaching it the worst frame never exceeded 25 ms. That matters because
this version adds biomes and zones, which increases exactly that condition — so
59.1 ms is a floor for what the post-content reading will show, not a ceiling.

### Attribution attempts, and why the first two failed

Substeps 2b and 2c split the stage, then split its dominant system. Three runs
of nominally the same motion:

| Run | CPU worst | over 33 ms | frames | worst frame's `stream` | worst frame's `upload` |
|---|---|---|---|---|---|
| 2 (initial) | 59.1 | 17 / 701 | 701 | — | — |
| 2b | 54.4 | 7 / 392 | 392 | **42.8** | 0.1 |
| 2c | 31.2 | **0 / 384** | 384 | 0.2 | **18.3** |

**The runs disagree, and the instrument is why.** `frontier_worst_stages` and
`frontier_worst_sub` snapshot the *single frame* that set the maximum. Which
frame that is varies between runs, and the two candidate spans are independently
bursty — `stream` spikes when a band of chunks evicts at once, `upload` spikes
when many meshes complete at once, and the two need not coincide. A one-frame
snapshot is a sample of size one for an attribution question. Run 2c also never
breached the budget, so its "worst frame" is not the same kind of event as run
2b's at all.

A second confounder: the motion is not reproducible. The breach was observed
only in a blend-heavy region, and whether a given pan reaches one is incidental.

**Corrected instrument (Substep 2d):** per-span maximum *and* mean across every
frontier frame, rather than one frame's split. "Which span reaches the highest
peak" and "which span holds the most time" are then separate, answerable
questions, and a single unlucky frame cannot decide either.

### Attributed — Substep 2d, 3-minute run, 2,919 frontier frames

```
CPU worst 118.2 ms / 33.0 budget — 38 of 2919 frames over    CPU mean 13.7 ms
worst frame:  input 0.0  sim 2.6  mesh 111.1  uniform 0.1  render 4.6  post 0.0

span        mean     max      (all frontier frames)
  stream      0.64  104.08
  seam        0.36   12.40
  upload      4.29   35.44
  pump        0.50   14.80
    drain       0.01    4.78
    submit      0.05    8.27
    scan        0.05    2.66
    unload      0.50  103.38
```

**Two separate phenomena, not one.**

**A — `upload` is the sustained cost.** Mean 4.29 ms, the largest of any span and
~31 % of the 13.7 ms frontier CPU mean; peak 35.44 ms. This is
`meshing_tick_system`: 34³ snapshot extraction bounded by
`max_mesh_per_frame = 32`, plus GPU buffer upload for completed meshes. It is
what a frontier frame *normally* costs, and it is the reason frontier mean CPU
(13.7 ms) is roughly double the at-rest figure.

**B — `unload` is the spike.** Mean 0.50 ms but peak **103.38 ms**, and it
accounts for essentially all of `stream`'s 104.08 ms peak, which in turn is
essentially all of the 111.1 ms `mesh` on the worst frame. Rare (mean two orders
of magnitude below peak) and enormous. This is the eviction phase: the unload
scan, `save_chunk_on_unload` (zstd + SQLite, **on the main thread**), and
`EvictChunk` through the door.

**Closed as causes:** `drain` (0.01 mean / 4.78 max), `submit` (0.05 / 8.27),
`scan` (0.05 / 2.66), `seam` (0.36 / 12.40), `pump` (0.50 / 14.80). None is
capable of the observed worst frame.

**One question the split does not answer.** Within `unload`, the per-chunk save
and the eviction itself (hash removal, GPU mesh buffer release) are not
separated. The save is the strongly-favoured mechanism — it is the only part
doing real work per chunk, and it is documented main-thread — but it is not
isolated by measurement.

**Consequence for a recorded deferral.** `jobs.rs:10–15` defers moving chunk I/O
off the main thread to 0.6.0, with the named trigger *"or any measurement showing
writes above ~1 ms."* A 103 ms main-thread eviction phase is past that trigger by
two orders of magnitude. Whether to act on it at 0.4.0 is a scope decision, not
an implementation one.

### Mitigated — Substep 2e, unload bounded by time

`StreamingParams::unload_budget_ms` (default 4.0 ms, §7.3's hitch line) bounds
the unload phase, with at least one eviction per frame guaranteed so a single
expensive chunk cannot stall eviction. A *time* budget rather than a chunk count
because per-chunk cost scales with override-bucket size, which is what differed
between regions. Chunks not evicted are reconsidered next frame.

Same 3-minute motion, 2,989 frontier frames:

```
CPU worst 62.6 ms / 33.0 budget — 15 of 2989 frames over    CPU mean 12.9 ms
worst frame:  input 0.0  sim 3.6  mesh 33.2  uniform 0.2  render 26.1  post 0.0

span        mean     max
  stream      0.18    9.16      (was 0.64 / 104.08)
  seam        0.16   11.28
  upload      3.91   45.92      (was 4.29 / 35.44)
  pump        0.50   13.18
    drain       0.01    2.18
    submit      0.05    8.96
    scan        0.05    0.92
    unload      0.05    7.09      (was 0.50 / 103.38)
```

**The targeted spike is gone.** `unload` peak fell 15×, `stream` peak 11×, worst
frame 118.2 → 62.6 ms, breaching frames 1.3 % → 0.5 %.

**The residency trade is benign.** During a sustained pan: `resident 1336`
against `wanted 1220` — one band of excess, stable rather than growing, returning
to the same figure at rest. Memory 13.3 MB CPU / 142.8 MB GPU against a session
peak of 14.4 / 150.5, i.e. flat. Fill unaffected at 153–289 ms for 116 chunks
against a 2,000 ms budget.

*(Minor: the streaming panel's `evicted` total was quoted as 24.0K mid-run and
23.2K at the end. That counter is `+=` only and cannot decrease, so one reading
is misattributed rather than the counter being wrong. Worth a glance if it
recurs; not pursued.)*

### Post-content — the first 0.3.0 → 0.4.0 comparison

**Measured** after Substep 11 authored the reference world's first wave: three
biomes across two zones, one below sea level, one carving caves through
`StandardCaveNoise`. Same machine and build profile. Radius 14 (max supported).

Two readings: **A** at rest after the startup fill (1.2 K generate samples), **B**
after a three-minute pan across both zones (10.6 K samples). B is the
representative one for per-job costs; A's sample is mostly the startup fill.

| | 0.3.0 | 0.4.0 (B) | change |
|---|---|---|---|
| `generate` mean | 8.5–9.0 ms (flat) | **9.3 ms** (max 73.9) | +4 % |
| `mesh` mean | 3.5–4.9 ms (flat) | **16.3 ms** (max 137.7) | **≈ 3.5×** |
| Fill after camera rest | 177 ms / 111 chunks | **286 ms / 116 chunks** | +54 % per chunk |
| Frame CPU worst, at rest | 5.5 ms | **4.1 ms** | better |
| Fluid layer, resident | 2.5 MB *(at r=25)* | **25.6 MB** *(at r=14)* | ≈10× at half the radius |
| CPU resident total | 29.9 MB *(r=25)* | 37.1 MB, peak 37.9 *(r=14)* | — |
| GPU mesh buffers | 490 MB *(r=25)* | 140.7 MB, peak 189.5 *(r=14)* | not directly comparable |

**The headline is that generation barely moved and meshing tripled.** Three
biomes, a second zone evaluated per chunk, and the first 3D noise in shipped
content — Worley plus a ridged fractal, per voxel — together cost about 4 % on
`generate` mean. Caves cost 3.5× on `mesh`, because a carved chunk has far more
exposed faces than a solid one. Fill absorbed both and still holds a 7× margin
against the 2 s budget.

`generate` max at 73.9 ms is worth noting against a 9.3 ms mean: the expensive
chunks are almost certainly those on a zone border, where `composite_terrain`
evaluates a layer for every present *and fade-neighbouring* biome.

### Two recorded items whose triggers fired

Both were carried out of 0.3.0 with explicit conditions. Both conditions are now
met, by this version's content rather than by any change to the systems involved.

**1. The `sim` stage.** `post-phase-10-audit.md` §4: *"`sim` stage scans the
resident set unbounded each frame … in scope whenever `sim` approaches its share
of budget."* Reading B's worst frontier frame is `sim 23.7 ms` — against 3.6 ms
in the equivalent pre-content reading, and against a 1.24 ms mean at rest. The
mechanism is not in doubt in kind: the ocean biome grew the resident fluid layer
tenfold, and `fluid_tick_system` sums `active.len()` across every chunk.

**2. The `post` stage.** Main stage table, reading B: `post 0.51 mean / 30.21
max`. `post` holds regeneration polling and the persistence autosave, and
regeneration is idle unless triggered. `engine-design.md` §9 records fluid
persistence as a full-field snapshot — *"serializes hundreds of untouched
generated cells per straddle chunk"* — and the ocean has made "straddle chunk"
the common case.

Neither is attributed below stage granularity yet, and neither is being optimised
on suspicion. Substep 12b instruments both.

**Frontier, for comparison with the pre-content reading:**

```
                      pre-content (2e)      post-content (B)
CPU worst             62.6 ms               52.4 ms
frames over 33 ms     15 / 2989  (0.5 %)    15 / 580   (2.6 %)
upload  mean/max      3.91 / 45.92          6.77 / 29.10
stream  mean/max      0.18 /  9.16          0.22 /  8.98
unload  mean/max      0.05 /  7.09          0.08 /  8.53
```

The worst frame fell, the *rate* of breaching frames rose five-fold, and the
composition changed: the pre-content worst frame was `mesh + render`, this one is
`sim 23.7 + mesh 19.0 + render 9.6`. `upload`'s mean rose with the extra geometry
caves produce — which is more evidence for **D8**, on a world that now has the
content D8 is meant to be decided against.

### The residual breach is D8's, and is recorded as an input to it

What remains after 2e is a different frame. The worst frame is now
`mesh 33.2 + render 26.1`, where `render` was 4.6 ms before — and `upload`'s peak
*rose* (35.44 → 45.92) rather than falling. Both spans are quad-volume and
buffer-churn costs: `upload` extracts 34³ snapshots and creates GPU buffers,
`render` records per-chunk draw calls across three terrain passes. The 0.3.0
section already identifies both as one root cause and assigns them to **D8**.

This changes what D8 is deciding against. Previously the evidence was 490 MB of
mesh buffers and 24.25 ms of `render` at **r=25, outside the supported range** —
easy to discount as a diagnostic-only reading. The frontier data is inside the
supported range: at r≈14, 0.5 % of frontier frames exceed the 33 ms budget, with
the cost in exactly the two spans greedy meshing would reduce.

**The frontier investigation is closed here.** Measured (Substep 2), attributed
(2b–2d), mitigated where the cause was independent (2e). The remainder is not a
streaming defect and is not fixed by bounding a phase; it is the meshing
strategy, and it is decided — not implemented — at this version's exit.

---

## M2 — Integrated-GPU baseline

**Measured:** 2026-10-20, branch `perf/integrated-gpu-baseline` (T2, #85),
commit `cd49769`. The first reading on the minimum-spec graphics roadmap §7.3
declares: the development laptop's integrated GPU, selected with
`--gpu low-power`, beside the discrete GPU from the same build.

### Hardware and build

| | |
|---|---|
| Machine | Lenovo ThinkPad P16 Gen 3, as in 0.3.0 |
| CPU | Intel Core Ultra 7 155H (20 usable worker threads) |
| Discrete GPU | NVIDIA RTX 500 Ada Generation Laptop GPU, Vulkan (the default) |
| Integrated GPU | Intel(R) Graphics as wgpu names it, the 155H's own, Vulkan (`--gpu low-power`) |
| Window | 1280×720, the launch size; display 60 Hz |
| Power | Windows Balanced power mode |
| Build | release: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1` |
| Present mode | `Fifo` (vsync) |
| World | the sandbox package from launch; no camera movement but zoom |

### Readings at rest

One reading per column, each taken after 15+ seconds with `0/20 threads busy`,
`missing 0` and `in-flight 0`. r=9 is the launch zoom; r=14 is `zoom_max`, the
widest supported radius. The r=9 fill is the startup fill; the r=14 fill is the
zoom-out from r=9.

| | discrete, r=9 | integrated, r=9 | discrete, r=14 | integrated, r=14 |
|---|---|---|---|---|
| FPS | 62 | 61 | 60 | **31** |
| CPU worst | 8.2 ms | 7.5 ms | 10.7 ms | 15.7 ms |
| Present mean | 10.7 ms | 11.0 ms | 9.3 ms | **20.0 ms** |
| Wall worst | 50.9 ms | 19.0 ms | 33.2 ms | 35.8 ms |
| `render` mean / max | 12.92 / 47.84 | 13.36 / 15.14 | 13.38 / 29.23 | 27.79 / 32.54 |
| `sim` mean / max | 3.19 / 5.90 | 2.89 / 5.00 | 2.90 / 4.26 | 3.63 / 5.36 |
| Resident chunks | 420 | 420 | 1,220 | 1,220 |
| Chunks visible / total | 67 / 124 | 67 / 124 | 283 / 412 | 283 / 412 |
| Triangles | 315.7 K | 315.7 K | 1.3 M | 1.3 M |
| Fill | 1,143 ms / 248 chunks | 1,117 ms / 248 chunks | **3,383 ms / 641 chunks** | **3,372 ms / 585 chunks** |
| Frontier CPU worst | 38.5 ms (1 of 68 over) | 42.9 ms (1 of 65) | 45.4 ms (5 of 322) | **98.3 ms (20 of 238)** |
| Frontier worst frame | `mesh 11.1 + render 25.4` | `mesh 26.7 + render 22.0` | `mesh 23.6 + render 18.9` | `mesh 32.6 + render 62.7` |
| Memory | 5.8 MB CPU + 37.7 MB GPU | same | 27.6 MB CPU + 120.9 MB GPU | same |

**At the launch zoom the integrated GPU keeps up.** Both GPUs hold vsync, CPU
work is under half the budget, and the ~11 ms present mean on both is the CPU
idling for vblank, not waiting on the GPU.

**At the widest supported zoom the integrated GPU is the limit.** It drops to
31 fps with a 20.0 ms present mean in a ~32 ms frame: the CPU finishes its work
and waits for the GPU. Under `Fifo` a frame that misses one vblank waits for
the next, so 31 fps says only that the integrated GPU's frame takes between
16.7 and 33.3 ms. Nothing in this build measures where in that range it falls.

**CPU work also rises on the integrated GPU at r=14, unattributed.** CPU worst
is 15.7 ms against 10.7, and `render` minus the present block is ~7.8 ms against
~4.1. Two plausible causes are the Intel driver's draw-recording cost, and the
CPU and the integrated GPU sharing one package power budget under Balanced
mode. Neither is tested.

**Two breaches are not the integrated GPU's.** Fill at r=14 takes 3.4 s for
~600 chunks on both GPUs, so it is generation-bound. The frontier breaches 33 ms
on both, as recorded in 0.4.0. Its worst frame is the one place the integrated
GPU makes things clearly worse: `render 62.7 ms` against 18.9.

### §7.3 budget status on the integrated GPU

Tracked, not gating until M5.

| Budget | Target | Integrated GPU | Status |
|---|---|---|---|
| Minimum spec frame rate | 30 fps at reduced settings | 61 fps at r=9, 31 fps at r=14, at default settings | **meets it at r=14 with no margin**; reduced settings don't exist yet (V2) |
| Frame CPU | 16.6 ms | 15.7 ms at r=14 | pass, 6 % margin |
| Streaming fill | < 2 s after camera rest | 3.4 s at r=14 | **breach**, on both GPUs |
| Frontier worst | < 33 ms | 98.3 ms at r=14 | **breach**, on both GPUs; 2× worse here |

### Not compared with 0.4.0

The jobs panel read `generate` 60–79 ms mean here, against 0.4.0's 9.3 ms, and
the fills above are far slower per chunk than 0.4.0's 286 ms for 116 chunks.
These readings are startup fills and a single zoom-out, the kind 0.4.0 calls
reading **A** and does not treat as representative. 0.4.0's figures are reading
**B**, taken after a three-minute pan. A reading B on the current sandbox comes
before calling the difference a regression.

### Carried forward

- **GPU time.** Under `Fifo` the panel can only bound the GPU's frame time. GPU
  timestamp queries, shown beside `CPU worst`, would measure it.
- **A reading B on the current sandbox**, to settle whether `generate` and fill
  regressed since 0.4.0, or whether this section only caught startup costs.
- **The integrated GPU's extra CPU work** at r=14, once GPU time can be
  separated from it.

---

## M3 — CPU baseline

**Measured:** 2026-10-21, branch `perf/scripted-benchmark` (T4, #91), commit
`d025a6a`. This is the baseline M3's exit gate compares singleplayer against:
v0.5.0 behavior, measured before any R2 or R4 code merges. Every reading comes
from `--bench`, not from the Performance panel.

### Conditions

| | |
|---|---|
| Machine | Lenovo ThinkPad P16 Gen 3, as in 0.3.0 |
| CPU | Intel Core Ultra 7 155H (20 usable worker threads) |
| Discrete GPU | NVIDIA RTX 500 Ada Generation Laptop GPU, Vulkan (the default) |
| Integrated GPU | Intel(R) Graphics, Vulkan (`--gpu low-power`) |
| Window | 1280×720, not resizable during a run; display 60 Hz |
| Power | AC, Windows Best performance mode (Balanced only where stated) |
| Build | release: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1` |
| Toolchain | Rust 1.92.0, pinned by `rust-toolchain.toml` |
| Present mode | `Fifo` (vsync) |
| World | the sandbox package, regenerated in `saves/bench` for every run; engine default parameters; mesh cache off |
| Runs | 5 per scenario on the discrete GPU, 3 on the integrated; each run its own process, 30 s apart |

### Scenarios

| | File | What it measures |
|---|---|---|
| S1 | `bench/s1-rest-launch.ron` | 60 s at rest at the launch zoom (r=9), after the fill and 15 s of settling |
| S2 | `bench/s2-rest-r14.ron` | The same at r=14, the widest supported zoom |
| S3 | `bench/s3-pan-r14.ron` | Four 300-unit pans east across both zones at r=14, 12 units/s, each followed by a stop that waits for the fill. Serves as reading B |
| S4 | `bench/s4-play.ron` | One fluid pour, then Play: a 119 s walk with a break or place every 0.5 s |

### Baseline: discrete GPU, median of five runs

Spread is `(max - min) / median` across the runs.

| | S1 | S2 | S3 | S4 |
|---|---|---|---|---|
| Frame CPU mean | **2.12 ms** (5.5%) | **3.01 ms** (55.0%) | **5.16 ms** (2.7%) | **2.70 ms** (9.7%) |
| Frame CPU p95 | 2.78 ms (4.7%) | 3.98 ms (95.2%) | 14.92 ms (2.6%) | 6.45 ms (40.6%) |
| Frame CPU max | 27.45 ms (24.4%) | 106.64 ms (12.1%) | 141.95 ms (14.3%) | 46.09 ms (61.8%) |
| Process CPU | 0.14 s/s (42.7%) | 0.25 s/s (52.5%) | 3.11 s/s (3.4%) | 0.49 s/s (98.5%) |
| `generate` mean | | | 84.69 ms (1.5%) | 74.47 ms (14.9%) |
| `mesh` mean | | | 0.51 ms (5.1%) | 0.46 ms (19.4%) |
| Fill mean | | | 640.16 ms (0.9%) | 448.28 ms (3.9%) |

Per run, frame CPU mean, in ms:

```
S1   2.13  2.11  2.12  2.10  2.21
S2   4.60  3.01  3.01  2.98  2.95
S3   5.10  5.24  5.16  5.14  5.21
S4   2.69  2.95  2.69  2.74  2.70
```

**Most of the large spreads come from one run each.** S2's run 1 read
4.60 ms against 2.95–3.01 ms for the other four; it started right after
`cargo run` rebuilt the binary, which is a plausible cause but untested. S1's
run 5 read 2.21 ms against 2.10–2.13 ms. The maxima are single frames and spread
as single frames do. Process CPU at rest is a fraction of one core, so small
absolute changes are large relative ones.

Only the console tables of these runs were kept: their results files were
overwritten by the integrated-GPU set before being copied. Per-run detail (fill
sizes, S4's `walked`) comes from the integrated runs below, where it is the
same path.

### S1's spread is over 2%; a revised comparison method is proposed

The issue asks for S1's run-to-run spread under 2%. On frame CPU mean it is
5.5%, set by run 5 alone; the other four span 1.4%. A spread measured as the
range of five runs is decided by the single worst run, so it will keep
failing on runs that are otherwise steady. **Proposed, for agreement before R5
closes:**

1. The gate compares the **median of five runs** of frame CPU mean against the
   baseline median above, never a single run.
2. Spread is reported as the **median absolute deviation** over the median.
   Frame CPU mean on that measure: S1 0.5%, S2 1.0%, S3 1.0%, S4 0.4%.
3. Runs start from the built binary (`target\release\voxulacrum-app.exe`) so
   that no rebuild precedes a run.

### Integrated GPU: median of three runs

Reported, not gating.

| | S1 | S2 | S3 | S4 |
|---|---|---|---|---|
| Frame CPU mean | 2.86 ms (1.9%) | 11.49 ms (1.6%) | 14.65 ms (2.1%) | 3.88 ms (3.9%) |
| Frame CPU p95 | 3.62 ms (2.1%) | 32.98 ms (1.3%) | 42.56 ms (2.3%) | 8.51 ms (6.0%) |
| Frame CPU max | 34.51 ms (10.4%) | 142.35 ms (10.2%) | 167.75 ms (4.2%) | 89.66 ms (11.7%) |
| Process CPU | 0.21 s/s (1.7%) | 0.22 s/s (15.3%) | 2.85 s/s (0.4%) | 0.52 s/s (3.2%) |
| `generate` mean | | | 114.82 ms (0.7%) | 104.76 ms (2.7%) |
| `mesh` mean | | | 1.22 ms (11.5%) | 0.81 ms (19.5%) |
| Fill mean | | | 956.61 ms (0.8%) | 706.25 ms (9.8%) |

S2 records about 1,870 frames in 60 s, i.e. 31 fps, as M2 found. S3 holds
about 32 fps across its pans.

**CPU-only work is slower while the integrated GPU renders.** `generate` runs
on worker threads and never touches the GPU, yet its mean is 114.8 ms here
against 84.7 ms on the discrete GPU, and fill is 957 ms against 640 ms. This
supports, without proving, M2's untested explanation for the integrated GPU's
extra CPU work: the CPU and the integrated GPU share one package power budget.

### S3 beside 0.4.0's reading B

| | 0.4.0, reading B | M3 baseline, S3 |
|---|---|---|
| `generate` mean | 9.3 ms | **84.7 ms** |
| `mesh` mean | 16.3 ms | **0.51 ms** |
| Fill | 286 ms for 116 chunks, one fill after the camera stopped | 640 ms mean over every fill in the window, about 100 chunks each |

The two fill figures are not like for like. Reading B is one fill after a stop;
S3 records every fill, including the many that complete while the camera is
still moving. The chunks per fill are the integrated runs' median, which take
the same path.

**`generate`: about 9× reading B, and unchanged since 0.4.1.** The job mean
measures execution only, not time in the queue, and that definition has not
changed since 0.4.0. Run on one thread, `--verify-generation 128` takes
77.6 ms per generation on v0.4.1 and 68.9 ms on this build, and both produce
aggregate hash `0xa8ea564c2743e2d8`: the same world at the same cost. (The
per-generation figure includes air chunks and startup, so it compares builds,
not chunks.) The increase therefore happened inside 0.4.0, after reading B was
taken following Substep 11 and before the release. It was not narrowed
further: v0.4.0 depends on `fastnoise2`, which needs a native toolchain to
build. It is not an M2 or M3 regression, and it does not affect M3's gate,
which compares against this baseline.

**`mesh`: about 30× below reading B.** A decrease, so not a regression, and not
attributed.

### 0.4.0's 4.1 ms and M2's 10.7 ms at r=14 at rest

| | 0.4.0, panel | M2, panel, Balanced | S2, Best performance, median of 5 | S2, Balanced, median of 3 |
|---|---|---|---|---|
| Frame CPU | 4.1 ms worst | 10.7 ms worst | mean 3.01, p95 3.98, max 106.64 ms | mean 3.08, p95 4.11, max 110.67 ms |
| `sim` mean | 1.24 ms | 2.90 ms | not kept | 1.22–1.35 ms |

**Shown to come from measurement conditions, not code.** Power mode is not the
cause: Balanced and Best performance differ by 2–3% on every figure, inside
the run-to-run noise. The instrument is. Every S2 run holds frames over 100 ms
at rest, against a p95 near 4 ms. The panel's `CPU worst` is the maximum of a
single second, so it reads near the p95 when no spike falls in that second and
anything up to ~110 ms when one does. 0.4.0's 4.1 ms and M2's 10.7 ms are two
samples of the same distribution.

`sim` on this build matches 0.4.0. M2's 2.90 ms was read on `saves/default`, an
established world, where a benchmark starts from a fresh one; that is the
likely cause, untested.

### Interim reading after R4's render world

`27b8ac8`, on `feat/render-world`: R3a, R2 and R4's render world have landed
since the baseline, and R4's crate step has not. S1 and S3 only, taken early
because R5's 5% gate leaves little room. Conditions as above: discrete GPU, five
runs 30 s apart, each started from the built binary. Spread is the harness's
`(max - min) / median`, as in the baseline.

| | Baseline | This build | Ratio | Gate |
|---|---|---|---|---|
| S1 frame CPU mean | 2.12 ms | **2.14 ms** (2.1%) | 1.009× | ≤ 1.05×, passes |
| S1 frame CPU p95 | 2.78 ms | 2.75 ms (3.1%) | 0.989× | |
| S1 frame CPU max | 27.45 ms | 31.92 ms (21.4%) | 1.163× | |
| S1 process CPU | 0.14 s/s | 0.17 s/s (19.4%) | 1.21× | |
| S3 frame CPU mean | 5.16 ms | **5.53 ms** (4.3%) | **1.072×** | |
| S3 frame CPU p95 | 14.92 ms | **15.33 ms** (4.1%) | 1.027× | ≤ 1.10×, passes |
| S3 frame CPU max | 141.95 ms | 149.13 ms (21.7%) | 1.051× | |
| S3 process CPU | 3.11 s/s | 3.11 s/s (3.3%) | 1.00× | |
| S3 `generate` mean | 84.69 ms | 84.66 ms (2.6%) | 1.00× | |
| S3 `mesh` mean | 0.51 ms | 0.53 ms (6.0%) | 1.04× | |
| S3 fill mean | 640.16 ms | 638.99 ms (2.3%) | 0.998× | |

Per run, frame CPU mean, in ms:

```
S1   2.16  2.11  2.15  2.13  2.14
S3   5.50  5.53  5.53  5.51  5.74
```

**At rest, the render world costs almost nothing.** S1's mean is up 0.02 ms,
which bounds the fixed per-frame cost of extract (the parameter clone, the queue
moves) and of running a second schedule.

**While streaming, the main thread spends about 0.37 ms more a frame.** S3's
worker-side figures (`generate`, `mesh`, fill, process CPU) match the baseline,
so the added time is on the main thread, and it appears only while chunks
arrive. It is not attributed: five items landed since the baseline, and no
reading was taken between them. S3's gate is on p95, which passes; the 7.2% is
above the 5% that S1, S2 and S4 are held to on their means.

S3's run 5 is the highest on every figure, including `generate` and fill, which
run on worker threads; that points at the machine rather than the build, and the
median absorbs it.

The stage `uniform` is named `extract` from R4 on, in the panel and in
`stage_mean_ms`; the readings in earlier sections keep the old name.

### Reading after R6's observer residency

Branch `feat/observer-streaming` (R6, #22): residency is computed from
observers and runs in the tick's residency phase, at 30 Hz, with seam
finalization; the client meshes from the change feed. Discrete GPU, runs started
from the built binary. S3 was taken before the branch's last commit, the
residency pass at setup, which changes only the first frames.

**The same chunks load.** R6's done-when compares the counts at the launch zoom
and at r=14 with the build before. Before: one run each on the branch's base,
`35bef22`. After: every run below.

| | `load_radius` | `resident_chunks` | `chunks_meshed` | `triangles` | `draws` |
|---|---|---|---|---|---|
| S1 before | 9 | 420 | 124 | 315,632 | |
| S1 after, five runs | 9 | 420 | 124 | 315,632 (one run 315,630) | 1,037 |
| S2 before | 14 | 1,220 | 412 | 1,252,794 | |
| S2 after, one run | 14 | 1,220 | 412 | 1,252,794 | |
| S3 after R4, run 1 | 14 | 1,376 | 546 | 1,368,728 | |
| S3 after, five runs | 14 | 1,376 | 546 | 1,368,726–1,368,742 | 4,060 |

S1's two-triangle run and S3's spread of 16 triangles are the run-to-run
variance T10 (#122) is open for, as S2's was in R4. Before the setup pass, S1
read 124–126 meshed chunks across five runs: the client meshed chunks against
the part of the fixed startup block that the first tick then evicted. One
residency pass before the first frame removed it.

**Median of five runs, against the M3 baseline:**

| | Baseline | After R4 | After R6 | Ratio to baseline |
|---|---|---|---|---|
| S1 frame CPU mean | 2.12 ms | 2.14 ms | **2.15 ms** (30.6%) | 1.015× |
| S1 frame CPU p95 | 2.78 ms | 2.75 ms | 2.79 ms (64.5%) | 1.003× |
| S1 frame CPU max | 27.45 ms | 31.92 ms | 30.01 ms | 1.093× |
| S1 process CPU | 0.14 s/s | 0.17 s/s | 0.17 s/s | 1.21× |
| S3 frame CPU mean | 5.16 ms | 5.53 ms | **5.59 ms** (15.1%) | 1.083× |
| S3 frame CPU p95 | 14.92 ms | 15.33 ms | **13.87 ms** (12.9%) | 0.930× |
| S3 frame CPU max | 141.95 ms | 149.13 ms | 147.84 ms | 1.041× |
| S3 process CPU | 3.11 s/s | 3.11 s/s | 3.08 s/s | 0.99× |
| S3 `generate` mean | 84.69 ms | 84.66 ms | 82.25 ms | 0.97× |
| S3 `mesh` mean | 0.51 ms | 0.53 ms | 0.57 ms | 1.12× |
| **S3 fill mean** | 640.16 ms | 638.99 ms | **669.76 ms** (8.1%) | 1.046× |

Per run, frame CPU mean, in ms:

```
S1   2.37  2.76  2.10  2.15  2.12
S3   5.48  5.63  5.59  6.26  5.41
```

**Fill is about 30 ms later a settle.** A generated chunk now becomes resident
at a tick boundary rather than the next frame, and its seam finalization and
first mesh follow from there; half a tick alone is about 17 ms. Every settle in
every run is inside the 2 s budget.

**Residency moved from `mesh` to `sim`, and costs a little less.** In S3, `mesh`
fell from 1.29 to 0.98 ms and `sim` rose from 1.53 to 1.63 ms, so the two
together fell from 2.82 to 2.61 ms; at rest in S1, `mesh` fell from 0.046 to
0.020 ms and `sim` in the three steadiest runs reads 1.24–1.27 ms against R4's
1.23 ms. S3's p95 fell 7%, since streaming work now lands at 30 Hz instead of
every frame. S3's mean is a little above R4's reading; the rise since the
baseline is T12's (#124).

**The fill clock restarts on any change of an observer's area**, where it
restarted on a change of the camera's chunk or zoom before. A rotation or a
change of camera height now restarts it too. S1, S2 and S3 hold rotation and
height still, so their fills compare; S4's walk changes height, so its fill
figures may not, and S4 has not been read since the baseline (T12).

S1's run 2 and S3's run 4 are the highest on every figure, including stages R6
does not touch (`extract`) and work on the worker threads (`generate`), so they
point at the machine; the medians absorb them. Two earlier sets were discarded
under hazard 6 below.

### Attributing the rise since the baseline (T12)

T12 (#124) was opened for S3's mean, 7.2% over the baseline after R4 and 8.3%
after R6. Its first reading, R5a's "before" on `22d07b4` (`master` with R3b
merged, R6 included) plus R5a's edit-latency probe, found S4 further out: frame
CPU mean 3.85 ms against 2.70 (1.42×) and p95 11.78 ms against 6.45, over R5's
5% gate on means.

Discrete GPU, on mains power, each run started from the built binary.

**S4 by commit, median of three runs:**

| | Baseline, five runs | `ac6043b`: R2, before R4 | `35bef22`: R4, before R6 | `22d07b4`: R6 and R3b |
|---|---|---|---|---|
| Frame CPU mean | 2.70 ms | 2.77 ms (1.9%) | 3.29 ms (13.1%) | **3.85 ms** (2.9%) |
| Frame CPU p95 | 6.45 ms | 6.07 ms | 6.81 ms | **11.78 ms** |
| `sim` stage | | 1.57 ms | 1.70 ms | 1.71 ms |
| `mesh` stage | | 0.21 ms | 0.45 ms | **1.09 ms** |
| `uniform`, then `extract` | | 0.03 ms | 0.18 ms | 0.15 ms |
| `resident_chunks` | | 420 | 420 | **430** |
| `chunks_meshed` | | 151–152 | 156 | 166 |

R4 added about 0.5 ms, across `mesh`, `extract` and `sim`. R6 added about
0.56 ms, all of it in `mesh`, doubled p95, and kept 10 more chunks resident.
`35bef22`'s run 2 (3.50 ms) is high on `generate` too, so it is the machine; the
median absorbs it. `uniform` became `extract` in R4 and does different work, so
that row compares only loosely across R4.

**S3 at `ac6043b`, five runs:** frame CPU mean 5.46 ms (12.3%), p95 14.98 ms,
against the baseline's 5.16 and 14.92. Per run: 6.02, 5.87, 5.44, 5.46, 5.35.
The first two are high on `generate` too (88.9 and 86.6 ms against 82.8–83.0),
which is hazard 6. Even the last three put most of S3's rise before R4, not in
R4's render world or R6's residency.

**Sub-spans.** To split the `mesh` stage, T12 times each of its systems:
`interest` (the local observer's area), `feed` (draining the change feed) and
`builds` (foliage and water built for each newly meshed chunk) are new, and
`upload` now covers only the mesher's own tick. Results carry each sub-span's
mean over the window as `sub_mean_ms`. On `aa6b64c` (`22d07b4` with the timers),
S4's `mesh` stage of 1.089 ms is 0.927 `fluid`, 0.106 `builds`, 0.045 `upload`
and 0.003 `pump`; the rest read zero. `fluid` here is the water surfaces
`chunk_change_system` rebuilds from the change feed, each changed chunk with its
four horizontal neighbors. So R6's share was water, and the next section traces
it to water that never settled and records F20's fix.

### S4 after F20's spread depth

T12 (#124) traced S4's rise since the baseline to the water S4 pours before its
walk: it never settled. On open ground a puddle's edge spilled onto empty
ground on every fluid step and the spills too small to keep were deleted, so
the puddle stayed active until it had leaked away, and since R6 the chunks
holding active water stay resident. F20 (#131) stops a cell holding less than
1/16 of a full cell from spilling sideways, so a puddle stops at a finite edge
and settles.

Three runs each, discrete GPU, on mains power, each started from the built
binary. **Before**: `aa6b64c` on `perf/attribute-frame-cpu`, which is `master`
with T12's sub-span timers. **Without the pour**: the same build, running S4
with its `Press(PourWater)` step removed. **After**: `aff3778` on
`fix/water-spread-depth`, which is `master` with F20.

| | Baseline | Before | Without the pour | After F20 | After, ratio to baseline |
|---|---|---|---|---|---|
| Frame CPU mean | 2.70 ms | 3.85 ms (1.9%) | 2.42 ms (2.7%) | **2.47 ms** (1.3%) | **0.914×**, gate ≤ 1.05× passes |
| Frame CPU p95 | 6.45 ms | 11.63 ms (4.9%) | 3.15 ms (6.4%) | **3.51 ms** (4.2%) | 0.544× |
| Frame CPU max | 46.09 ms | 51.92 ms | 41.02 ms | 37.56 ms | 0.815× |
| `sim` stage | | 1.70 ms | 1.28 ms | 1.30 ms | |
| `mesh` stage | | 1.09 ms | 0.15 ms | 0.21 ms | |
| `extract` stage | | 0.155 ms | 0.138 ms | 0.130 ms | |
| `generate` mean | 74.47 ms | 69.24 ms | 67.77 ms | 69.41 ms | |
| `resident_chunks` | | 430 | 420 | **420** | |
| `chunks_meshed` | | 161–166 | 151–153 | 156–157 | |

Per run, frame CPU mean, in ms:

```
Before            3.92  3.84  3.85
Without the pour  2.42  2.42  2.49
After F20         2.44  2.47  2.47
```

**The pour cost about 1.43 ms a frame, and F20 removes nearly all of it.**
Before, the `fluid` sub-span (the water surfaces `chunk_change_system`
rebuilds from the change feed, each changed chunk with its four neighbors) read
0.93 ms, and `sim` less `climate` read 0.52 ms against 0.06 ms without the pour:
the fluid step, which has no sub-span of its own. After F20, S4 sits 0.05 ms
above the run without the pour, nearly all of it in `mesh`, and its resident
chunks are back to 420: the water settles, and its chunks leave as the walk
moves on. Every run walked 208.7–208.9 voxels.

**R4's share of the rise is not attributed separately**, and with S4 under its
gate it does not need to be. In T12's bisection, `mesh` had risen 0.24 ms by
R4 (`35bef22`), with the pour; this reading cannot say whether that was water too.

The battery-powered set without the pour (frame CPU mean 5.20 ms; `input`,
`extract`, `climate` and `generate` all 1.5–2.4× higher) was discarded under
hazard 7.

### S2, S3 and S4 after F20, median of five runs

`e0f64ea` on `perf/attribute-frame-cpu`: `master` with F20, plus T12's timers.
Five runs each, S2, S3 and S4 in one unattended command, 30 s apart.

| | Baseline | After F20 | Ratio | Gate |
|---|---|---|---|---|
| S2 frame CPU mean | 3.01 ms | **3.01 ms** (21.9%) | 1.00× | ≤ 1.05×, passes |
| S2 frame CPU p95 | 3.98 ms | 3.98 ms (56.8%) | 1.00× | |
| S2 frame CPU max | 106.64 ms | 105.31 ms | 0.99× | |
| S3 frame CPU mean | 5.16 ms | **5.24 ms** (30.0%) | 1.015× | |
| S3 frame CPU p95 | 14.92 ms | **14.94 ms** (20.2%) | 1.001× | ≤ 1.10×, passes |
| S3 frame CPU max | 141.95 ms | 151.01 ms | 1.064× | |
| S3 `generate` mean | 84.69 ms | 79.80 ms | 0.94× | |
| S3 fill mean | 640.16 ms | 667.63 ms | 1.043× | |
| S4 frame CPU mean | 2.70 ms | **2.53 ms** (12.0%) | 0.936× | ≤ 1.05×, passes |
| S4 frame CPU p95 | 6.45 ms | 3.53 ms (41.3%) | 0.547× | |
| S4 `generate` mean | 74.47 ms | 68.46 ms | 0.92× | |

Per run, frame CPU mean, in ms:

```
S2   3.57  3.01  2.93  3.06  2.91
S3   5.47  5.24  6.58  5.09  5.01
S4   2.76  2.45  2.69  2.48  2.53
```

Every run loaded the same chunks: S2 1,220 resident and 412 meshed, S3 1,376
and 546, S4 420 resident with 151–156 meshed. S4 walked 208.7–208.9 voxels.

**S3's rise does not reproduce.** S3 read 5.53 ms after R4, 5.59 after R6 and
5.46 at `ac6043b`; here it reads 5.24, 1.5% over the baseline. F20 does not
explain it, since S3's `fluid` sub-span reads zero, and neither do the stages:
`sim` matches the reading after R6 (1.62 against 1.63 ms) and `mesh` is a
little higher (1.12 against 0.98). **The machine may have read fast**, though:
`generate`, worker-side work whose code has not changed, is 6–8% under the
baseline in both S3 and S4, so these ratios may flatter the build by a few
percent. S3 is within noise of the baseline here; that is not shown to hold, and
S3's mean is carried forward to watch.

S2's run 1 and S3's run 3 are the high ones. S3's run 3 is high on `generate`
and fill too, so it is the machine. S2's run 1 was the set's first, as S2's high
run was at the baseline. The medians absorb both. S4's `fluid` sub-span reads
0.05 ms: the poured water spreading and settling early in the walk.

**S3's sub-spans**, recorded for the first time: `mesh`'s 1.12 ms is mostly
`builds` (0.85 ms) and `upload` (0.23 ms); `sim`'s 1.62 ms is mostly `climate`
(1.42 ms).

### Carried forward

- **At-rest frames over 100 ms at r=14.** S2's maximum is 100–113 ms in every
  discrete run and 141–156 ms on the integrated GPU, against a p95 under
  4.2 ms; S1's is 27–33 ms. Rare, present in every run, unattributed. The
  harness keeps no per-frame series or stage split for the frame that set the
  maximum.
- **`generate` at 70–85 ms a chunk**, from 0.4.0's development. Fill holds the
  2 s budget in S3, but M2 measured a 3.4 s startup fill at r=14.
- **S4's walk stalls about 209 voxels in**, against terrain. It stalls at the
  same place each run (the integrated runs read 208.9 three times), so
  readings compare; `walked` is the check.
- **The revised comparison method** above, to agree before R5 closes.
- **S3's mean**, 7.2% over the baseline after R4 and 8.3% after R6, reads 1.5%
  over after F20, while `generate` reads 6% under (T12's readings above). The
  rise is neither confirmed nor attributed. Most of it came before R4 by the
  `ac6043b` reading, and the baseline's stage split was not kept, so a stage
  attribution would mean rebuilding `d025a6a`. Watch S3's mean in R5's readings.
- **`climate` is the largest named span**: 1.15–1.42 ms of `sim` in S2, S3 and
  S4, most of the main thread's simulation time at rest. Not a regression, and
  not examined.

---

## Measurement hazards

Recorded because each one produced a wrong conclusion during 0.3.0 before being
caught.

1. **Debug builds.** ~7× slower. The workspace had no `[profile.dev]` at all, so
   every dependency compiled at opt-level 0. The famous "~28 ms at-rest hitch,
   several times per second" that gated this version turned out to be a debug
   artifact: 22 ms mean frame with 99.3 % of frames over 20 ms. Release holds a
   locked 60 fps.
2. **Wall-clock frame time under vsync.** It measures blocking, not work, and
   moves inversely to engine cost. A metronomic ~24 ms "worst frame" is the CPU
   idling in `get_current_texture()`, not a stall — the tell is its consistency.
3. **One-second aggregates read too soon.** `FPS` and `CPU worst` cover the
   preceding second. Readings taken right after each zoom step suggested frame
   time degraded 10× with resident set; steady-state figures were ~3× better.
4. **Metrics with no deficit behind them.** The first fill-time metric restarted
   its clock on any zoom change, including nudges that required no new chunks,
   mixing near-zero non-measurements into the data and making it non-monotonic.
   It now records only settles that actually opened a deficit, and reports the
   chunk count so a reading is interpretable.
5. **A single second's `CPU worst`.** At r=14 at rest, frame CPU p95 is under
   4.2 ms, yet every 60-second window also holds a frame over 100 ms. A panel
   reading of `CPU worst` reports whichever second it caught: 0.4.0 read 4.1 ms
   and M2 read 10.7 ms from the same distribution (M3 section). Compare
   `--bench` medians, not panel maxima.
6. **A machine that has not settled.** During R6, a set started 30 s after a
   release build read S1 at 2.4× and S3 at 6.6× their usual means, and a set
   taken early after boot slowed run by run, from 3.51 to 2.15 ms. Both looked
   like regressions. The tell is stages and work the change does not touch
   rising by the same factor: `input`, `extract` and `post` on the main thread,
   `generate` on the workers, and CPU time per generation job (process CPU ×
   seconds ÷ jobs completed). Wait a few minutes after a build or a boot, run
   one scenario once and discard it, then take the set.
7. **Battery power.** During T12, a laptop set taken on battery read every
   untouched figure 1.5–2.4× high (`input`, `extract`, `climate`, `generate`),
   and its frame CPU mean of 5.20 ms looked worse than the build it was meant to
   improve on. The conditions above require AC; check before every set, since
   the tell is the same as hazard 6's.

---

## Known scaling limits carried out of 0.3.0

| Limit | Evidence | Trigger |
|---|---|---|
| Frame cost scales with **visible** chunk count via draw-call recording | §4.9 | D8 (greedy meshing) at 0.4.0 exit, or sooner if a supported zoom breaches budget. §11's LOD text also needs revising — drift 5.4 notes it presumes a distance gradient this camera does not produce |
| ~490 MB resident GPU mesh buffers at max zoom | §4.10 | Same decision |
| `sim` stage scans the resident set unbounded each frame | §4.9 | Engine-side and in scope whenever `sim` approaches its share of the budget |
| Chunk I/O writes stay on the main thread | §6.3 | Per-layer save versioning at 0.6.0. **Trigger armed twice over as of 0.4.0**: eviction writes (mitigated by a time budget, 2e) and autosave writes (30.21 ms, below) |
| Seam finalization persists ~every visited chunk as an override, so autosave writes 218–354 chunks per cycle and save files grow with chunks *visited* rather than *edited* | 0.4.0 §12; `post` stage max 30.21 ms; 9.7 K seam finalizations in a 3-minute run | **0.6.0**, with the format cluster. The demotions are re-derivable — `world::seam` is idempotent and the `voxel_diffs` guard, not persistence, is what protects player edits — so the fix is to stop persisting them and drop the `seam_finalized` flag, which is a `BLOB_VERSION` bump. Decided at 0.4.0 to record rather than fix: budgets are tracked and not gating until 0.5.0, and saves are wipeable through 0.5.x |
| Fluid is the largest resident CPU layer (25.6 MB at r=14, vs 6.4 MB of voxels) and is persisted as a full-field snapshot | 0.4.0 §12 memory | 0.6.0. Design §9's stated trigger — "when save-file size on ocean-heavy worlds becomes a problem" — is met now that an ocean-bearing biome ships |
| Concurrency partitioned per kind → now one global budget; **submission** limits remain per-kind | §6.3 | Only if a consumer is found starving |

## What to re-measure at 0.4.0

- The full §7.3 table on the 3-biome reference world, not the single meadow.
- Triangle and draw-call counts feeding decision D8, on that same world.
- Fill time at the declared maximum supported zoom, after any change to
  generation cost — new biomes and structures will move `generate mean` from its
  current flat 8.5–9.0 ms.
