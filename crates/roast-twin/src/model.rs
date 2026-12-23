//! The thermal model: parameters, state, inputs and the step.

/// The time step the model is integrated with, seconds.
pub const STEP_S: f64 = 0.1;

/// The constants of the model for one machine.
///
/// The default is the Skywalker Cubean+, fitted to four real roasts of about
/// 200 g and to the empty drum (`docs/research/simulator-calibration.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalParams {
    /// Room temperature, also that of the green beans at CHARGE, °C.
    pub ambient_c: f64,
    /// Heater power at 100 % burner, W.
    pub heater_w: f64,
    /// Heat capacity of the drum and the air in it, J/K.
    pub drum_j_per_k: f64,
    /// Losses grow faster than the temperature: `loss_w * ΔT^loss_exponent`.
    pub loss_w: f64,
    pub loss_exponent: f64,
    /// How much the air flow adds to the losses (at 100 % air: this fraction
    /// more).
    pub air_loss: f64,
    /// Heat flow from the drum to the beans, W/K.
    pub bean_transfer_w_per_k: f64,
    /// How much the air flow adds to the heat flow to the beans (at 100 % air:
    /// this fraction more).
    pub air_transfer: f64,
    /// Effective heat capacity of the batch as the probe sees it warm up, per
    /// kg of green beans (well above the beans' own: it stands for everything
    /// that warms with them).
    pub bean_j_per_kg_k: f64,
    /// Water in the green beans, as a share of their weight.
    pub green_moisture_share: f64,
    /// Heat it takes to evaporate the water, J/kg.
    pub latent_j_per_kg: f64,
    /// Heat that goes into evaporation, per K above `evaporation_from_c`.
    pub evaporation_w_per_k: f64,
    /// Bean temperature evaporation starts at, °C.
    pub evaporation_from_c: f64,
    /// Evaporation stops growing this far above its start, K.
    pub evaporation_span_k: f64,
    /// Heat the beans release between `exotherm_from_c` and `exotherm_to_c`, W.
    pub exotherm_w: f64,
    pub exotherm_from_c: f64,
    pub exotherm_to_c: f64,
    /// The probe sits in the beans: this share of its reading is theirs, the
    /// rest the drum's.
    pub probe_bean_share: f64,
    /// Lag of the probe (first order), s.
    pub probe_tau_s: f64,
}

impl ThermalParams {
    /// The burner that holds the empty drum at this temperature, percent.
    #[must_use]
    pub fn holding_burner(&self, drum_c: f64, air: f64) -> f64 {
        let loss = self.loss_w
            * (1.0 + self.air_loss * air / 100.0)
            * (drum_c - self.ambient_c).max(0.0).powf(self.loss_exponent);
        (loss / self.heater_w * 100.0).clamp(0.0, 100.0)
    }
}

impl Default for ThermalParams {
    fn default() -> Self {
        ThermalParams {
            ambient_c: 22.0,
            heater_w: 1700.0,
            drum_j_per_k: 3431.0,
            loss_w: 0.047_66,
            loss_exponent: 1.8,
            air_loss: 1.04,
            bean_transfer_w_per_k: 6.967,
            air_transfer: 1.602,
            bean_j_per_kg_k: 6493.0,
            green_moisture_share: 0.10,
            latent_j_per_kg: 2.26e6,
            evaporation_w_per_k: 2.429,
            evaporation_from_c: 95.0,
            evaporation_span_k: 60.0,
            exotherm_w: 13.67,
            exotherm_from_c: 190.0,
            exotherm_to_c: 225.0,
            probe_bean_share: 0.9396,
            probe_tau_s: 48.04,
        }
    }
}

/// Where the machine is: the model's whole memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalState {
    /// Drum and the air in it, °C.
    pub drum_c: f64,
    /// Beans, °C; without meaning while the drum is empty.
    pub bean_c: f64,
    /// What the bean probe reads, without noise, °C.
    pub probe_c: f64,
    /// Water left in the beans, kg.
    pub moisture_kg: f64,
}

impl ThermalState {
    /// A cold, empty machine at room temperature.
    #[must_use]
    pub fn cold(params: &ThermalParams) -> Self {
        ThermalState {
            drum_c: params.ambient_c,
            bean_c: params.ambient_c,
            probe_c: params.ambient_c,
            moisture_kg: 0.0,
        }
    }

