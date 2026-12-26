# Changelog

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
