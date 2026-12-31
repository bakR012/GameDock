[GameDock](../README.md) · [Contributing](../.github/CONTRIBUTING.md)

# Build on Windows x64

Install stable Rust for MSVC, Visual Studio C++ Build Tools, the Windows SDK and PowerShell 7. Open an x64 Visual Studio developer shell at the repository root.

## Test a change

```powershell
pwsh -File tools/Build.ps1 -Preview
```

This stages the approved source files, uses Cargo.lock and runs the native tests, settings rendering checks and isolated installer test. The preview output is under the parent directory of the path recorded in `.local/stagedev.txt`.

## Build the installer

```powershell
pwsh -File tools/Build.ps1
```

The script writes the installer, source archive and SHA-256 checksums under the version folder in `dist`. Optional paid theme packages are distributed separately.

## Release verification

The [Windows workflow](../.github/workflows/release.yml) verifies GitHub build attestations before publication. [Check a download](../.github/SECURITY.md#verify-a-download). The public 1.16.0 build has no Windows publisher signature.

## WinGet updates

After publishing a stable Windows release, the release workflow calls [GameDock WinGet](../.github/workflows/winget.yml). It checks the latest tag against the release commit, verifies the installer digest, checksum file, product version and GitHub build provenance, then runs `winget validate`. The three files remain available in the GameDock-WinGet artifact.

The workflow checks the Microsoft catalog and searches for existing pull requests before calling Microsoft's WingetCreate. It skips versions already present, older versions and matching PRs, including closed ones. Review an existing rejection before resubmitting. GitHub searches can lag behind recent activity. The Windows release stays published if a subsequent WinGet step fails. Microsoft controls validation and merging.

### Maintainer setup

1. On the publishing account, follow [Microsoft’s token instructions](https://github.com/microsoft/winget-create/blob/main/doc/token.md). Use a classic GitHub personal access token with only `public_repo` and set an expiration. This scope allows changes across public repositories accessible to that account.
2. In the GameDock repository, open **Settings → Secrets and variables → Actions**. Save the token as a repository secret named `WINGET_TOKEN`. Keep it out of commits, workflow inputs and logs. Renew it before expiry. Only the submission step receives the token value through `WINGET_CREATE_GITHUB_TOKEN`.
3. On **Actions → GameDock WinGet → Run workflow**, select `main` and leave submission unchecked to preview. The summary shows whether the secret exists and whether the latest release needs a PR. A preview checks the tool and configuration without using the credential to write.

New stable releases from the Windows workflow request submission automatically. To retry the latest release without rebuilding, run **GameDock WinGet** on `main` with submission checked. A missing secret blocks a new submission. Resolve any reported failures before retrying.

To regenerate the latest stable manifests with GitHub CLI and WinGet installed, run the following from the repository root.

```powershell
pwsh -File tools/Prepare-WinGet.ps1 -VerifyProvenance -Validate
```

Use `-Version 1.15.9` to select a release. Output goes to `dist/winget/manifests/b/bakR/GameDock/<version>`. Only the YAML files belong in the package repository. If a downloaded asset changes, inspect the release before replacing the cached copy.

## Local device checks

Run `./tools/Test-GameDockDevice.ps1` as the normal Windows user with GameDock 1.15.9 or newer installed. The script writes a local GameDock-device.json report in the working directory. Use `-Report` to choose a new file for another run. It checks frame-event access, overlay rendering, available sensors, notification registration and notification templates. It does not send notifications, grant permissions or upload reports. Missing or inaccessible settings remain unset or unknown. Verify actual gameplay and notification delivery separately.

<details>
<summary>Signing tests and publisher configuration</summary>

Use `pwsh -File tools/Build.ps1 -Preview -TestSignature` for an isolated tamper test. Do not distribute the test binaries or trust the temporary certificate. The manual workflow input `verify` tests without publishing.

For a signed build, install a trusted code-signing certificate with its private key in CurrentUser/My. Set GAMEDOCK_SIGNER to its 40-character thumbprint and pass `-RequireSignature`. Both binaries must pass Authenticode verification with a timestamp. Signed builds check this publisher thumbprint before launching updates. Plan key rotation before renewing the certificate. Never commit private keys.

</details>

<details>
<summary>Local NVIDIA FrameView experiment</summary>

With the FrameView SDK installed locally, use `pwsh -File tools/Build.ps1 -Preview -FrameView`. The optional adapter requests average FPS from the installed runtime when native counters and event capture lack a reading. It filters by foreground PID. The regular build requires no NVIDIA SDK. SDK headers, libraries and DLLs are excluded from the archive.

</details>
