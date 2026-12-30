//! Exhaustive CSP solver with deadline forward checking.

use crate::agent::AgentProfile;
use crate::constraint::{ConstraintChecker, Constraints};
use crate::schedule::Schedule;
use crate::task::TaskSpec;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Most tasks the solver accepts.
pub const MAX_TASKS: usize = 1000;

/// Result of the solver.
#[derive(Debug)]
pub struct SolverResult {
    /// The found schedule, if any. `None` means there is none only when
    /// `timed_out` is false and `error` is `None`.
    pub schedule: Option<Schedule>,
    /// Number of assignments explored.
    pub nodes_explored: u64,
    /// Time spent solving.
    pub elapsed: Duration,
    /// The time budget ran out, so the search is incomplete: nothing is known
    /// about schedules not found, or about optimality.
    pub timed_out: bool,
    /// Why the input was not searched at all.
    pub error: Option<String>,
}

/// CSP solver: backtracking over task order and agent, placing each task at the
/// earliest time it fits. That covers every schedule that could matter.
pub struct CSPSolver {
    /// Constraints to satisfy.
    pub constraints: Constraints,
    /// Time budget for solving.
    pub time_budget: Duration,
}

struct Search<'a> {
    solver: &'a CSPSolver,
    agents: &'a [AgentProfile],
    tasks: &'a [TaskSpec],
    checker: ConstraintChecker,
    start: Instant,
    optimal: bool,
    best: Option<(f64, Schedule)>,
    nodes: u64,
    timed_out: bool,
}

impl CSPSolver {
    /// Create a new solver with default constraints.
    pub fn new() -> Self {
        Self {
            constraints: Constraints::new(),
            time_budget: Duration::from_secs(10),
        }
    }

    /// Create solver with custom constraints.
    pub fn with_constraints(mut self, constraints: Constraints) -> Self {
        self.constraints = constraints;
        self
    }

    /// Create solver with a time budget.
    pub fn with_time_budget(mut self, budget: Duration) -> Self {
        self.time_budget = budget;
        self
    }

    /// Solve the scheduling problem. Returns the first valid schedule found.
    pub fn solve(&self, agents: &[AgentProfile], tasks: &[TaskSpec]) -> SolverResult {
        self.run(agents, tasks, false)
    }

    /// Find the lowest-cost valid schedule. If `timed_out` is set, the result is
    /// only the best found so far. Cost weights must not be negative.
    ///
    /// The search is exhaustive and exponential (no cost bound or symmetry
    /// breaking): it branches over every ready task, agent and start time, so
    /// cost grows quickly with task count. A roster that is small (around seven
    /// tasks) can already take millions of nodes and seconds against the
    /// default 10 s budget; keep `time_budget` modest and handle `timed_out`.
    pub fn solve_optimal(&self, agents: &[AgentProfile], tasks: &[TaskSpec]) -> SolverResult {
        self.run(agents, tasks, true)
    }

    fn run(&self, agents: &[AgentProfile], tasks: &[TaskSpec], optimal: bool) -> SolverResult {
        let mut search = Search {
            solver: self,
            agents,
            tasks,
            checker: ConstraintChecker::new(self.constraints.clone()),
            start: Instant::now(),
            optimal,
            best: None,
            nodes: 0,
            timed_out: false,
        };
        let error = self.unsupported(agents, tasks, optimal);
        if error.is_none() {
            // Earliest deadline first, then most constrained (MRV).
            let mut order = self.order_tasks_mrv(tasks, agents);
            order.sort_by_key(|t| t.deadline);
            search.place(&order, &mut Schedule::new());
        }
        SolverResult {
            schedule: search.best.map(|b| b.1),
            nodes_explored: search.nodes,
            elapsed: search.start.elapsed(),
            timed_out: search.timed_out,
            error,
        }
    }

    fn unsupported(
        &self,
        agents: &[AgentProfile],
        tasks: &[TaskSpec],
        optimal: bool,
    ) -> Option<String> {
        if tasks.len() > MAX_TASKS {
            return Some(format!("more than {MAX_TASKS} tasks is not supported"));
        }
        let mut ids = HashSet::new();
        if !tasks.iter().all(|t| ids.insert(&t.id)) {
            return Some("two tasks have the same id".into());
        }
        let mut names = HashSet::new();
        if !agents.iter().all(|a| names.insert(&a.id)) {
            return Some("two agents have the same id".into());
        }
        if self.constraints.dependency_ordering
            && tasks
                .iter()
                .flat_map(|t| &t.dependencies)
                .any(|d| !ids.contains(d))
        {
            return Some("a dependency names no task".into());
        }
        let c = &self.constraints;
        let weights = [
            c.preference_weight,
            c.load_balance_weight,
            c.deadline_slack_weight,
        ];
        if optimal
            && (!weights.iter().all(|w| w.is_finite() && *w >= 0.0)
                || agents
                    .iter()
                    .flat_map(|a| a.preferences.values())
                    .any(|p| !p.is_finite()))
        {
            return Some("weights must be finite and not negative, preferences finite".into());
        }
        None
    }

