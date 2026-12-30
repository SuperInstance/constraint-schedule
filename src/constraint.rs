//! Constraint definitions and checking for scheduling.

use crate::agent::AgentProfile;
use crate::schedule::Schedule;
use crate::task::TaskSpec;

/// Hard and soft constraint configuration.
#[derive(Debug, Clone)]
pub struct Constraints {
    /// Whether to enforce capability matching (agent must have required skills).
    pub capability_match: bool,
    /// Whether to enforce capacity limits.
    pub capacity_limits: bool,
    /// Whether to enforce dependency ordering (deps must finish before task starts).
    pub dependency_ordering: bool,
    /// Whether to enforce deadline constraints.
    pub deadline_enforcement: bool,
    /// Weight for preference alignment in cost function.
    pub preference_weight: f64,
    /// Weight for load balancing in cost function.
    pub load_balance_weight: f64,
    /// Weight for deadline slack in cost function.
    pub deadline_slack_weight: f64,
}

impl Default for Constraints {
    fn default() -> Self {
        Self {
            capability_match: true,
            capacity_limits: true,
            dependency_ordering: true,
            deadline_enforcement: true,
            preference_weight: 1.0,
            load_balance_weight: 1.0,
            deadline_slack_weight: 1.0,
        }
    }
}

impl Constraints {
    /// Create constraints with all hard constraints enabled and default weights.
    pub fn new() -> Self {
        Self::default()
    }

    /// Disable all hard constraints (for testing / relaxed scheduling).
    pub fn relaxed() -> Self {
        Self {
            capability_match: false,
            capacity_limits: false,
            dependency_ordering: false,
            deadline_enforcement: false,
            preference_weight: 1.0,
            load_balance_weight: 1.0,
            deadline_slack_weight: 1.0,
        }
    }
}

/// Result of checking a single constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintViolation {
    pub constraint_name: String,
    pub task_id: String,
    pub agent_id: String,
    pub message: String,
}

/// Validates schedules against constraints.
pub struct ConstraintChecker {
    pub constraints: Constraints,
}

impl ConstraintChecker {
    /// Create a new checker with the given constraints.
    pub fn new(constraints: Constraints) -> Self {
        Self { constraints }
    }

    /// Check a single proposed assignment (task → agent) against hard constraints.
    /// Returns a list of violations (empty if valid).
    ///
    /// The capacity check reads the task's existing assignment from `schedule`,
    /// so it is only meaningful after the task is inserted. To check a proposed
    /// placement before inserting it, use [`check_assignment_at`](Self::check_assignment_at).
    pub fn check_assignment(
        &self,
        task: &TaskSpec,
        agent: &AgentProfile,
        schedule: &Schedule,
        _tasks: &[TaskSpec],
    ) -> Vec<ConstraintViolation> {
        let mut violations = Vec::new();

        if self.constraints.capability_match && !agent.has_capabilities(&task.required_capabilities)
        {
            violations.push(ConstraintViolation {
                constraint_name: "capability_match".into(),
                task_id: task.id.clone(),
                agent_id: agent.id.clone(),
                message: format!(
                    "Agent {} lacks capabilities: {:?}",
                    agent.id, task.required_capabilities
                ),
            });
        }

        if self.constraints.capacity_limits {
            let limit = agent.remaining_capacity();
            let full = match schedule.get(&task.id) {
                Some(a) => {
                    schedule.peak_load(&agent.id, a.start_time, a.duration, Some(&task.id)) >= limit
                }
                None => limit == 0,
            };
            if full {
                violations.push(ConstraintViolation {
                    constraint_name: "capacity_limits".into(),
                    task_id: task.id.clone(),
                    agent_id: agent.id.clone(),
                    message: format!("Agent {} has no free capacity", agent.id),
                });
            }
        }

        if self.constraints.dependency_ordering {
            for dep_id in &task.dependencies {
                if let Some(dep_assignment) = schedule.assignments.get(dep_id) {
                    let dep_end = dep_assignment.end_time();
                    if let Some(our_assignment) = schedule.assignments.get(&task.id) {
                        if our_assignment.start_time < dep_end {
                            violations.push(ConstraintViolation {
                                constraint_name: "dependency_ordering".into(),
                                task_id: task.id.clone(),
                                agent_id: agent.id.clone(),
                                message: format!(
                                    "Task {} starts at {} but dependency {} ends at {}",
                                    task.id, our_assignment.start_time, dep_id, dep_end
                                ),
                            });
                        }
                    }
                } else {
                    // Dependency not yet scheduled — this is okay during incremental scheduling
                }
            }
        }

        if self.constraints.deadline_enforcement {
            if let Some(assignment) = schedule.assignments.get(&task.id) {
                let end_time = assignment.end_time();
                if end_time > task.deadline {
                    violations.push(ConstraintViolation {
                        constraint_name: "deadline".into(),
                        task_id: task.id.clone(),
                        agent_id: agent.id.clone(),
                        message: format!(
                            "Task {} ends at {} but deadline is {}",
                            task.id, end_time, task.deadline
                        ),
                    });
                }
            }
        }

        violations
    }

