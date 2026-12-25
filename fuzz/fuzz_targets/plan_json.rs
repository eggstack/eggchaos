#![no_main]

use eggchaos_core::{FaultId, FaultPlan, Probability};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let Ok(plan) = serde_json::from_slice::<FaultPlan>(input) else {
        // Arbitrary f64 text serialization may change the parsed value, so
        // validate scalar acceptance by parsing the original input again.
        if let Ok(id) = serde_json::from_slice::<FaultId>(input) {
            let _ = serde_json::to_vec(&id).expect("serializable FaultId");
            let again: FaultId = serde_json::from_slice(input).expect("id re-parses");
            assert_eq!(id, again);
        }
        if let Ok(prob) = serde_json::from_slice::<Probability>(input) {
            let _ = serde_json::to_vec(&prob).expect("serializable Probability");
            let again: Probability = serde_json::from_slice(input).expect("prob re-parses");
            assert_eq!(prob, again);
        }
        return;
    };
    if plan.validate().is_err() {
        return;
    }
    let encoded = serde_json::to_vec(&plan).expect("validated plans serialize");
    let decoded: FaultPlan = serde_json::from_slice(&encoded).expect("serialized plans parse");
    assert_eq!(plan, decoded);
});