    /// The state right after `batch_kg` of green beans at room temperature
    /// went into the drum. From here on [`Inputs::batch_kg`] must be set, too.
    #[must_use]
    pub fn charged(self, params: &ThermalParams, batch_kg: f64) -> Self {
        ThermalState {
            bean_c: params.ambient_c,
            moisture_kg: batch_kg * params.green_moisture_share,
            ..self
        }
    }
}

/// What acts on the machine during a step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Inputs {
    /// Percent.
    pub burner: f64,
    /// Percent.
    pub air: f64,
    /// Green weight of the beans in the drum, kg; `0.0` is an empty drum.
    pub batch_kg: f64,
}

/// The state `dt` seconds later (explicit Euler; keep `dt` near [`STEP_S`]).
#[must_use]
pub fn step(params: &ThermalParams, state: ThermalState, inputs: &Inputs, dt: f64) -> ThermalState {
    let ThermalState {
        mut drum_c,
        mut bean_c,
        mut probe_c,
        mut moisture_kg,
    } = state;
    let beans = inputs.batch_kg > 0.0;
    let air = inputs.air / 100.0;

    let heater = params.heater_w * inputs.burner / 100.0;
    let loss = params.loss_w
        * (1.0 + params.air_loss * air)
        * (drum_c - params.ambient_c)
            .max(0.0)
            .powf(params.loss_exponent);
    let to_beans = if beans {
        params.bean_transfer_w_per_k * (1.0 + params.air_transfer * air) * (drum_c - bean_c)
    } else {
        0.0
    };
    drum_c += (heater - loss - to_beans) * dt / params.drum_j_per_k;

    if beans {
        let evaporation = if bean_c > params.evaporation_from_c && moisture_kg > 0.0 {
            (bean_c - params.evaporation_from_c).min(params.evaporation_span_k)
                * params.evaporation_w_per_k
        } else {
            0.0
        };
        let exotherm = if (params.exotherm_from_c..params.exotherm_to_c).contains(&bean_c) {
            params.exotherm_w
        } else {
            0.0
        };
        moisture_kg = (moisture_kg - evaporation * dt / params.latent_j_per_kg).max(0.0);
        let heat_capacity = inputs.batch_kg * params.bean_j_per_kg_k;
        bean_c += (to_beans - evaporation + exotherm) * dt / heat_capacity;
    }

    let target = if beans {
        params.probe_bean_share * bean_c + (1.0 - params.probe_bean_share) * drum_c
    } else {
        drum_c
    };
    probe_c += (target - probe_c) * dt / params.probe_tau_s;

    ThermalState {
        drum_c,
        bean_c,
        probe_c,
        moisture_kg,
    }
}

