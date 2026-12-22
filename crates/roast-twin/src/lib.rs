//! Digital twin: the thermal model of a drum roaster.
//!
//! A two-node heat model (drum and beans) with a lagging probe, moisture
//! evaporation and a mild exotherm around first crack. The simulator
//! (`roast-driver`) runs on it, and predictions are made with it. The twin only
//! computes: it has no clock, does no I/O and never commands an actuator
//! (ADR 0025).
//!
//! [`ThermalParams`] describes a machine, [`ThermalState`] where it is now,
//! and [`step`] and [`advance`] move the state on under constant [`Inputs`].

mod model;

pub use model::{Inputs, STEP_S, ThermalParams, ThermalState, advance, step};
