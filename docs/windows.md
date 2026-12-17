# Windows quick start

For a prebuilt binary, see [Installation](usage.md#installation). Building from source or installing with Cargo requires these tools.

1. Follow [Microsoft’s Rust setup guide](https://learn.microsoft.com/en-us/windows/dev-environment/rust/setup). For the MSVC toolchain, install Visual Studio Build Tools with **Desktop development with C++**, the MSVC compiler and a Windows SDK.
2. Run [rustup-init](https://rust-lang.org/tools/install/) with the default stable MSVC toolchain. Rustup installs Rust and Cargo together. Install [Git for Windows](https://git-scm.com/download/win) for the checkout and diff examples. Only the render comparison needs Helm.
3. Open a fresh Developer PowerShell for Visual Studio and verify the tools before installing.

```powershell
rustup show active-toolchain
rustc --version
cargo --version
git --version
Get-Command cl.exe, link.exe
```

If the linker is missing, check the C++ workload and SDK in Visual Studio Installer, then reopen Developer PowerShell. Both compiler tools should resolve to the Visual Studio installation.

To install v1.1.0 from GitHub and see every matching executable on PATH, run

```powershell
cargo install --git https://github.com/ReachR8/chartfmt --tag v1.1.0 --locked chartfmt
Get-Command chartfmt -All
chartfmt --version
```

## Try the demo chart

For the examples below, use the v1.1.0 source tree. If you already have that checkout, skip these two commands.

```powershell
git clone --depth 1 --branch v1.1.0 https://github.com/ReachR8/chartfmt.git chartfmt-demo
Set-Location chartfmt-demo
```

Run the following from the repository root. Expect `chartfmt 1.1.0` from the version check. The explicit path selects the local build even when another chartfmt is installed.

```powershell
cargo build --locked
if ($LASTEXITCODE -ne 0) { throw "Build failed" }
$fmt = (Resolve-Path .\target\debug\chartfmt.exe).Path
& $fmt --version
$lab = Join-Path $env:TEMP ("chartfmt-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $lab | Out-Null
Copy-Item .\tests\chart "$lab\demo" -Recurse
& $fmt "$lab\demo" --diff
& $fmt "$lab\demo" --check --json
```

The included demo needs formatting, so the last command returns 1. Keep this PowerShell session open for the next examples.

### Review a write that exits 2

This exercise uses a separate copy and deliberately adds an unfinished action. The demo YAML can still change. The original copy provides a baseline for reviewing the write.

```powershell
$review = Join-Path $lab "review"
Copy-Item "$lab\demo" $review -Recurse
Set-Content "$review\templates\broken.yaml" 'name: {{ .Values.unclosed' -Encoding ascii
Copy-Item $review "$lab\original" -Recurse

$broken = Join-Path $review "templates\broken.yaml"
$hash = (Get-FileHash $broken).Hash
& $fmt $review --diff
& $fmt $review --write
$writeExit = $LASTEXITCODE
if ((Get-FileHash $broken).Hash -ne $hash) { throw "Skipped file changed" }
"Write exit code = $writeExit"
if ($writeExit -ne 2) { throw "Expected an incomplete write" }

git diff --no-index -- "$lab\original" $review
if ($LASTEXITCODE -gt 1) { throw "Diff failed" }
$report = & $fmt $review --check --json | ConvertFrom-Json
$report.files | Format-Table path, status, line, reason
$report.summary
```

The write returns **2**. Git returns **1** when it finds differences. Review the spacing edits in `demo.yaml` and confirm `broken.yaml` is absent from the diff. The second check still reports the broken file as skipped. Fix the incomplete action before relying on a clean check. In a real Git checkout, use `git diff -- templates` to review unstaged changes against a clean starting point.

PowerShell can create `broken.yaml` with CRLF endings. During `git diff --no-index`, Git may warn that CRLF will be replaced by LF depending on [Git attributes and line-ending settings](https://git-scm.com/docs/gitattributes). The warning describes Git normalization. The comparison leaves both files intact. chartfmt preserves LF and CRLF on edited lines, and the hash check above verifies that the skipped file stayed byte-for-byte identical.

### Compare Helm renders in PowerShell

Install the [Helm CLI](https://helm.sh/docs/intro/install/) and put `helm.exe` on PATH. Use the untouched demo copy from the quick start. The broken example is deliberately separate.

```powershell
$helm = (Get-Command helm.exe -ErrorAction Stop).Source
& $helm version --short
$renderArgs = @("template", "demo", "$lab\demo", "--set", "enabled=true,extra=false,title=example")
$before = & $helm @renderArgs
if ($LASTEXITCODE -ne 0) { throw "Initial render failed" }
& $fmt "$lab\demo" --write
if ($LASTEXITCODE -ne 0) { throw "Review the write before continuing" }
$after = & $helm @renderArgs
if ($LASTEXITCODE -ne 0) { throw "Second render failed" }
Compare-Object -ReferenceObject $before -DifferenceObject $after -CaseSensitive -SyncWindow 0
```

The demo produces spacing differences. `<=` marks lines from the original render and `=>` marks the formatted render. This is a text comparison. Confirm that parsed YAML values and structure agree, especially inside multiline scalars. For other charts supply identical required values and dependencies, and pin test credentials or certificate references. Render the original twice to detect random secrets or generated certificates. Keep rendered secrets out of Git.

## Format a single file

The demo deliberately includes a helper definition and unformatted YAML. To try writing a disposable copy in PowerShell, run

```powershell
$copy = Join-Path $lab "demo-copy.yaml"
Copy-Item tests/chart/templates/demo.yaml $copy
& $fmt --write $copy
& $fmt --check $copy
'key:    value' | & $fmt
```
