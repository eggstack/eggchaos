use std::num::Wrapping;

use serde::{Deserialize, Serialize};

use crate::{Direction, FaultId, RngVersion};

/// Replay metadata for a connection-local deterministic RNG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RngEvidence {
    /// Algorithm version.
    pub version: RngVersion,
    /// Stable derived seed.
    pub seed: u64,
}

/// Derive a stable sub-seed from explicit identity components.
pub fn derive_seed(
    run_seed: u64,
    proxy: &str,
    connection_key: u64,
    direction: Direction,
    fault: &FaultId,
) -> u64 {
    let mut h = Wrapping(run_seed) + Wrapping(0x9e37_79b9_7f4a_7c15);
    for byte in proxy.as_bytes() {
        h += Wrapping(u64::from(*byte) + 0x100);
        h ^= h >> 30;
        h *= Wrapping(0xbf58_476d_1ce4_e5b9);
    }
    // Domain separator + length prefixing so `(proxy, fault)` pairs like
    // ("ab","c") and ("a","bc") cannot collide.
    h += Wrapping(0xff);
    h ^= h >> 29;
    h *= Wrapping(0xbf58_476d_1ce4_e5b9);
    h += Wrapping((proxy.len() as u64).rotate_left(19) + 0xa0);
    h ^= h >> 27;
    h *= Wrapping(0x94d0_49bb_1331_11eb);
    for byte in fault.as_str().as_bytes() {
        h += Wrapping(u64::from(*byte) + 0x100);
        h ^= h >> 30;
        h *= Wrapping(0xbf58_476d_1ce4_e5b9);
    }
    h += Wrapping((fault.as_str().len() as u64).rotate_left(23) + 0xb0);
    h ^= h >> 27;
    h *= Wrapping(0x94d0_49bb_1331_11eb);
    h += Wrapping(connection_key.rotate_left(17));
    h += Wrapping(match direction {
        Direction::Upstream => 0x5550,
        Direction::Downstream => 0x444e,
    });
    splitmix(h.0)
}

fn splitmix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = value;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Derive a policy seed namespace from `(scenario_seed, run_id, event_index)`.
/// The result is independent of scheduling and wall-clock time.
pub fn derive_policy_seed(scenario_seed: u64, run_id: u64, event_index: u64) -> u64 {
    let mut h = Wrapping(scenario_seed) + Wrapping(0x9e37_79b9_7f4a_7c15);
    h += Wrapping(run_id.rotate_left(13) + 0x100);
    h ^= h >> 29;
    h *= Wrapping(0xbf58_476d_1ce4_e5b9);
    h += Wrapping(event_index.rotate_left(31) + 0x200);
    h ^= h >> 27;
    h *= Wrapping(0x94d0_49bb_1331_11eb);
    splitmix(h.0 ^ 0x51ed_ee15_5eed_5eed)
}

/// Derive a schedule policy namespace from portable scenario identity.
///
/// The result depends on the scenario seed, execution key, schedule
/// fingerprint, and compiled-event index; it excludes daemon run ID and time.
pub fn derive_schedule_policy_seed(
    scenario_seed: u64,
    execution_key: u64,
    schedule_fingerprint: [u8; 32],
    compiled_event_index: u64,
) -> u64 {
    let mut h = Wrapping(scenario_seed) + Wrapping(0x9e37_79b9_7f4a_7c15);
    h += Wrapping(execution_key.rotate_left(7) + 0x100);
    h ^= h >> 29;
    h *= Wrapping(0xbf58_476d_1ce4_e5b9);
    // Mix the 32-byte schedule fingerprint into the fold in 8-byte lanes
    // so the final digest contributes regardless of hash bit rotation.
    for chunk in schedule_fingerprint.chunks(8) {
        let mut lane = [0u8; 8];
        for (slot, byte) in lane.iter_mut().zip(chunk.iter()) {
            *slot = *byte;
        }
        h += Wrapping(u64::from_le_bytes(lane).rotate_left(11) + 0x300);
        h ^= h >> 23;
        h *= Wrapping(0x94d0_49bb_1331_11eb);
    }
    h += Wrapping(compiled_event_index.rotate_left(23) + 0x400);
    h ^= h >> 27;
    h *= Wrapping(0x94d0_49bb_1331_11eb);
    splitmix(h.0 ^ 0x547c_0dec_0dec_0dec)
}
/// Derive an independent deterministic chunk-decision seed for stream loss.
/// Chunk decisions stay independent of caller write fragmentation.
pub fn derive_stream_loss_seed(
    run_seed: u64,
    proxy: &str,
    connection_key: u64,
    direction: Direction,
    fault: &FaultId,
) -> u64 {
    derive_seed(run_seed, proxy, connection_key, direction, fault)
        .wrapping_add(0x5752_4d5f_4348_554e)
}