    /// Order tasks by MRV: fewest capable agents first.
    fn order_tasks_mrv(&self, tasks: &[TaskSpec], agents: &[AgentProfile]) -> Vec<TaskSpec> {
        let mut tasks: Vec<TaskSpec> = tasks.to_vec();
        tasks.sort_by_cached_key(|t| {
            agents
                .iter()
                .filter(|ag| ag.has_capabilities(&t.required_capabilities))
                .count()
        });
        tasks
    }
}

impl Search<'_> {
    /// The earliest end time of each unplaced task must not pass its deadline,
    /// and its dependencies must be placed before it can be.
    fn ready_at(&self, task: &TaskSpec, schedule: &Schedule) -> u64 {
        if !self.solver.constraints.dependency_ordering {
            return 0;
        }
        task.dependencies
            .iter()
            .filter_map(|d| schedule.get(d))
            .map(|a| a.end_time())
            .max()
            .unwrap_or(0)
    }

    /// Earliest start of `task` on `agent`, or `None` if it never fits there.
    fn earliest(&self, task: &TaskSpec, agent: &AgentProfile, schedule: &Schedule) -> Option<u64> {
        let c = &self.solver.constraints;
        if c.capability_match && !agent.has_capabilities(&task.required_capabilities) {
            return None;
        }
        let ready = self.ready_at(task, schedule);
        let duration = task.duration_estimate;
        let start = if c.capacity_limits {
            let limit = agent.remaining_capacity();
            if limit == 0 {
                return None;
            }
            std::iter::once(ready)
                .chain(
                    schedule
                        .assignments
                        .values()
                        .filter(|a| a.agent_id == agent.id && a.end_time() > ready)
                        .map(|a| a.end_time()),
                )
                .filter(|&t| schedule.peak_load(&agent.id, t, duration, None) < limit)
                .min()?
        } else {
            ready
        };
        let end = start.checked_add(duration)?;
        (!c.deadline_enforcement || end <= task.deadline).then_some(start)
    }

    /// Returns true when the search should stop.
    fn place(&mut self, order: &[TaskSpec], schedule: &mut Schedule) -> bool {
        if self.start.elapsed() > self.solver.time_budget {
            self.timed_out = true;
            return true;
        }
        if schedule.len() == order.len() {
            let cost = self.checker.compute_cost(schedule, self.agents, self.tasks);
            if self.best.as_ref().map_or(true, |b| cost < b.0) {
                self.best = Some((cost, schedule.clone()));
            }
            return !self.optimal;
        }
        // Forward check: placing more tasks never lets another start earlier.
        let hopeless = order
            .iter()
            .filter(|t| schedule.get(&t.id).is_none())
            .any(|t| {
                !self
                    .agents
                    .iter()
                    .any(|a| self.earliest(t, a, schedule).is_some())
            });
        if hopeless {
            return false;
        }
        for task in order {
            let waiting = self.solver.constraints.dependency_ordering
                && task.dependencies.iter().any(|d| schedule.get(d).is_none());
            if schedule.get(&task.id).is_some() || waiting {
                continue;
            }
            for i in 0..self.agents.len() {
                let agent = &self.agents[i];
                if let Some(start) = self.earliest(task, agent, schedule) {
                    self.nodes += 1;
                    schedule.assign(&task.id, &agent.id, start, task.duration_estimate);
                    let stop = self.place(order, schedule);
                    schedule.unassign(&task.id);
                    if stop {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl Default for CSPSolver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_simple_setup() -> (Vec<AgentProfile>, Vec<TaskSpec>) {
        let agents = vec![
            AgentProfile::new("a1", vec!["rust".into()], 2),
            AgentProfile::new("a2", vec!["python".into()], 2),
        ];
        let tasks = vec![
            TaskSpec::new("t1", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10),
            TaskSpec::new("t2", vec!["python".into()])
                .with_deadline(100)
                .with_duration(10),
        ];
        (agents, tasks)
    }

    #[test]
    fn test_solver_finds_valid_schedule() {
        let (agents, tasks) = make_simple_setup();
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_some());
        let schedule = result.schedule.unwrap();
        assert_eq!(schedule.len(), 2);
        assert_eq!(schedule.get("t1").unwrap().agent_id, "a1");
        assert_eq!(schedule.get("t2").unwrap().agent_id, "a2");
    }

    #[test]
    fn test_solver_no_solution_wrong_capabilities() {
        let agents = vec![AgentProfile::new("a1", vec!["rust".into()], 1)];
        let tasks = vec![
            TaskSpec::new("t1", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10),
            TaskSpec::new("t2", vec!["python".into()])
                .with_deadline(100)
                .with_duration(10),
        ];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_none());
    }

    #[test]
    fn test_solver_single_agent_single_task() {
        let agents = vec![AgentProfile::new("a1", vec!["rust".into()], 1)];
        let tasks = vec![TaskSpec::new("t1", vec!["rust".into()])
            .with_deadline(100)
            .with_duration(10)];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_some());
    }

    #[test]
    fn test_solver_respects_dependencies() {
        let agents = vec![AgentProfile::new("a1", vec!["rust".into()], 2)];
        let tasks = vec![
            TaskSpec::new("t1", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10),
            TaskSpec::new("t2", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10)
                .with_dependencies(vec!["t1".into()]),
        ];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_some());
        let schedule = result.schedule.unwrap();
        let t1 = schedule.get("t1").unwrap();
        let t2 = schedule.get("t2").unwrap();
        assert!(t2.start_time >= t1.start_time + t1.duration);
    }

    #[test]
    fn test_solver_respects_capacity() {
        let agents = vec![AgentProfile::new("a1", vec!["rust".into()], 1)];
        let tasks = vec![
            TaskSpec::new("t1", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10),
            TaskSpec::new("t2", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10),
        ];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_some());
        let schedule = result.schedule.unwrap();
        // Both tasks assigned to same agent but at different times
        let t1 = schedule.get("t1").unwrap();
        let t2 = schedule.get("t2").unwrap();
        assert!(t2.start_time >= t1.end_time() || t1.start_time >= t2.end_time());
    }

    #[test]
    fn test_solver_overconstrained_deadline() {
        let agents = vec![AgentProfile::new("a1", vec!["rust".into()], 1)];
        let tasks = vec![
            TaskSpec::new("t1", vec!["rust".into()])
                .with_deadline(5)
                .with_duration(10), // Can't meet deadline
        ];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_none());
    }

    #[test]
    fn test_solve_optimal() {
        let (agents, tasks) = make_simple_setup();
        let solver = CSPSolver::new().with_time_budget(Duration::from_secs(5));
        let result = solver.solve_optimal(&agents, &tasks);
        assert!(result.schedule.is_some());
    }

    #[test]
    fn test_empty_tasks() {
        let agents = vec![AgentProfile::new("a1", vec!["rust".into()], 1)];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &[]);
        assert!(result.schedule.is_some());
        assert!(result.schedule.unwrap().is_empty());
    }

    #[test]
    fn test_empty_agents() {
        let tasks = vec![TaskSpec::new("t1", vec!["rust".into()])
            .with_deadline(100)
            .with_duration(10)];
        let solver = CSPSolver::new();
        let result = solver.solve(&[], &tasks);
        assert!(result.schedule.is_none());
    }

    #[test]
    fn test_multiple_compatible_agents() {
        let agents = vec![
            AgentProfile::new("a1", vec!["rust".into()], 2),
            AgentProfile::new("a2", vec!["rust".into()], 2),
        ];
        let tasks = vec![TaskSpec::new("t1", vec!["rust".into()])
            .with_deadline(100)
            .with_duration(10)];
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.schedule.is_some());
        let schedule = result.schedule.unwrap();
        let agent_id = &schedule.get("t1").unwrap().agent_id;
        assert!(agent_id == "a1" || agent_id == "a2");
    }

    #[test]
    fn test_mrv_orders_constrained_first() {
        let agents = vec![
            AgentProfile::new("a1", vec!["rust".into()], 2),
            AgentProfile::new("a2", vec!["rust".into(), "python".into()], 2),
        ];
        let tasks = vec![
            TaskSpec::new("t1", vec!["rust".into()])
                .with_deadline(100)
                .with_duration(10),
            TaskSpec::new("t2", vec!["python".into()])
                .with_deadline(100)
                .with_duration(10),
        ];
        let solver = CSPSolver::new();
        let ordered = solver.order_tasks_mrv(&tasks, &agents);
        // t2 (only a2 can do it) should come before t1 (both can do it)
        assert_eq!(ordered[0].id, "t2");
        assert_eq!(ordered[1].id, "t1");
    }

    #[test]
    fn test_solver_result_stats() {
        let (agents, tasks) = make_simple_setup();
        let solver = CSPSolver::new();
        let result = solver.solve(&agents, &tasks);
        assert!(result.nodes_explored > 0);
        assert!(!result.timed_out);
    }
}
