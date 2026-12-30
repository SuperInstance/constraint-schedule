//! Named repro tests for ob-07 findings G1, G2, G3, G5, G8 (fixed in 0.2.1).

use constraint_schedule::*;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

fn agent(id: &str, cap: u32) -> AgentProfile {
    AgentProfile::new(id, vec!["rust".into()], cap)
}

fn task(id: &str, deadline: u64, duration: u64) -> TaskSpec {
    TaskSpec::new(id, vec!["rust".into()])
        .with_deadline(deadline)
        .with_duration(duration)
}

fn opt_setup() -> (Vec<AgentProfile>, Vec<TaskSpec>, Schedule) {
    let mut prefs1 = HashMap::new();
    prefs1.insert("rust".to_string(), 10.0);
    let mut prefs2 = HashMap::new();
    prefs2.insert("rust".to_string(), 5.0);
    let agents = vec![
        AgentProfile::new("a1", vec!["rust".into()], 2).with_preferences(prefs1),
        AgentProfile::new("a2", vec!["rust".into()], 2).with_preferences(prefs2),
    ];
    let tasks = vec![
        task("t1", 100, 10),
        task("t2", 100, 10),
        task("t3", 100, 10),
    ];
    // Complete but non-optimal: everything on the lower-preference agent.
    let mut schedule = Schedule::new();
    schedule.assign("t1", "a2", 0, 10);
    schedule.assign("t2", "a2", 10, 10);
    schedule.assign("t3", "a2", 20, 10);
    (agents, tasks, schedule)
}

type SeedSignature = (u64, u64, Vec<(String, String, u64, u64)>);

fn seeded_config() -> AnnealingConfig {
    AnnealingConfig {
        initial_temperature: 50.0,
        final_temperature: 0.1,
        cooling_rate: 0.7,
        iterations_per_temp: 25,
        time_budget: Duration::from_millis(1),
    }
}

// G1 — completeness is checked by check_complete_schedule and by the optimizer.
#[test]
fn g01_check_schedule_accepts_empty_but_check_complete_schedule_does_not() {
    let agents = [agent("a1", 1)];
    let tasks = [task("t1", 100, 10)];
    let checker = ConstraintChecker::new(Constraints::new());
    let empty = Schedule::new();

    // Existing semantics kept: check_schedule/is_valid only check assigned tasks.
    assert!(checker.check_schedule(&empty, &agents, &tasks).is_empty());
    assert!(empty.is_valid(&agents, &tasks, &Constraints::new()));

    let violations = checker.check_complete_schedule(&empty, &agents, &tasks);
    assert!(violations
        .iter()
        .any(|v| v.constraint_name == "missing_task" && v.task_id == "t1"));

    let mut complete = Schedule::new();
    complete.assign("t1", "a1", 0, 10);
    assert!(checker
        .check_complete_schedule(&complete, &agents, &tasks)
        .is_empty());
}

#[test]
fn g01_optimizer_does_not_mark_incomplete_schedule_valid() {
    let agents = [agent("a1", 1)];
    let tasks = [task("t1", 100, 10)];
    let empty = Schedule::new();
    let optimizer = ScheduleOptimizer::new(Constraints::new()).with_config(seeded_config());
    let result = optimizer.optimize_seeded(&empty, &agents, &tasks, 1);
    assert!(!result.valid, "incomplete schedule must not be valid");
    assert!(result.schedule.is_empty());

    let mut complete = Schedule::new();
    complete.assign("t1", "a1", 0, 10);
    let ok = optimizer.optimize_seeded(&complete, &agents, &tasks, 1);
    assert!(ok.valid);
}

// G2 — pre-insertion capacity check agrees with post-insertion.
#[test]
fn g02_pre_insertion_capacity_check_matches_post_insertion() {
    let a1 = agent("a1", 1);
    let t0 = task("t0", 100, 10);
    let t1 = task("t1", 100, 10);
    let tasks = [t0, t1];
    let checker = ConstraintChecker::new(Constraints::new());

    let mut schedule = Schedule::new();
    schedule.assign("t0", "a1", 0, 10);

    // Old pre-insertion path misses the overload: t1 is not in the schedule yet.
    let old_pre = checker.check_assignment(&tasks[1], &a1, &schedule, &tasks);
    assert!(!old_pre
        .iter()
        .any(|v| v.constraint_name == "capacity_limits"));

    // New pre-insertion path sees the overload.
    let new_pre = checker.check_assignment_at(&tasks[1], &a1, 5, 10, &schedule, &tasks);
    assert!(new_pre
        .iter()
        .any(|v| v.constraint_name == "capacity_limits"));

    // The same placement after insertion is flagged by the old function too.
    schedule.assign("t1", "a1", 5, 10);
    let old_post = checker.check_assignment(&tasks[1], &a1, &schedule, &tasks);
    assert!(old_post
        .iter()
        .any(|v| v.constraint_name == "capacity_limits"));

    // A non-overlapping placement fits.
    let free = checker.check_assignment_at(&tasks[1], &a1, 10, 10, &schedule, &tasks);
    assert!(!free.iter().any(|v| v.constraint_name == "capacity_limits"));
}

