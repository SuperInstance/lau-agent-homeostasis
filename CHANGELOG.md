# Changelog

## 0.2.0

- `HomeostasisController::update` returns corrections. It always returned an empty list.
- Missing and non-finite readings are unknown, not balanced or healthy: `is_in_balance` is false, `health_score` and `deviation` are NaN, `StressResponse` answers `Unknown`.
- A zero tolerance with a deviation no longer scores 1.0.
- `AlertSystem::check` keeps one alert per excursion instead of adding one per call. Alert ids stay unique after save and load.
- `PIDRegulator` keeps its integral and previous error when saved.
- Breaking: `set_setpoint` returns `Result`; `simulate_convergence` and `VitalSigns::from_readings` return `Option`; `Alert` has a `resolved` field; `StressAction` has `Unknown`; `CircadianRhythm::setpoint_at` is NaN for a metric with no base.
- Old tests that expected a pass for missing values were corrected.
