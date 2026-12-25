"""Native in-process eggchaos service for Python test harnesses.

Use when the test process needs to own the service lifecycle without an
admin HTTP hop::

    from eggchaos_native import Service
    with Service(seed=7) as chaos:
        chaos.create_proxy(name="redis", listen="127.0.0.1:0", upstream="127.0.0.1:6379")
"""

from .eggchaos_native import (
    Fault,
    NativeBindError,
    NativeConflictError,
    NativeError,
    NativeInternalError,
    NativeLifecycleError,
    NativeNotFoundError,
    NativeUnsupportedError,
    NativeValidationError,
    Service,
)

__all__ = [
    "Fault",
    "NativeBindError",
    "NativeConflictError",
    "NativeError",
    "NativeInternalError",
    "NativeLifecycleError",
    "NativeNotFoundError",
    "NativeUnsupportedError",
    "NativeValidationError",
    "Service",
]
