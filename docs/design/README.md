# Native design

These documents define empack's authoring, distribution and installed-instance contracts for the checked-out native implementation. Start with [usage](../usage.md) for commands and workflows. Types in design examples name semantic boundaries; generated Rust API documentation defines callable signatures.

- [Decisions](decisions.md): product scope and defaults.
- [Features](features.md): preserved capabilities and consumer obligations.
- [Architecture](architecture.md): crates, ports and authority.
- [Authoring](authoring.md): schema expansion, selection policy, editing and inspection.
- [Java selection](java.md): historical minimums, admitted majors, preference and runtime checks.
- [Bootstrap](bootstrap.md): exact native engine selection, shared cache and Java delegation.
- [Model](model.md): identities, authoring documents, release and instance values.
- [Planning](planning.md): read sets, grants and postconditions.
- [Assessment](assessment.md): provider update evidence and explicit runtime migration.
- [Workspace inspection](status.md): local project and installed-instance status.
- [Pending inputs](pending.md): saved work, exact input selectors, resume and discard.
- [Instances](instances.md): three-way reconciliation, choices and launch eligibility.
- [Releases](releases.md): distribution, signatures and channels.
- [Automation](automation.md): generated workflows, installation and release assets.
- [Consumers](builds.md): format projections and runtime recipes.
- [API](api.md): requests, outcomes, decisions and host wiring.
- [Acquisition](acquisition.md): provider resolution, imports, downloads and leases.
- [Filesystem](filesystem.md): native roots, path safety and private staging.
- [Publication](publication.md): durable application, recovery and retention.
- [Runtime](runtime.md): async ownership, cancellation and admission.
- [Verification](verification.md): evidence and conformance requirements.

Use the contracts with the implementation checked out alongside them. Run-specific observations belong in their CI evidence or task record; they do not change a contract by appearing in a report.