// G3 — seeded optimization is deterministic; different seeds can differ.
#[test]
fn g03_optimize_seeded_is_deterministic() {
    let (agents, tasks, schedule) = opt_setup();
    let optimizer = ScheduleOptimizer::new(Constraints::new()).with_config(seeded_config());
    let seed = 0x0b07_5eed;
    let a = optimizer.optimize_seeded(&schedule, &agents, &tasks, seed);

    let (agents2, tasks2, schedule2) = opt_setup();
    let b = optimizer.optimize_seeded(&schedule2, &agents2, &tasks2, seed);

    assert_eq!(a.schedule.assignments, b.schedule.assignments);
    assert_eq!(a.initial_cost, b.initial_cost);
    assert_eq!(a.final_cost, b.final_cost);
    assert_eq!(a.iterations, b.iterations);
    assert_eq!(a.accepted, b.accepted);
    assert_eq!(a.valid, b.valid);
    assert!(a.valid);
    assert!(a.iterations > 0);
}

#[test]
fn g03_optimize_seeded_differs_across_seeds() {
    let (agents, tasks, schedule) = opt_setup();
    let optimizer = ScheduleOptimizer::new(Constraints::new()).with_config(seeded_config());
    let signatures: HashSet<SeedSignature> = (0..16)
        .map(|seed| {
            let r = optimizer.optimize_seeded(&schedule, &agents, &tasks, seed);
            let mut moves: Vec<(String, String, u64, u64)> = r
                .schedule
                .assignments
                .iter()
                .map(|(id, a)| (id.clone(), a.agent_id.clone(), a.start_time, a.duration))
                .collect();
            moves.sort();
            (r.accepted, r.final_cost.to_bits(), moves)
        })
        .collect();
    assert!(
        signatures.len() > 1,
        "seeded optimizer should vary across seeds"
    );
}

// G5 — runtime dependency manifest is minimal (serde_json dev-only, no thiserror).
#[test]
fn g05_runtime_dependencies_are_minimal() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("read Cargo.toml");
    assert!(!manifest.contains("thiserror"), "thiserror must be dropped");
    assert!(manifest.contains("[dev-dependencies.serde_json]"));
    assert!(!manifest.contains("[dependencies.serde_json]"));
    let runtime = manifest
        .split("[dev-dependencies")
        .next()
        .expect("manifest prefix");
    assert!(runtime.contains("[dependencies.rand]"));
    assert!(runtime.contains("[dependencies.serde]"));
    assert_eq!(runtime.matches("[dependencies.").count(), 2);
}

// G8 — find_conflicts reports all overlaps; find_overlaps filters by capacity.
#[test]
fn g08_find_overlaps_respects_capacity_while_find_conflicts_reports_all() {
    let tasks = [task("t1", 100, 10), task("t2", 100, 10)];
    let mut within = Schedule::new();
    within.assign("t1", "a1", 0, 10);
    within.assign("t2", "a1", 5, 10);

    // Overlap within capacity: valid, find_conflicts reports it, find_overlaps not.
    let agents2 = [agent("a1", 2)];
    assert!(within.is_valid(&agents2, &tasks, &Constraints::new()));
    assert_eq!(within.find_conflicts().len(), 1);
    assert!(within.find_overlaps(&agents2).is_empty());

    // Capacity 1: a single overlap is a real conflict.
    let agents1 = [agent("a1", 1)];
    assert!(!within.is_valid(&agents1, &tasks, &Constraints::new()));
    assert_eq!(within.find_overlaps(&agents1).len(), 1);

    // Three concurrent tasks exceed capacity 2: all overlapping pairs reported.
    let tasks3 = [task("t1", 100, 10), task("t2", 100, 10), task("t3", 100, 5)];
    let mut over = Schedule::new();
    over.assign("t1", "a1", 0, 10);
    over.assign("t2", "a1", 5, 10);
    over.assign("t3", "a1", 5, 5);
    assert!(!over.is_valid(&agents2, &tasks3, &Constraints::new()));
    assert_eq!(over.find_conflicts().len(), 3);
    assert_eq!(over.find_overlaps(&agents2).len(), 3);
}
