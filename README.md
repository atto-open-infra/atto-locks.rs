# atto-locks.rs

Distributed mutual exclusion. Public reusable component of [Atto Open Infra](https://github.com/atto-open-infra). Linux reference implementation for cooperative local processes. Distributed capabilities below remain planned.

Use a stable private directory per resource on a local filesystem with advisory locking, atomic rename and directory sync. Provision once with create. Never replace, roll back or share the directory with untrusted writers. Scope snapshots to their originating directory. Only the stored integer is protected. External writes require their own atomic fencing. Guard release or process death relinquishes exclusion once all descriptors close. A paused holder can block progress indefinitely. On I/O error drop the guard and inspect state after reacquisition. Run `cargo test` on Linux with Rust 1.89 or newer.

## Architecture and API

Define cancellable acquire, try-acquire and release; return an affine guard with fencing epoch; specify fairness, timeout and ambiguous release semantics.

## Dependencies and boundaries

- [atto-leases.rs](https://github.com/atto-open-infra/atto-leases.rs)
- [atto-fencing.rs](https://github.com/atto-open-infra/atto-fencing.rs)

These are proposed dependencies. No private Atto Infra dependency; product control planes and billing are out of scope.

## Correctness and testing

Cancellation cannot leak ownership; test concurrent acquisition and delayed stale writers. Document failure assumptions, bounded memory, cancellation, deadlines and retry behavior. Add deterministic simulation, negative tests and formal safety/liveness models. Publish executable conformance evidence; distinguish unexecuted from passing tests.

## Implementation policy

Rust first; progressively implement components in Atto as compiler/runtime support matures. Preserve full AOT, zero-GC capable Atto execution, deterministic reclamation and single/multithread parity where applicable. Provide versioned Rust APIs and Atto bindings.

**Python is blacklisted:** no Python source, scripts, tests, benchmarks, notebooks, generators, build tools, CI/CD or Python runtime/package dependencies. Use Rust, Atto, shell or declarative tooling.

## Roadmap

1. Specify protocol, state transitions and failure model.
2. Implement minimal Rust reference and deterministic tests.
3. Qualify crash recovery, partitions and interoperability.
4. Publish stable interfaces and add Atto implementation/bindings.

## Development

Build commands will be documented once code exists. Follow organization governance; use PRs and AI model/flavor attribution. Do not claim production readiness without evidence.

## Mandatory implementation gates

- Define versioned contracts, explicit failure assumptions and compatibility before implementation.
- Atto execution is fully AOT; no interpreter fallback. JIT is limited to optimization and instrumentation. Static and dynamic linking and dispatch are permitted.
- Enforce deterministic reclamation, bounded memory and cancellation cleanup; qualify single-threaded and multithreaded execution where applicable.
- Pin and review dependencies, use least-privilege CI, prohibit secret leakage and require reproducible negative tests.
- Enforce the Python blacklist in CI, including tracked source and build dependencies; documentation alone is not enforcement.
- Record AI model/flavor in commits and PR metadata. Require reviewed changes and explicit evidence before release.
