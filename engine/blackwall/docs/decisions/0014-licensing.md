# ADR-0014 — Licensing and distribution

Status: Accepted by project owner
Date: 28 November 2026

## Decision

Original Blackwall repository software and documentation are dual-licensed under the MIT License or Apache License, Version 2.0, at the recipient's option. SPDX expression: `MIT OR Apache-2.0`. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

Future Cargo package metadata should use `license = "MIT OR Apache-2.0"`. Third-party materials retain their applicable licenses; evaluate compatibility and preserve required notices before incorporating them. The separately developed Cyberpunk SDK is outside this decision.

## Rationale and alternatives

MIT is simple and permissive. Apache-2.0 additionally contains an express patent grant and associated termination provisions. Dual licensing gives recipients a choice while supporting commercial and open-source embedding. MIT alone, Apache-2.0 alone and copyleft licensing were considered. The latter can impose source-distribution obligations on covered derivatives, which is not the desired default for this project.

## Consequences

Recipients may modify and redistribute Blackwall under either license, subject to its terms, including in proprietary products. Blackwall does not claim ownership of programs merely because they are written in the language. Distribution of Blackwall runtime or library code must comply with the relevant license terms. This decision does not grant independent trademark rights.

Contributions are expected to be offered under both licenses unless explicitly agreed otherwise. No contributor copyright assignment or additional contributor license agreement is introduced. Contributors must have the right to submit their changes.

## Validation and maintenance

Include both license texts in source and applicable binary distributions; retain applicable copyright and third-party notices. Review new dependencies before adoption. Verify package license metadata as packages are introduced. Reconsider policy if a future component requires different terms, without assuming existing grants can be revoked.

References: https://opensource.org/license/mit, https://www.apache.org/licenses/LICENSE-2.0, https://spdx.org/licenses/Apache-2.0.html.
