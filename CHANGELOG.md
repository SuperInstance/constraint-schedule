# Changelog

## 0.2.1

Patch release: additive APIs only, no existing public signature removed or changed.
Behaviour changes are limited to optimizer completeness/seed handling and
deterministic summation in `compute_cost`.

### Added
- `ConstraintChecker::check_complete_schedule`: reports everything `check_schedule` reports plus a `missing_task` violation for each task without an assignment. `check_schedule`/`is_valid` keep their partial-schedule meaning and now document it. (G1) [proved]
- `ConstraintChecker::check_assignment_at(task, agent, start, duration, schedule, tasks)`: pre-insertion capability/capacity/dependency/deadline check at an explicit placement, so pre-insertion and post-insertion capacity verdicts agree; existing `check_assignment` is unchanged. (G2) [proved]
- `ScheduleOptimizer::optimize_seeded(..., seed: u64)`: fixed `StdRng` seed and iteration-count stop (ignores `time_budget`); same seed and input produce the same schedule, costs and iteration counts (only `elapsed` differs). `AnnealingConfig` gained no field. (G3) [proved]
- `Schedule::find_overlaps(&agents)`: same-agent overlaps that actually exceed `agent.remaining_capacity()`; `find_conflicts` still reports every same-agent overlap. (G8) [proved]

### Changed
- `ScheduleOptimizer::optimize` now counts a schedule as `valid` only when it is complete and satisfies the hard constraints (uses `check_complete_schedule`); an incomplete or empty schedule is returned unchanged with `valid` false. `optimize` is documented as unseeded/nondeterministic; use `optimize_seeded` for reproducible results. (G1, G3) [proved]
- `compute_cost` sums over sorted task IDs so costs do not depend on `HashMap` iteration order, and neighbor generation sorts task IDs before random selection; together these make seeded optimization deterministic across runs. (G3) [proved]
- `serde_json` moved to `[dev-dependencies]`; unused `thiserror` removed. Direct runtime dependencies are now `rand` and `serde` (was 4). [measured] `cargo tree` 31 -> 27 lines including dev-dependencies, `cargo tree --edges normal` 21 lines, `Cargo.lock` 25 packages (ob-07 G5 reported 27). (G5)
- `examples/advanced.rs`: two mechanical `format!("{}", task_id)` -> `task_id.to_string()` clippy fixes, no behaviour change. [proved]

### Fixed (docs)
- `TaskSpec::priority` and `TaskState` documented as metadata only; solver, cost function and optimizer do not read them. (G4) [proved]
- Zero-duration assignments documented as not consuming capacity; behaviour unchanged (by design). (G6) [proved]
- `solve_optimal` rustdoc and README note the exponential search and time-budget caveat (7-task roster can explore millions of nodes and take seconds; check `timed_out`). (G7) [measured by ob-07, not re-run]
- README and rustdoc aligned for completeness rules, reproducible optimization, `check_assignment_at`, `find_overlaps` vs `find_conflicts`, and the zero-duration capacity note. (G1, G2, G3, G6, G8) [proved]

## 0.2.0

- The solver searches every task order and agent, so dependencies may be listed in any order.
- Capacity means tasks running at once, in the solver and in validation alike.
- A task without a deadline now has none (was 0, never schedulable).
- AC-3, which removed nothing, is gone from the code and the description.
- `timed_out` is set whenever the search is incomplete; new `error` and `valid` result fields.
- Load balance counts idle agents; late tasks cost more; unknown tasks and missing dependencies are violations.

## [0.1.0] - 2026-06-08
### Added
- Initial release