    /// Check a proposed assignment at an explicit start time and duration before
    /// it is inserted into `schedule`.
    ///
    /// Unlike [`check_assignment`](Self::check_assignment), this evaluates the
    /// capacity of a new placement at `[start, start + duration)` directly, so a
    /// pre-insertion check and a post-insertion check agree. Any existing
    /// assignment for `task.id` is ignored. A zero-duration placement does not
    /// consume capacity.
    pub fn check_assignment_at(
        &self,
        task: &TaskSpec,
        agent: &AgentProfile,
        start: u64,
        duration: u64,
        schedule: &Schedule,
        _tasks: &[TaskSpec],
    ) -> Vec<ConstraintViolation> {
        let mut violations = Vec::new();

        if self.constraints.capability_match && !agent.has_capabilities(&task.required_capabilities)
        {
            violations.push(ConstraintViolation {
                constraint_name: "capability_match".into(),
                task_id: task.id.clone(),
                agent_id: agent.id.clone(),
                message: format!(
                    "Agent {} lacks capabilities: {:?}",
                    agent.id, task.required_capabilities
                ),
            });
        }

        if self.constraints.capacity_limits {
            let limit = agent.remaining_capacity();
            let full = limit == 0
                || (duration > 0
                    && schedule.peak_load(&agent.id, start, duration, Some(&task.id)) >= limit);
            if full {
                violations.push(ConstraintViolation {
                    constraint_name: "capacity_limits".into(),
                    task_id: task.id.clone(),
                    agent_id: agent.id.clone(),
                    message: format!("Agent {} has no free capacity", agent.id),
                });
            }
        }

        if self.constraints.dependency_ordering {
            for dep_id in &task.dependencies {
                if let Some(dep_assignment) = schedule.assignments.get(dep_id) {
                    let dep_end = dep_assignment.end_time();
                    if start < dep_end {
                        violations.push(ConstraintViolation {
                            constraint_name: "dependency_ordering".into(),
                            task_id: task.id.clone(),
                            agent_id: agent.id.clone(),
                            message: format!(
                                "Task {} starts at {} but dependency {} ends at {}",
                                task.id, start, dep_id, dep_end
                            ),
                        });
                    }
                }
            }
        }

        if self.constraints.deadline_enforcement {
            let end = start.saturating_add(duration);
            if end > task.deadline {
                violations.push(ConstraintViolation {
                    constraint_name: "deadline".into(),
                    task_id: task.id.clone(),
                    agent_id: agent.id.clone(),
                    message: format!(
                        "Task {} ends at {} but deadline is {}",
                        task.id, end, task.deadline
                    ),
                });
            }
        }

        violations
    }

