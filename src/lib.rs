//! # constraint-schedule
//!
//! **Constraint-satisfaction scheduling for agent task allocation — Exhaustive CSP solver with forward checking, and simulated annealing optimization.**
//!
//! When a fleet of agents needs to handle a pile of tasks — each with skill requirements,
//! deadlines, and dependencies — the combinatorial explosion of possible assignments makes
//! brute force impossible. This crate treats scheduling as a Constraint Satisfaction Problem
//! (CSP) and solves it with a layered pruning strategy:
//!
//! 1. **Ordering**: earliest deadline first, then the most constrained task (MRV)
//! 2. **Backtracking** over task order and agent, each task at its earliest start
//! 3. **Forward Checking** abandons a branch once any task can no longer meet its deadline
//! 4. **Simulated Annealing** optimizes valid schedules for soft preferences (agent affinity, load balancing, deadline slack)
//!
//! # Quick Example
//!
//! ```
//! use constraint_schedule::*;
//!
//! let agents = vec![
//!     AgentProfile::new("alice", vec!["rust".into()], 2),
//!     AgentProfile::new("bob", vec!["python".into()], 3),
//! ];
//!
//! let tasks = vec![
//!     TaskSpec::new("build-api", vec!["rust".into()])
//!         .with_deadline(100).with_duration(20),
//!     TaskSpec::new("train-model", vec!["python".into()])
//!         .with_deadline(80).with_duration(30),
//! ];
//!
//! let solver = CSPSolver::new();
//! let result = solver.solve(&agents, &tasks);
//! assert!(result.schedule.is_some());
//! ```
//!
//! # Modules
//!
//! - [`agent`] — Agent profiles with capabilities, capacity, and preferences
//! - [`task`] — Task specifications with requirements, deadlines, and dependencies
//! - [`constraint`] — Hard and soft constraint definitions and checking
//! - [`schedule`] — Schedule representation and validation
//! - [`solver`] — CSP solver with backtracking and forward checking
//! - [`optimize`] — Schedule optimizer using simulated annealing

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

pub mod agent;
pub mod constraint;
pub mod optimize;
pub mod schedule;
pub mod solver;
pub mod task;

pub use agent::AgentProfile;
pub use constraint::{ConstraintChecker, ConstraintViolation, Constraints};
pub use optimize::{AnnealingConfig, OptimizationResult, ScheduleOptimizer};
pub use schedule::{Assignment, ConflictType, Schedule, ScheduleConflict};
pub use solver::{CSPSolver, SolverResult, MAX_TASKS};
pub use task::{TaskSpec, TaskState};