/// Deterministic SplitMix64-v1 generator for connection-local fault decisions.
#[derive(Debug, Clone)]
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    /// Create a generator from a frozen seed.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }
    /// Return the next raw value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        splitmix(self.state)
    }
    /// Return a value in `[0, upper)`, or zero when `upper` is zero.
    /// Uses modulo reduction and always advances the RNG.
    pub fn below(&mut self, upper: u64) -> u64 {
        if upper == 0 {
            self.next_u64();
            0
        } else {
            self.next_u64() % upper
        }
    }
    /// Return an unbiased-ish deterministic probability decision using integer thresholds.
    // Probability is in [0, 1); this conversion defines its integer threshold.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn bernoulli(&mut self, probability: f64) -> bool {
        if probability.is_nan() || probability <= 0.0 {
            return false;
        }
        if probability >= 1.0 {
            return true;
        }
        let threshold = (probability * (u64::MAX as f64)) as u64;
        self.next_u64() < threshold
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FaultId;

    #[test]
    fn golden_vectors_are_stable() {
        let mut rng = DeterministicRng::new(42);
        assert_eq!(rng.next_u64(), 2_949_826_092_126_892_291);
        assert_eq!(rng.next_u64(), 5_139_283_748_462_763_858);
        let id = FaultId::new("latency").unwrap();
        assert_eq!(
            derive_seed(42, "proxy", 7, Direction::Upstream, &id),
            1_461_454_122_856_154_019
        );
    }

    #[test]
    fn proxy_fault_domain_separation_has_no_concatenation_collision() {
        let ab_c = derive_seed(
            42,
            "ab",
            7,
            Direction::Upstream,
            &FaultId::new("c").unwrap(),
        );
        let a_bc = derive_seed(
            42,
            "a",
            7,
            Direction::Upstream,
            &FaultId::new("bc").unwrap(),
        );
        assert_ne!(ab_c, a_bc);
    }

    #[test]
    fn policy_seed_derivation_is_stable_and_sensitive() {
        assert_eq!(derive_policy_seed(7, 1, 0), 4_026_889_766_568_732_747);
        assert_eq!(derive_policy_seed(7, 1, 1), 11_250_473_848_183_634_583);
        assert_eq!(derive_policy_seed(8, 1, 0), 3_937_417_822_122_820_953);
    }

    #[test]
    fn schedule_policy_seed_derivation_is_stable_and_sensitive() {
        let fingerprint_a: [u8; 32] = [
            0x9c, 0x4f, 0x83, 0x42, 0xfe, 0x16, 0xa1, 0x07, 0xd2, 0x10, 0x70, 0x7f, 0x82, 0x2b,
            0x42, 0x71, 0x01, 0xee, 0x55, 0x9c, 0x18, 0xab, 0x2d, 0xe3, 0x7c, 0x6f, 0x4d, 0x14,
            0x29, 0xc7, 0x73, 0x90,
        ];
        let fingerprint_b: [u8; 32] = {
            let mut next = fingerprint_a;
            next[0] ^= 0x01;
            next[31] ^= 0x80;
            next
        };
        assert_eq!(
            derive_schedule_policy_seed(7, 1, fingerprint_a, 0),
            11_956_359_045_004_790_358
        );
        assert_eq!(
            derive_schedule_policy_seed(7, 1, fingerprint_a, 1),
            10_516_128_691_288_792_563
        );
        assert_eq!(
            derive_schedule_policy_seed(8, 1, fingerprint_a, 0),
            3_838_218_024_120_561_196
        );
        assert_ne!(
            derive_schedule_policy_seed(7, 2, fingerprint_a, 0),
            derive_schedule_policy_seed(7, 1, fingerprint_a, 0),
            "execution_key must be a derivation input"
        );
        assert_ne!(
            derive_schedule_policy_seed(7, 1, fingerprint_b, 0),
            derive_schedule_policy_seed(7, 1, fingerprint_a, 0),
            "schedule_fingerprint must be a derivation input"
        );
        assert_ne!(
            derive_schedule_policy_seed(7, 1, fingerprint_a, 1),
            derive_schedule_policy_seed(7, 1, fingerprint_a, 0),
            "compiled_event_index must be a derivation input"
        );
        assert_eq!(derive_policy_seed(7, 1, 0), 4_026_889_766_568_732_747);
        assert_eq!(derive_policy_seed(7, 1, 1), 11_250_473_848_183_634_583);
    }
}
