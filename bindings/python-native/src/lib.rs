//! PyO3 native embedding layer for `eggchaos-embed`.
//!
//! Macro-generated FFI glue is the only allowed `unsafe`; handwritten
//! `unsafe` remains denied.
#![deny(unsafe_code)]

use pyo3::prelude::*;

mod bridge;
mod convert;

use bridge::{
    Fault, NativeBindError, NativeConflictError, NativeError, NativeInternalError,
    NativeLifecycleError, NativeNotFoundError, NativeUnsupportedError, NativeValidationError,
    Service,
};

/// Native in-process eggchaos service for Python test harnesses.
// The macro-generated FFI glue is the only item allowed to contain `unsafe`.
#[allow(unsafe_code)]
#[pymodule]
fn eggchaos_native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Service>()?;
    module.add_class::<Fault>()?;
    module.add("NativeError", module.py().get_type::<NativeError>())?;
    module.add(
        "NativeValidationError",
        module.py().get_type::<NativeValidationError>(),
    )?;
    module.add(
        "NativeNotFoundError",
        module.py().get_type::<NativeNotFoundError>(),
    )?;
    module.add(
        "NativeConflictError",
        module.py().get_type::<NativeConflictError>(),
    )?;
    module.add(
        "NativeUnsupportedError",
        module.py().get_type::<NativeUnsupportedError>(),
    )?;
    module.add(
        "NativeLifecycleError",
        module.py().get_type::<NativeLifecycleError>(),
    )?;
    module.add("NativeBindError", module.py().get_type::<NativeBindError>())?;
    module.add(
        "NativeInternalError",
        module.py().get_type::<NativeInternalError>(),
    )?;
    Ok(())
}
