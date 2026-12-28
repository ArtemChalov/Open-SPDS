# Code signing policy

[Open SPDS](https://github.com/ArtemChalov/Open-SPDS) is an open-source extension for construction drawings in Open CAD Studio. This policy covers Windows builds of the plugin and its installers.

## Signing status

The Windows files in [0.9.1 RC3](https://github.com/ArtemChalov/Open-SPDS/releases/tag/v0.9.1-rc.3) are **unsigned**. Open SPDS is seeking approval for the SignPath Foundation program. No certificate, approval or endorsement is implied. A SHA-256 checksum can help detect a changed download. It does not authenticate the publisher.

The following credit applies only to future releases explicitly marked as signed under this program.

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org/).

For such releases, the expected Windows publisher is **SignPath Foundation**. Each release page will identify the signed assets and link to this policy. Linux packages are outside the scope of Windows Authenticode.

## Responsibilities

| Role | Maintainer |
| --- | --- |
| Committer and reviewer | [ArtemChalov](https://github.com/ArtemChalov) |
| Signing approver | [ArtemChalov](https://github.com/ArtemChalov) |

Project members must use multi-factor authentication on GitHub and SignPath. The maintainer reviews external contributions, including build scripts and workflow changes, before merging them. Each signing request requires explicit manual approval after the approver checks the source revision, build results, version and package contents.

## Builds and verification

- The [Windows workflow](https://github.com/ArtemChalov/Open-SPDS/actions/workflows/windows.yml) builds from the public repository on GitHub-hosted runners. It uses Cargo.lock, verifies the downloaded tool and editor packages by SHA-256, runs tests and checks product metadata. The current workflow produces unsigned test artifacts and cannot publish releases.
- Only Open SPDS binaries built from a reviewed release revision are eligible for signing. The intended order is to sign `spds.dll`, package it, then sign and verify the MSI and EXE. The editor used for compatibility tests is distributed separately by its maintainers.
- For a release marked as signed, verify the signature in Windows file properties or with `Get-AuthenticodeSignature`. Check the signer and a valid signature before installing. Compare the SHA-256 digest with the checksum in the same release. Report unexpected files or signatures in the [issue tracker](https://github.com/ArtemChalov/Open-SPDS/issues) without attaching private drawings or credentials.

## Privacy policy

Open SPDS and its installers do not collect analytics or send drawings, configuration files or personal data to the project maintainers. They process drawings and settings locally. This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

The host editor is a separate application. Visiting the project website, downloading releases or filing issues on GitHub is subject to the [GitHub Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
