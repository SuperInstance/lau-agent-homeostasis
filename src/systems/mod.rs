use crate::types::{Alert, StressAction, Urgency};
use crate::HomeostasisController;
use serde::{Deserialize, Serialize};

// ── AlertSystem ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertSystem {
    pub alerts: Vec<Alert>,
    pub max_alerts: usize,
    #[serde(default)]
    next_id: u64,
}

impl AlertSystem {
    pub fn new(max_alerts: usize) -> Self {
        Self {
            alerts: Vec::new(),
            max_alerts,
            next_id: 0,
        }
    }

    /// Raise one alert per excursion. While a metric stays out of band its
    /// alert is updated, not duplicated; if it gets worse it becomes active
    /// again. A metric with no finite reading gets a critical alert.
    pub fn check(&mut self, controller: &HomeostasisController) {
        let mut metrics: Vec<(&String, &f64)> = controller.setpoints.iter().collect();
        metrics.sort_by(|a, b| a.0.cmp(b.0));
        for (metric, &setpoint) in metrics {
            let current = controller.current.get(metric).copied();
            let tol = controller.tolerances.get(metric).copied();
            let (severity, message) = match (current, tol) {
                (Some(c), Some(t)) if (c - setpoint).is_finite() && t >= 0.0 => {
                    let deviation = (c - setpoint).abs();
                    if deviation <= t {
                        for a in self.alerts.iter_mut().filter(|a| &a.metric == metric) {
                            a.resolved = true;
                        }
                        continue;
                    }
                    (
                        Urgency::from_deviation(deviation, t),
                        format!("{metric} deviated by {deviation:.4} (tolerance: {t:.4})"),
                    )
                }
                _ => (Urgency::Critical, format!("{metric} is unknown")),
            };
            let open = self
                .alerts
                .iter_mut()
                .find(|a| &a.metric == metric && !a.resolved);
            if let Some(a) = open {
                if severity as u8 > a.severity as u8 {
                    a.acknowledged = false;
                }
                a.severity = severity;
                a.message = message;
            } else {
                let id = loop {
                    let id = format!("alert-{}", self.next_id);
                    self.next_id = self.next_id.wrapping_add(1);
                    if self.alerts.iter().all(|a| a.id != id) {
                        break id;
                    }
                };
                self.alerts
                    .push(Alert::new(id, metric, message, severity, 0));
            }
        }
        // Trim oldest if over max
        let excess = self.alerts.len().saturating_sub(self.max_alerts);
        self.alerts.drain(..excess);
    }

    pub fn active_alerts(&self) -> Vec<&Alert> {
        self.alerts.iter().filter(|a| !a.acknowledged).collect()
    }

    pub fn critical_alerts(&self) -> Vec<&Alert> {
        self.alerts
            .iter()
            .filter(|a| matches!(a.severity, Urgency::Critical | Urgency::High))
            .collect()
    }

    pub fn acknowledge(&mut self, id: &str) {
        if let Some(a) = self.alerts.iter_mut().find(|a| a.id == id) {
            a.acknowledged = true;
        }
    }

    pub fn clear_resolved(&mut self, controller: &HomeostasisController) {
        self.alerts.retain(|alert| {
            let setpoint = controller.setpoints.get(&alert.metric);
            let current = controller.current.get(&alert.metric);
            let tolerance = controller.tolerances.get(&alert.metric);
            match (setpoint, current, tolerance) {
                (Some(sp), Some(cur), Some(tol)) => {
                    let d = (cur - sp).abs();
                    d.is_nan() || d > *tol
                }
                _ => true, // keep if we can't determine
            }
        });
    }
}

// ── CircadianRhythm ──────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircadianRhythm {
    pub period_ms: u64,
    pub amplitude: f64,
    pub phase: f64,
    pub base_setpoints: std::collections::HashMap<String, f64>,
}

impl CircadianRhythm {
    pub fn new(period_ms: u64, amplitude: f64, phase: f64) -> Self {
        Self {
            period_ms,
            amplitude,
            phase,
            base_setpoints: std::collections::HashMap::new(),
        }
    }

    /// Sinusoidal modulation of a base setpoint.
    pub fn setpoint_at(&self, metric: &str, time_ms: u64) -> f64 {
        let base = self.base_setpoints.get(metric).copied().unwrap_or(f64::NAN);
        base + self.amplitude * self.angle(time_ms).sin()
    }

    /// Whether we're in the "active" (sin > 0) phase.
    pub fn is_active_phase(&self, time_ms: u64) -> bool {
        self.angle(time_ms).sin() > 0.0
    }

    /// NaN if the period is zero.
    fn angle(&self, time_ms: u64) -> f64 {
        let in_period = time_ms.checked_rem(self.period_ms).unwrap_or(0);
        (in_period as f64 / self.period_ms as f64) * 2.0 * std::f64::consts::PI + self.phase
    }
}

// ── StressResponse ───────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressResponse {
    pub stress_level: f64,
    pub threshold: f64,
}

impl StressResponse {
    pub fn new(threshold: f64) -> Self {
        Self {
            stress_level: 0.0,
            threshold,
        }
    }

    pub fn assess(&mut self, controller: &HomeostasisController) -> StressAction {
        let total_dev = controller.total_deviation();
        if !(total_dev.is_finite() && self.threshold >= 0.0) || controller.setpoints.is_empty() {
            return StressAction::Unknown;
        }
        self.stress_level = total_dev;

        if total_dev > self.threshold * 3.0 {
            StressAction::Emergency
        } else if total_dev > self.threshold * 2.0 {
            StressAction::Conservative
        } else if total_dev > self.threshold {
            StressAction::Accelerated
        } else {
            StressAction::Normal
        }
    }

    pub fn recover(&mut self, rate: f64) {
        if rate.is_finite() && rate >= 0.0 {
            self.stress_level = (self.stress_level - rate).max(0.0);
        }
    }
}
