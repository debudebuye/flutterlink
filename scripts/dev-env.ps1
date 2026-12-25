# Prepares this PowerShell window to build FlutterLink with Rust's GNU toolchain.
# Usage: . .\scripts\dev-env.ps1
$tools = Join-Path $PSScriptRoot '..\.tools\mingw64\bin'
if (-not (Test-Path (Join-Path $tools 'as.exe'))) {
    Write-Error "Missing $tools. See 'Windows with the GNU toolchain' in README.md."
    return
}
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path;$((Resolve-Path $tools).Path)"
