use crate::types::{Correction, Urgency};
use serde::{Deserialize, Serialize};

// ── Regulator trait ──────────────────────────────────────────────────

pub trait Regulator: Send + Sync {
    fn metric_name(&self) -> &str;
    fn regulate(&self, current: f64, setpoint: f64) -> Correction;
}

// ── PIDRegulator ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PIDRegulator {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    #[serde(default)]
    pub integral: f64,
    #[serde(default)]
    pub prev_error: f64,
}

impl PIDRegulator {
    pub fn new(kp: f64, ki: f64, kd: f64) -> Self {
        Self {
            kp,
            ki,
            kd,
            integral: 0.0,
            prev_error: 0.0,
        }
    }

    /// Stateful correction: updates the integral and previous error.
    /// If the inputs or the result are not finite, the action is `"unknown"`
    /// and the state is left as it was.
    pub fn regulate_mut(&mut self, current: f64, setpoint: f64) -> Correction {
        let error = setpoint - current;
        let integral = self.integral + error;
        let derivative = error - self.prev_error;
        let output = self.kp * error + self.ki * integral + self.kd * derivative;
        if !(error.is_finite() && integral.is_finite() && output.is_finite()) {
            return unknown("");
        }
        self.integral = integral;
        self.prev_error = error;
        pid_correction(output, error)
    }

    /// Run the controller for `steps` steps on the plant `value += output` and
    /// return the last value. This does not check that it converged.
    ///
    /// `None` if a value is not finite (bad input, or the loop diverged) or
    /// `steps` is above [`Self::MAX_STEPS`].
    pub fn simulate_convergence(
        &mut self,
        setpoint: f64,
        initial: f64,
        steps: usize,
    ) -> Option<f64> {
        if !(setpoint.is_finite() && initial.is_finite()) || steps > Self::MAX_STEPS {
            return None;
        }
        let mut current = initial;
        for _ in 0..steps {
            let c = self.regulate_mut(current, setpoint);
            match c.action.as_str() {
                "increase" => current += c.magnitude,
                "decrease" => current -= c.magnitude,
                "maintain" => {}
                _ => return None,
            }
            if !current.is_finite() {
                return None;
            }
            // Clamp integral windup
            self.integral = self.integral.clamp(-1000.0, 1000.0);
        }
        Some(current)
    }

    /// Largest `steps` that [`Self::simulate_convergence`] will run.
    pub const MAX_STEPS: usize = 10_000_000;
}

fn unknown(metric: &str) -> Correction {
    Correction::new(metric, "unknown", 0.0, Urgency::Critical)
}

fn pid_correction(output: f64, error: f64) -> Correction {
    let action = if output > 0.0 {
        "increase"
    } else if output < 0.0 {
        "decrease"
    } else {
        "maintain"
    };
    let urgency = Urgency::from_deviation(error.abs(), 1.0);
    Correction::new("", action, output.abs(), urgency)
}

impl Regulator for PIDRegulator {
    fn metric_name(&self) -> &str {
        ""
    }

    fn regulate(&self, current: f64, setpoint: f64) -> Correction {
        let error = setpoint - current;
        let output = self.kp * error;
        if !(error.is_finite() && output.is_finite()) {
            return unknown("");
        }
        pid_correction(output, error)
    }
}

// ── BangBangRegulator ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BangBangRegulator {
    pub threshold: f64,
    pub metric: String,
}

impl BangBangRegulator {
    pub fn new(metric: impl Into<String>, threshold: f64) -> Self {
        Self {
            threshold,
            metric: metric.into(),
        }
    }
}

impl Regulator for BangBangRegulator {
    fn metric_name(&self) -> &str {
        &self.metric
    }

    fn regulate(&self, current: f64, setpoint: f64) -> Correction {
        if !((current - setpoint).is_finite() && self.threshold >= 0.0) {
            return unknown(&self.metric);
        }
        let lower = setpoint - self.threshold;
        let upper = setpoint + self.threshold;

        if current < lower {
            Correction::new(
                &self.metric,
                "turn_on",
                (setpoint - current).abs(),
                Urgency::High,
            )
        } else if current > upper {
            Correction::new(
                &self.metric,
                "turn_off",
                (current - setpoint).abs(),
                Urgency::High,
            )
        } else {
            Correction::new(&self.metric, "maintain", 0.0, Urgency::Low)
        }
    }
}

// ── ThresholdRegulator ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThresholdRegulator {
    pub metric: String,
    /// (low_bound, high_bound, action) — zones sorted by low_bound
    pub zones: Vec<(f64, f64, String)>,
}

impl ThresholdRegulator {
    pub fn new(metric: impl Into<String>, zones: Vec<(f64, f64, String)>) -> Self {
        let mut zones = zones;
        zones.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            metric: metric.into(),
            zones,
        }
    }
}

impl Regulator for ThresholdRegulator {
    fn metric_name(&self) -> &str {
        &self.metric
    }

    fn regulate(&self, current: f64, _setpoint: f64) -> Correction {
        for (low, high, action) in &self.zones {
            if *low <= current && current < *high {
                return Correction::new(&self.metric, action, 0.0, Urgency::Medium);
            }
        }
        Correction::new(&self.metric, "unknown_zone", 0.0, Urgency::Critical)
    }
}
