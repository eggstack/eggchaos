//! Scenario v2 source language for bounded, sequential fault schedules.
//! Compilation expands phases into an ordered event tape with absolute offsets.

use serde::{Deserialize, Serialize};

use crate::ScenarioAction;

use super::error::ScheduleError;

/// Maximum number of compiled events.
pub const MAX_COMPILED_EVENTS: usize = 1024;
/// Maximum number of top-level phases or repeat-block phases.
pub const MAX_PHASES: usize = 256;
/// Maximum number of actions a single phase may carry.
pub const MAX_PHASE_ACTIONS: usize = 64;
/// Maximum finite repeat count of the repeat block (one level).
pub const MAX_REPEAT_COUNT: u32 = 64;
/// Maximum byte length of an optional phase name.
pub const MAX_PHASE_NAME_BYTES: usize = 128;

/// Schedule schema version. Anything else is rejected by `compile_schedule`.
pub const SCHEDULE_SCHEMA_VERSION: u32 = 2;

/// Controls how schedule events handle external policy changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IsolationPolicyV2 {
    /// Fail if a resource changes after its initial snapshot.
    Strict,
    /// Base each event on the plan current at firing time.
    Live,
}

impl Default for IsolationPolicyV2 {
    fn default() -> Self {
        Self::Strict
    }
}

/// Cleanup policy for a v2 run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CleanupPolicyV2 {
    /// Restore the originally snapshotted directional plans.
    RestoreInitial,
    /// Leave the last successfully published plans in place.
    Leave,
}

impl Default for CleanupPolicyV2 {
    fn default() -> Self {
        Self::RestoreInitial
    }
}

/// Named sequential phase whose actions run at its start.
/// Zero-duration phases preserve source order in compiled event indices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchedulePhaseV2 {
    /// Optional bounded human-readable label. Used as presentation evidence
    /// only; it does NOT participate in the schedule fingerprint.
    #[serde(default)]
    pub name: Option<String>,
    /// Phase duration in nanoseconds. Added to the schedule cursor at the
    /// end of the phase. May be zero.
    pub duration_ns: u64,
    /// Actions to apply at phase start, in source order. Must be non-empty.
    pub actions: Vec<ScenarioAction>,
}

/// Optional one-level finite repetition of a bounded phase group.
///
/// Empty schedules without this block are rejected by the compiler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleRepeatV2 {
    /// Number of repetitions. Must be in `1..=MAX_REPEAT_COUNT`.
    pub count: u32,
    /// Phases inside the repeat block. Must be non-empty and bounded.
    pub phases: Vec<SchedulePhaseV2>,
}

/// Scenario v2 source document.
/// Randomness derives from the seed, execution key, fingerprint, and event index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioScheduleV2 {
    /// Document schema version. Must equal `SCHEDULE_SCHEMA_VERSION`.
    pub version: u32,
    /// Explicit run seed (mixes into v2 policy namespaces).
    pub seed: u64,
    /// Explicit execution key (selects another deterministic realization).
    pub execution_key: u64,
    /// Isolation policy for the run. Defaults to strict.
    #[serde(default)]
    pub isolation: IsolationPolicyV2,
    /// Cleanup policy for the run. Defaults to `restore-initial`.
    #[serde(default)]
    pub cleanup: CleanupPolicyV2,
    /// Ordered top-level phases. May be empty only when `repeat` provides
    /// the entire schedule.
    #[serde(default)]
    pub phases: Vec<SchedulePhaseV2>,
    /// Optional single-level finite repeat block.
    #[serde(default)]
    pub repeat: Option<ScheduleRepeatV2>,
}

impl ScenarioScheduleV2 {
    /// Validate structural bounds before compilation.
    pub fn check_structure(&self) -> Result<(), ScheduleError> {
        if self.version != SCHEDULE_SCHEMA_VERSION {
            return Err(ScheduleError::UnsupportedVersion(self.version));
        }
        if self.phases.len() > MAX_PHASES {
            return Err(ScheduleError::TooManyPhases {
                got: self.phases.len(),
            });
        }
        if let Some(repeat) = &self.repeat {
            if repeat.count == 0 || repeat.count > MAX_REPEAT_COUNT {
                return Err(ScheduleError::RepeatOutOfRange { got: repeat.count });
            }
            if repeat.phases.len() > MAX_PHASES {
                return Err(ScheduleError::TooManyRepeatPhases {
                    got: repeat.phases.len(),
                });
            }
        }
        for phase in &self.phases {
            validate_phase_bounds(phase)?;
        }
        if let Some(repeat) = &self.repeat {
            if repeat.phases.is_empty() {
                return Err(ScheduleError::EmptySchedule);
            }
            for phase in &repeat.phases {
                validate_phase_bounds(phase)?;
            }
        }
        if self.phases.is_empty() && self.repeat.is_none() {
            return Err(ScheduleError::EmptySchedule);
        }
        Ok(())
    }
}

fn validate_phase_bounds(phase: &SchedulePhaseV2) -> Result<(), ScheduleError> {
    if phase.actions.is_empty() {
        return Err(ScheduleError::EmptyPhase);
    }
    if phase.actions.len() > MAX_PHASE_ACTIONS {
        return Err(ScheduleError::TooManyPhaseActions {
            got: phase.actions.len(),
        });
    }
    if matches!(&phase.name, Some(name) if name.is_empty() || name.len() > MAX_PHASE_NAME_BYTES) {
        return Err(ScheduleError::InvalidPhaseName);
    }
    Ok(())
}
