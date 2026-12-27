//! Regression tests for faults in 0.1.0.
#![allow(unused_must_use, clippy::let_unit_value)]
use lau_agent_homeostasis::*;
use std::collections::HashMap;

fn ctrl(reading: Option<f64>) -> HomeostasisController {
    let mut c = HomeostasisController::new("a");
    c.set_setpoint("energy", 80.0, 5.0).unwrap();
    if let Some(r) = reading {
        c.update(&HashMap::from([("energy".to_string(), r)]));
    }
    c
}

#[test]
fn update_returns_a_correction() {
    let mut c = ctrl(None);
    let out = c.update(&HashMap::from([("energy".to_string(), 0.0)]));
    assert_eq!(out.len(), 1);
    assert_eq!(
        (out[0].action.as_str(), out[0].magnitude),
        ("increase", 80.0)
    );
}

#[test]
fn unknown_is_not_balanced() {
    for c in [
        ctrl(None),
        ctrl(Some(f64::NAN)),
        HomeostasisController::new("e"),
    ] {
        assert!(!c.is_in_balance());
        assert!(c.health_score().is_nan());
    }
}

#[test]
fn zero_tolerance_deviation_is_not_healthy() {
    let mut c = HomeostasisController::new("a");
    c.set_setpoint("x", 1.0, 0.0).unwrap();
    c.update(&HashMap::from([("x".to_string(), 100.0)]));
    assert_eq!(c.health_score(), 0.0);
}

#[test]
fn one_alert_per_excursion_and_ids_survive_save() {
    let c = ctrl(Some(0.0));
    let mut a = AlertSystem::new(100);
    a.check(&c);
    a.check(&c);
    assert_eq!(a.alerts.len(), 1);
    let mut b: AlertSystem = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    b.check(&ctrl(Some(80.0)));
    b.check(&c);
    assert_eq!(b.alerts.len(), 2);
    assert_ne!(b.alerts[0].id, b.alerts[1].id);
}

#[test]
fn nan_is_not_maintain_or_recovery() {
    let b = BangBangRegulator::new("h", 5.0);
    assert_eq!(b.regulate(f64::NAN, 80.0).action, "unknown");
    let mut s = StressResponse::new(5.0);
    s.stress_level = 20.0;
    s.recover(f64::NAN);
    assert_eq!(s.stress_level, 20.0);
    let mut p = PIDRegulator::new(0.1, 0.01, 0.01);
    p.regulate_mut(f64::NAN, 1.0);
    assert!(p.integral.is_finite());
}

#[test]
fn pid_state_is_saved() {
    let mut p = PIDRegulator::new(0.1, 0.01, 0.01);
    p.regulate_mut(0.0, 10.0);
    let q: PIDRegulator = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(q.integral, p.integral);
}