    /// Check an entire schedule for violations.
    ///
    /// Only assignments present in `schedule` are checked; tasks missing from it
    /// are not reported. Use [`check_complete_schedule`](Self::check_complete_schedule)
    /// when every task must also be scheduled. Assignments with `duration == 0`
    /// do not count toward an agent's concurrent capacity.
    pub fn check_schedule(
        &self,
        schedule: &Schedule,
        agents: &[AgentProfile],
        tasks: &[TaskSpec],
    ) -> Vec<ConstraintViolation> {
        let mut violations = Vec::new();

        let agent_map: std::collections::HashMap<&str, &AgentProfile> =
            agents.iter().map(|a| (a.id.as_str(), a)).collect();
        let task_map: std::collections::HashMap<&str, &TaskSpec> =
            tasks.iter().map(|t| (t.id.as_str(), t)).collect();

        for (task_id, assignment) in &schedule.assignments {
            let mut broken = |name: &str, message: String| {
                violations.push(ConstraintViolation {
                    constraint_name: name.into(),
                    task_id: task_id.clone(),
                    agent_id: assignment.agent_id.clone(),
                    message,
                });
            };
            let task = match task_map.get(task_id.as_str()) {
                Some(t) => t,
                None => {
                    broken("unknown_task", format!("Unknown task: {task_id}"));
                    continue;
                }
            };
            if assignment.duration < task.duration_estimate {
                broken("duration", "Shorter than the task needs".into());
            }
            if assignment
                .start_time
                .checked_add(assignment.duration)
                .is_none()
            {
                broken("time_overflow", "Ends beyond the time range".into());
            }
            let agent = match agent_map.get(assignment.agent_id.as_str()) {
                Some(a) => a,
                None => {
                    violations.push(ConstraintViolation {
                        constraint_name: "unknown_agent".into(),
                        task_id: task_id.clone(),
                        agent_id: assignment.agent_id.clone(),
                        message: format!("Unknown agent: {}", assignment.agent_id),
                    });
                    continue;
                }
            };

            if self.constraints.capability_match
                && !agent.has_capabilities(&task.required_capabilities)
            {
                violations.push(ConstraintViolation {
                    constraint_name: "capability_match".into(),
                    task_id: task_id.clone(),
                    agent_id: agent.id.clone(),
                    message: "Agent lacks required capabilities".to_string(),
                });
            }

            if self.constraints.deadline_enforcement {
                let end = assignment.end_time();
                if end > task.deadline {
                    violations.push(ConstraintViolation {
                        constraint_name: "deadline".into(),
                        task_id: task_id.clone(),
                        agent_id: agent.id.clone(),
                        message: format!("Misses deadline (ends {} > {})", end, task.deadline),
                    });
                }
            }
        }

        // Capacity: tasks running at the same moment.
        if self.constraints.capacity_limits {
            for agent in agents {
                let peak = schedule.peak_load(&agent.id, 0, u64::MAX, None);
                if peak > agent.remaining_capacity() {
                    violations.push(ConstraintViolation {
                        constraint_name: "capacity_limits".into(),
                        task_id: "N/A".into(),
                        agent_id: agent.id.clone(),
                        message: format!(
                            "Agent runs {} tasks at once, room for {}",
                            peak,
                            agent.remaining_capacity()
                        ),
                    });
                }
            }
        }

        // Dependency ordering check
        if self.constraints.dependency_ordering {
            for task in tasks {
                if let Some(our_assignment) = schedule.assignments.get(&task.id) {
                    for dep_id in &task.dependencies {
                        if schedule.get(dep_id).is_none() {
                            violations.push(ConstraintViolation {
                                constraint_name: "dependency_ordering".into(),
                                task_id: task.id.clone(),
                                agent_id: our_assignment.agent_id.clone(),
                                message: format!("Dependency {dep_id} is not scheduled"),
                            });
                        }
                        if let Some(dep_assignment) = schedule.assignments.get(dep_id) {
                            let dep_end = dep_assignment.end_time();
                            if our_assignment.start_time < dep_end {
                                violations.push(ConstraintViolation {
                                    constraint_name: "dependency_ordering".into(),
                                    task_id: task.id.clone(),
                                    agent_id: our_assignment.agent_id.clone(),
                                    message: format!(
                                        "Starts {} before dep {} ends {}",
                                        our_assignment.start_time, dep_id, dep_end
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }

        violations
    }

    /// Check an entire schedule for violations and completeness.
    ///
    /// Reports everything [`check_schedule`](Self::check_schedule) reports, plus
    /// one `missing_task` violation for each task in `tasks` that has no
    /// assignment. A scheduling problem is only satisfied when every task is
    /// scheduled, so solver and optimizer results should be checked with this
    /// method rather than with `check_schedule`, which tolerates partial
    /// schedules.
    pub fn check_complete_schedule(
        &self,
        schedule: &Schedule,
        agents: &[AgentProfile],
        tasks: &[TaskSpec],
    ) -> Vec<ConstraintViolation> {
        let mut violations = self.check_schedule(schedule, agents, tasks);
        for task in tasks {
            if !schedule.assignments.contains_key(&task.id) {
                violations.push(ConstraintViolation {
                    constraint_name: "missing_task".into(),
                    task_id: task.id.clone(),
                    agent_id: "N/A".into(),
                    message: format!("Task {} is not scheduled", task.id),
                });
            }
        }
        violations
    }

    /// Compute the soft cost of a schedule (lower = better).
    pub fn compute_cost(
        &self,
        schedule: &Schedule,
        agents: &[AgentProfile],
        tasks: &[TaskSpec],
    ) -> f64 {
        let agent_map: std::collections::HashMap<&str, &AgentProfile> =
            agents.iter().map(|a| (a.id.as_str(), a)).collect();
        let task_map: std::collections::HashMap<&str, &TaskSpec> =
            tasks.iter().map(|t| (t.id.as_str(), t)).collect();

        let mut cost = 0.0;
        // Sorted so summing is deterministic regardless of HashMap order.
        let mut task_ids: Vec<&str> = schedule.assignments.keys().map(|k| k.as_str()).collect();
        task_ids.sort_unstable();

        // Preference cost: prefer higher preference scores (negative = good)
        for task_id in &task_ids {
            let assignment = &schedule.assignments[*task_id];
            if let (Some(agent), Some(task)) = (
                agent_map.get(assignment.agent_id.as_str()),
                task_map.get(task_id),
            ) {
                let pref = agent.total_preference(&task.required_capabilities);
                // We want to maximize preference, so cost = negative preference
                cost -= self.constraints.preference_weight * pref;
            }
        }

        // Load balance cost: spread of task counts over all agents
        let counts: Vec<f64> = agents
            .iter()
            .map(|a| {
                schedule
                    .assignments
                    .values()
                    .filter(|x| x.agent_id == a.id)
                    .count() as f64
            })
            .collect();
        let avg = counts.iter().sum::<f64>() / counts.len().max(1) as f64;
        let variance: f64 = counts.iter().map(|c| (c - avg).powi(2)).sum();
        cost += self.constraints.load_balance_weight * variance;

        // Deadline slack cost: prefer schedules that finish earlier
        for task_id in &task_ids {
            let assignment = &schedule.assignments[*task_id];
            if let Some(task) = task_map.get(task_id) {
                let end = assignment.end_time();
                if end <= task.deadline {
                    let slack = task.deadline - end;
                    // Lower slack is worse; cost increases with less slack
                    cost += self.constraints.deadline_slack_weight * (1.0 / (slack as f64 + 1.0));
                } else {
                    let late = (end - task.deadline) as f64;
                    cost += self.constraints.deadline_slack_weight * (1.0 + late);
                }
            }
        }

        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::Assignment;

    fn make_agents() -> Vec<AgentProfile> {
        let mut prefs = std::collections::HashMap::new();
        prefs.insert("rust".to_string(), 10.0);
        vec![AgentProfile::new("a1", vec!["rust".into()], 2).with_preferences(prefs)]
    }

    fn make_tasks() -> Vec<TaskSpec> {
        vec![TaskSpec::new("t1", vec!["rust".into()])
            .with_deadline(100)
            .with_duration(10)]
    }

    #[test]
    fn test_default_constraints() {
        let c = Constraints::default();
        assert!(c.capability_match);
        assert!(c.capacity_limits);
        assert!(c.dependency_ordering);
        assert!(c.deadline_enforcement);
    }

    #[test]
    fn test_relaxed_constraints() {
        let c = Constraints::relaxed();
        assert!(!c.capability_match);
        assert!(!c.capacity_limits);
        assert!(!c.dependency_ordering);
        assert!(!c.deadline_enforcement);
    }

    #[test]
    fn test_check_assignment_valid() {
        let checker = ConstraintChecker::new(Constraints::new());
        let agents = make_agents();
        let tasks = make_tasks();
        let schedule = Schedule::new();
        let violations = checker.check_assignment(&tasks[0], &agents[0], &schedule, &tasks);
        assert!(violations.is_empty());
    }

    #[test]
    fn test_check_assignment_capability_mismatch() {
        let checker = ConstraintChecker::new(Constraints::new());
        let agents = make_agents();
        let tasks = vec![TaskSpec::new("t1", vec!["python".into()])];
        let schedule = Schedule::new();
        let violations = checker.check_assignment(&tasks[0], &agents[0], &schedule, &tasks);
        assert!(!violations.is_empty());
        assert_eq!(violations[0].constraint_name, "capability_match");
    }

    #[test]
    fn test_check_assignment_capacity_exceeded() {
        let checker = ConstraintChecker::new(Constraints::new());
        let agents = make_agents(); // capacity 2
        let tasks = make_tasks();
        let mut schedule = Schedule::new();
        // Fill up capacity
        schedule.assignments.insert(
            "t0a".into(),
            Assignment {
                agent_id: "a1".into(),
                start_time: 0,
                duration: 10,
            },
        );
        schedule.assignments.insert(
            "t0b".into(),
            Assignment {
                agent_id: "a1".into(),
                start_time: 0,
                duration: 10,
            },
        );
        // Capacity counts tasks running at once, so the start time matters.
        let full = |s: &Schedule| {
            checker
                .check_assignment(&tasks[0], &agents[0], s, &tasks)
                .iter()
                .any(|v| v.constraint_name == "capacity_limits")
        };
        schedule.assign("t1", "a1", 5, 10);
        assert!(full(&schedule));
        schedule.assign("t1", "a1", 10, 10);
        assert!(!full(&schedule));
    }

    #[test]
    fn test_check_schedule_valid() {
        let checker = ConstraintChecker::new(Constraints::new());
        let agents = make_agents();
        let tasks = make_tasks();
        let mut schedule = Schedule::new();
        schedule.assignments.insert(
            "t1".into(),
            Assignment {
                agent_id: "a1".into(),
                start_time: 0,
                duration: 10,
            },
        );
        let violations = checker.check_schedule(&schedule, &agents, &tasks);
        assert!(violations.is_empty());
    }

    #[test]
    fn test_check_schedule_deadline_violation() {
        let checker = ConstraintChecker::new(Constraints::new());
        let agents = make_agents();
        let tasks = vec![TaskSpec::new("t1", vec!["rust".into()])
            .with_deadline(5)
            .with_duration(10)];
        let mut schedule = Schedule::new();
        schedule.assignments.insert(
            "t1".into(),
            Assignment {
                agent_id: "a1".into(),
                start_time: 0,
                duration: 10,
            },
        );
        let violations = checker.check_schedule(&schedule, &agents, &tasks);
        assert!(violations.iter().any(|v| v.constraint_name == "deadline"));
    }

    #[test]
    fn test_compute_cost_prefers_higher_preference() {
        let checker = ConstraintChecker::new(Constraints::new());
        let agents = make_agents();
        let tasks = make_tasks();
        let mut schedule = Schedule::new();
        schedule.assignments.insert(
            "t1".into(),
            Assignment {
                agent_id: "a1".into(),
                start_time: 0,
                duration: 10,
            },
        );
        let cost = checker.compute_cost(&schedule, &agents, &tasks);
        // Should be negative (beneficial) due to high preference
        assert!(cost < 0.0);
    }
}
