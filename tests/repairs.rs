use constraint_schedule::*;

fn task(id: &str, deadline: u64, duration: u64) -> TaskSpec {
    TaskSpec::new(id, vec![])
        .with_deadline(deadline)
        .with_duration(duration)
}

#[test]
fn a_dependency_listed_later_is_still_scheduled() {
    let agents = [AgentProfile::new("a", vec![], 1)];
    let tasks = [
        task("second", 10, 1).with_dependencies(vec!["first".into()]),
        task("first", 10, 1),
    ];
    assert!(CSPSolver::new().solve(&agents, &tasks).schedule.is_some());
}

#[test]
fn what_the_solver_returns_is_valid() {
    let agents = [AgentProfile::new("a", vec![], 1)];
    let tasks = [task("x", 10, 1), task("y", 10, 1)];
    let s = CSPSolver::new().solve(&agents, &tasks).schedule.unwrap();
    assert!(s.is_valid(&agents, &tasks, &Constraints::new()));
}

#[test]
fn a_task_without_a_deadline_can_be_scheduled() {
    let agents = [AgentProfile::new("a", vec![], 1)];
    let tasks = [TaskSpec::new("x", vec![])];
    assert!(CSPSolver::new().solve(&agents, &tasks).schedule.is_some());
}

/// Every agent and every start time, checked directly.
fn brute(agents: &[AgentProfile], tasks: &[TaskSpec], horizon: u64) -> Option<f64> {
    let checker = ConstraintChecker::new(Constraints::new());
    let mut best: Option<f64> = None;
    let mut stack = vec![Schedule::new()];
    while let Some(s) = stack.pop() {
        let Some(t) = tasks.get(s.len()) else {
            if s.is_valid(agents, tasks, &Constraints::new()) {
                let c = checker.compute_cost(&s, agents, tasks);
                best = Some(best.map_or(c, |b| b.min(c)));
            }
            continue;
        };
        for a in agents {
            for start in 0..horizon {
                let mut n = s.clone();
                n.assign(&t.id, &a.id, start, t.duration_estimate);
                stack.push(n);
            }
        }
    }
    best
}

#[test]
fn solver_agrees_with_brute_force() {
    let mut x = 7u64;
    let mut below = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    for case in 0..300 {
        let agents: Vec<AgentProfile> = (0..1 + below(2))
            .map(|i| AgentProfile::new(format!("a{i}"), vec![], 1 + below(2) as u32))
            .collect();
        let tasks: Vec<TaskSpec> = (0..1 + below(4))
            .map(|i| {
                let t = task(&format!("t{i}"), 1 + below(5), 1 + below(3));
                // Depend on a later-numbered task, never a cycle.
                if i == 0 && below(2) == 0 {
                    t.with_dependencies(vec!["t1".into()])
                } else {
                    t
                }
            })
            .collect();
        if tasks[0].has_dependencies() && tasks.len() < 2 {
            continue;
        }
        let expected = brute(&agents, &tasks, 6);
        let solver = CSPSolver::new();
        let first = solver.solve(&agents, &tasks);
        assert_eq!(first.schedule.is_some(), expected.is_some(), "case {case}");
        if let Some(best) = expected {
            let found = solver.solve_optimal(&agents, &tasks).schedule.unwrap();
            assert!(found.is_valid(&agents, &tasks, &Constraints::new()));
            let cost = found.compute_cost(&agents, &tasks, &Constraints::new());
            assert!((cost - best).abs() < 1e-9, "case {case}: {cost} {best}");
        }
    }
}
