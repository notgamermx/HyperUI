# Security Policy

HyperUI interacts with Windows desktop APIs and system resources. Security reports are important, especially for issues involving process execution, window management, clipboard handling, configuration parsing, and native API boundaries.

## Supported versions

Security fixes are prioritized for the latest release on the default branch.

| Version | Support |
|---|---|
| Latest release (0.1.x series) | Supported |
| Older releases | Not guaranteed |

If you are using an older build, update to the latest available release and check whether the issue is still reproducible before reporting it.

## Reporting a vulnerability

**Do not publish exploit details in a public GitHub issue, discussion, or pull request.**

Use GitHub's [Private Vulnerability Reporting](https://github.com/notgamermx/HyperUI/security/advisories/new) to send a report privately.

Please include, where possible:

- A concise description and potential impact.
- Affected HyperUI version, release, or commit SHA.
- Windows version and architecture.
- Reproduction steps or a proof of concept.
- Relevant logs or screenshots, with secrets and personal data removed.
- Any known workaround or mitigation.

## Response and disclosure

The maintainers aim to acknowledge reports within 72 hours. This is a target, not a guaranteed service-level agreement.

Please allow maintainers reasonable time to investigate, reproduce, prepare a fix, and coordinate disclosure before sharing vulnerability details publicly. Do not access, modify, or disclose data that does not belong to you while investigating a suspected issue.

## Scope

Reports should concern a security weakness in HyperUI or code maintained in this repository. Issues in third-party dependencies may also be reported if they create a concrete security impact for HyperUI; include the affected dependency and version where known.

For general bugs or feature requests that are not security-sensitive, use the public [issue tracker](https://github.com/notgamermx/HyperUI/issues).
