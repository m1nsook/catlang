# Architecture decision register

Status: Active register. See individual ADRs for decision scope and outstanding validation.

Record each significant choice in an ADR with context, requirements, alternatives, evidence, decision, consequences, validation and reconsideration conditions. Use status: Open, Proposed, Accepted, Rejected or Superseded. Technical decisions may be accepted under the owner's delegated authority once their rationale and sufficient supporting evidence are documented; link experimental evidence and related issues. The owner retains final authority over product direction, licensing and releases. Record unresolved validation requirements explicitly.

| ID | Subject | Status |
| --- | --- | --- |
| [ADR-0001](0007-0013-foundation.md) | Language identity and target audience | Accepted (validation pending) |
| [ADR-0002](0007-0013-foundation.md) | Core design principles and minimum executable slice | Accepted (validation pending) |
| [ADR-0003](0003-technology-stack.md) | Implementation language and technology stack | Accepted (validation pending) |
| [ADR-0004](0004-execution-model.md) | Execution model and initial backend | Accepted (validation pending) |
| [ADR-0005](0005-type-system.md) | Type system and inference | Accepted (validation pending) |
| [ADR-0006](0006-memory-management.md) | Memory and resource management | Accepted (validation pending) |
| [ADR-0007](0007-0013-foundation.md) | Runtime architecture and lifecycle | Accepted (validation pending) |
| [ADR-0008](0007-0013-foundation.md) | Intermediate representation | Accepted (validation pending) |
| [ADR-0009](0007-0013-foundation.md) | Embedding and foreign function interface | Accepted (validation pending) |
| [ADR-0010](0007-0013-foundation.md) | Error handling and failure semantics | Accepted (validation pending) |
| [ADR-0011](0007-0013-foundation.md) | Concurrency and scheduling | Accepted (validation pending) |
| [ADR-0012](0007-0013-foundation.md) | Security and isolation | Accepted (validation pending) |
| [ADR-0013](0007-0013-foundation.md) | Modules, packages and dependencies | Accepted (validation pending) |
| [ADR-0014](0014-licensing.md) | Licensing and distribution | Accepted |

## Established project constraints

The language is general-purpose and independent; the Cyberpunk SDK is developed separately. The .bw extension, bwc compiler name, open-source development intention and 2027 functional target are owner requirements, not technology selections. Ease of use and intelligent, predictable defaults are explicit product requirements; the technical means of achieving them remain open.

## ADR template

- Title and ID
- Status and date
- Context and constraints
- Candidate alternatives
- Evidence and reproducibility
- Decision and justification
- Positive and negative consequences
- Validation criteria
- Conditions for reconsideration
