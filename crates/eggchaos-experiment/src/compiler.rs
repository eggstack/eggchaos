//! Pure compiler for Scenario v2 schedules.
//! Produces an ordered event tape for the [`crate::PolicyTarget`] driver.

use crate::ScenarioAction;

use super::error::ScheduleError;
use super::source::{
    CleanupPolicyV2, IsolationPolicyV2, ScenarioScheduleV2, SchedulePhaseV2, MAX_COMPILED_EVENTS,
};

/// Compiler semantics version included in schedule fingerprints.
pub const COMPILER_SEMANTICS_VERSION: u32 = 1;

/// Stable phase identity in the compiled event tape.
#[derive(Debug, Clone, Copy, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CompiledPhaseIdentity {
    /// Top-level phase identity with its zero-based phase index.
    Top {
        /// Zero-based index of the top-level phase.
        index: u32,
    },
    /// Iteration of the repeat block, then phase index inside the block.
    Repeat {
        /// 1-based repeat iteration.
        iteration: u32,
        /// Zero-based phase index inside the repeat block.
        index: u32,
    },
}

/// One event in the compiled tape; equal offsets preserve source order.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledEventV2 {
    /// Zero-based stable index across the entire compiled tape.
    pub compiled_index: u32,
    /// Phase identity for run evidence.
    pub phase: CompiledPhaseIdentity,
    /// Absolute offset from epoch in nanoseconds.
    pub offset_ns: u64,
    /// Action to apply at this offset.
    pub action: ScenarioAction,
}

/// Immutable result of compiling a schedule.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledScenarioV2 {
    /// Frozen compiler semantics version (see `COMPILER_SEMANTICS_VERSION`).
    pub compiler_semantics_version: u32,
    /// Schedule seed.
    pub seed: u64,
    /// Schedule execution key.
    pub execution_key: u64,
    /// Isolation policy.
    pub isolation: IsolationPolicyV2,
    /// Cleanup policy.
    pub cleanup: CleanupPolicyV2,
    /// Ordered, immutable event tape.
    pub events: Vec<CompiledEventV2>,
    /// Total schedule duration in nanoseconds (sum of all phase durations,
    /// including the trailing phase which otherwise leaves no offset trace).
    pub total_duration_ns: u64,
}

fn check_event_count(count: usize) -> Result<(), ScheduleError> {
    if count > MAX_COMPILED_EVENTS {
        return Err(ScheduleError::TooManyCompiledEvents(count));
    }
    Ok(())
}

fn phase_target_offset(running: &mut u64, duration_ns: u64) -> Result<(), ScheduleError> {
    *running = running
        .checked_add(duration_ns)
        .ok_or(ScheduleError::OffsetOverflow)?;
    Ok(())
}

fn checked_add_phase_actions(
    total: usize,
    phase: &SchedulePhaseV2,
) -> Result<usize, ScheduleError> {
    total
        .checked_add(phase.actions.len())
        .ok_or(ScheduleError::TooManyCompiledEvents(
            MAX_COMPILED_EVENTS + 1,
        ))
}

/// Compile a source schedule into an ordered event tape.
/// Compilation is all-or-nothing.
#[allow(clippy::cast_possible_truncation)]
pub fn compile_schedule(source: &ScenarioScheduleV2) -> Result<CompiledScenarioV2, ScheduleError> {
    source.check_structure()?;

    let mut total: usize = 0;
    for phase in &source.phases {
        total = checked_add_phase_actions(total, phase)?;
    }
    if let Some(repeat) = &source.repeat {
        for _ in 0..repeat.count {
            for phase in &repeat.phases {
                total = checked_add_phase_actions(total, phase)?;
            }
        }
    }
    check_event_count(total)?;

    let mut events: Vec<CompiledEventV2> = Vec::with_capacity(total);
    let mut cursor_ns: u64 = 0;
    let mut compiled_index: u32 = 0;

    for (top_idx, phase) in source.phases.iter().enumerate() {
        validate_phase_actions(phase)?;
        for action in &phase.actions {
            events.push(CompiledEventV2 {
                compiled_index,
                phase: CompiledPhaseIdentity::Top {
                    index: top_idx as u32,
                },
                offset_ns: cursor_ns,
                action: action.clone(),
            });
            compiled_index += 1;
        }
        phase_target_offset(&mut cursor_ns, phase.duration_ns)?;
    }

    if let Some(repeat) = &source.repeat {
        for phase in &repeat.phases {
            validate_phase_actions(phase)?;
        }
        for iteration in 0..repeat.count {
            for (phase_idx, phase) in repeat.phases.iter().enumerate() {
                for action in &phase.actions {
                    events.push(CompiledEventV2 {
                        compiled_index,
                        phase: CompiledPhaseIdentity::Repeat {
                            iteration: iteration + 1,
                            index: phase_idx as u32,
                        },
                        offset_ns: cursor_ns,
                        action: action.clone(),
                    });
                    compiled_index += 1;
                }
                phase_target_offset(&mut cursor_ns, phase.duration_ns)?;
            }
        }
    }

    Ok(CompiledScenarioV2 {
        compiler_semantics_version: COMPILER_SEMANTICS_VERSION,
        seed: source.seed,
        execution_key: source.execution_key,
        isolation: source.isolation,
        cleanup: source.cleanup,
        events,
        total_duration_ns: cursor_ns,
    })
}

fn validate_phase_actions(phase: &SchedulePhaseV2) -> Result<(), ScheduleError> {
    for action in &phase.actions {
        match action {
            ScenarioAction::SetPlan { faults, .. } => {
                eggchaos_core::FaultPlan::new(faults.clone())
                    .map_err(|error| ScheduleError::InvalidStreamPlan(error.to_string()))?;
            }
            ScenarioAction::SetDatagramPlan { faults, .. } => {
                eggchaos_core::DatagramPlan::new(faults.clone())
                    .map_err(|error| ScheduleError::InvalidDatagramPlan(error.to_string()))?;
            }
            ScenarioAction::RemoveFault { id, .. }
            | ScenarioAction::RemoveDatagramFault { id, .. } => {
                eggchaos_core::FaultId::new(id.clone())
                    .map_err(|error| ScheduleError::InvalidStreamPlan(error.to_string()))?;
            }
        }
    }
    Ok(())
}

/// Convenience: total event count the compiler will emit (or error from).
pub fn expanded_event_count(source: &ScenarioScheduleV2) -> usize {
    let phase_actions = |phases: &[SchedulePhaseV2]| -> usize {
        phases.iter().fold(0usize, |count, phase| {
            count.saturating_add(phase.actions.len())
        })
    };
    let top = phase_actions(&source.phases);
    let repeated = source.repeat.as_ref().map_or(0, |repeat| {
        phase_actions(&repeat.phases).saturating_mul(repeat.count as usize)
    });
    top.saturating_add(repeated)
}