/// The state `seconds` later under constant inputs, in steps of [`STEP_S`]
/// (`seconds` is rounded to whole steps).
#[must_use]
pub fn advance(
    params: &ThermalParams,
    mut state: ThermalState,
    inputs: &Inputs,
    seconds: f64,
) -> ThermalState {
    let steps = (seconds / STEP_S).round().max(0.0) as u64;
    for _ in 0..steps {
        state = step(params, state, inputs, STEP_S);
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    const BATCH_KG: f64 = 0.2;

    fn inputs(burner: f64, air: f64, batch_kg: f64) -> Inputs {
        Inputs {
            burner,
            air,
            batch_kg,
        }
    }

    /// Preheat, a roast of 200 g and the empty drum after DROP: probe
    /// temperatures of the simulator before its model moved here (1.33.0),
    /// every 60 s. They change only when the default
    /// parameters or the model change on purpose.
    #[test]
    fn a_fixed_recipe_gives_the_trajectory_of_the_original_simulator() {
        // Seconds, burner, air.
        let recipe = [
            (0, 90.0, 20.0),
            (300, 38.0, 20.0),
            (600, 29.0, 20.0),
            (650, 85.0, 20.0),
            (750, 90.0, 20.0),
            (890, 85.0, 30.0),
            (1058, 70.0, 35.0),
            (1138, 45.0, 35.0),
            (1166, 40.0, 40.0),
            (1260, 0.0, 100.0),
        ];
        let (charge, drop) = (600, 1290);
        let expected = [
            33.466_893_132,
            55.501_266_569,
            79.902_663_690,
            104.057_581_559,
            127.029_011_586,
            141.992_683_676,
            149.845_459_897,
            155.356_145_264,
            159.909_370_882,
            163.920_793_751,
            88.832_694_135,
            91.329_746_396,
            108.981_727_344,
            126.422_630_618,
            141.185_269_514,
            153.993_274_794,
            164.869_176_724,
            174.248_243_045,
            182.649_919_373,
            191.349_787_800,
            197.093_899_244,
            193.995_777_494,
            181.071_776_616,
        ];

        let params = ThermalParams::default();
        let mut state = ThermalState::cold(&params);
        let mut now = Inputs::default();
        let mut probes = Vec::new();
        for t in 0..1380 {
            if let Some(&(_, burner, air)) = recipe.iter().find(|r| r.0 == t) {
                now = Inputs { burner, air, ..now };
            }
            if t == charge {
                state = state.charged(&params, BATCH_KG);
                now.batch_kg = BATCH_KG;
            }
            if t == drop {
                now.batch_kg = 0.0;
            }
            state = advance(&params, state, &now, 1.0);
            if (t + 1) % 60 == 0 {
                probes.push(state.probe_c);
            }
        }

        assert_eq!(probes.len(), expected.len());
        for (i, (probe, want)) in probes.iter().zip(expected).enumerate() {
            assert!(
                (probe - want).abs() < 1e-6,
                "{probe} °C instead of {want} °C at {} s",
                (i + 1) * 60
            );
        }
    }

    #[test]
    fn a_cold_machine_without_heat_stays_cold() {
        let params = ThermalParams::default();
        let cold = ThermalState::cold(&params);
        assert_eq!(advance(&params, cold, &inputs(0.0, 50.0, 0.0), 600.0), cold);
    }

    #[test]
    fn the_holding_burner_holds() {
        let params = ThermalParams::default();
        let hot = ThermalState {
            drum_c: 200.0,
            probe_c: 200.0,
            ..ThermalState::cold(&params)
        };
        let burner = params.holding_burner(200.0, 20.0);
        // Measured on the Cubean+: 38 %.
        assert!((burner - 38.0).abs() < 1.0, "{burner}");
        let later = advance(&params, hot, &inputs(burner, 20.0, 0.0), 300.0);
        assert!((later.probe_c - 200.0).abs() < 0.1);
    }

    #[test]
    fn a_bigger_batch_warms_more_slowly() {
        let params = ThermalParams::default();
        let hot = ThermalState {
            drum_c: 200.0,
            probe_c: 200.0,
            ..ThermalState::cold(&params)
        };
        let bean_after = |kg: f64| {
            let charged = hot.charged(&params, kg);
            advance(&params, charged, &inputs(80.0, 20.0, kg), 300.0).bean_c
        };
        assert!(bean_after(0.25) < bean_after(0.2) - 5.0);
    }

    #[test]
    fn beans_dry_out_only_when_hot() {
        let params = ThermalParams::default();
        let green = ThermalState::cold(&params).charged(&params, BATCH_KG);
        assert!((green.moisture_kg - 0.02).abs() < 1e-12);
        let after = |bean_c: f64| {
            let state = ThermalState { bean_c, ..green };
            step(&params, state, &inputs(0.0, 20.0, BATCH_KG), STEP_S).moisture_kg
        };
        assert!((after(90.0) - green.moisture_kg).abs() < 1e-15);
        assert!(after(150.0) < green.moisture_kg);
    }

    #[test]
    fn advancing_in_pieces_is_the_same_as_at_once() {
        let params = ThermalParams::default();
        let run = inputs(90.0, 20.0, 0.0);
        let cold = ThermalState::cold(&params);
        let mut pieces = cold;
        for _ in 0..60 {
            pieces = advance(&params, pieces, &run, 1.0);
        }
        assert_eq!(pieces, advance(&params, cold, &run, 60.0));
        assert_eq!(advance(&params, cold, &run, -1.0), cold);
    }
}
