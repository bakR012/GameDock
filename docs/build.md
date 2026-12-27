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

The [Windows workflow](../.github/workflows/release.yml) verifies GitHub build attestations before publication. [Check a download](../.github/SECURITY.md#verify-a-download). The public 1.15.0 build has no Windows publisher signature.

<details>
<summary>Signing tests and publisher configuration</summary>

Use `pwsh -File tools/Build.ps1 -Preview -TestSignature` for an isolated tamper test. Do not distribute the test binaries or trust the temporary certificate. The manual workflow input `verify` tests without publishing.

For a signed build, install a trusted code-signing certificate with its private key in CurrentUser/My. Set GAMEDOCK_SIGNER to its 40-character thumbprint and pass `-RequireSignature`. Both binaries must pass Authenticode verification with a timestamp. Signed builds check this publisher thumbprint before launching updates. Plan key rotation before renewing the certificate. Never commit private keys.

</details>

<details>
<summary>Local NVIDIA FrameView experiment</summary>

With the FrameView SDK installed locally, use `pwsh -File tools/Build.ps1 -Preview -FrameView`. The optional adapter requests average FPS from the installed runtime when native counters and event capture lack a reading. It filters by foreground PID. The regular build requires no NVIDIA SDK. SDK headers, libraries and DLLs are excluded from the archive.

</details>
