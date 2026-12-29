#Requires -Version 5.1
<#
.SYNOPSIS
  TASK CODE installer for Windows.

.DESCRIPTION
  Downloads a release archive from GitHub Releases, verifies its SHA-256
  checksum, installs taskcode.exe and adds the install directory to the user
  PATH. Can also build from source with Cargo or uninstall a previous install.

.EXAMPLE
  irm https://raw.githubusercontent.com/RealTask/Task-Code/main/install.ps1 | iex
  .\install.ps1 -Version 0.2.0
  .\install.ps1 -FromSource
  .\install.ps1 -Uninstall
#>
[CmdletBinding()]
param(
    [Alias("v")]
    [string]$Version = $env:TASKCODE_VERSION,
    [Alias("Dir")]
    [string]$InstallDir = $env:TASKCODE_INSTALL_DIR,
    [switch]$FromSource,
    [switch]$NoModifyPath,
    [switch]$NoCompletions,
    [switch]$Uninstall,
    [switch]$Purge,
    [switch]$DryRun,
    [switch]$Help
)

$ErrorActionPreference = "Stop"
$Repo = "RealTask/Task-Code"
$BinName = "taskcode"
$PathStart = "# >>> taskcode PATH >>>"
$PathEnd = "# <<< taskcode PATH <<<"
$CompStart = "# >>> taskcode completions >>>"
$CompEnd = "# <<< taskcode completions <<<"

if ($Help) {
    @"
TASK CODE installer for Windows

Usage:
  install.ps1 [options]

Options:
  -Version <ver>     Install a specific version (for example 0.2.0 or v0.2.0)
  -InstallDir <path> Install directory (default: %LOCALAPPDATA%\Programs\taskcode)
  -FromSource        Build and install with Cargo instead of a release archive
  -NoModifyPath      Do not add the install directory to the user PATH
  -NoCompletions     Do not install PowerShell completions
  -Uninstall         Remove the binary, completions and PATH entry
  -Purge             With -Uninstall, also remove %USERPROFILE%\.taskcode
  -DryRun            Show what would happen and exit
  -Help              Show this help

Examples:
  irm https://raw.githubusercontent.com/RealTask/Task-Code/main/install.ps1 | iex
  .\install.ps1 -Version 0.2.0
  .\install.ps1 -FromSource
  .\install.ps1 -Uninstall
"@ | Write-Host
    exit 0
}

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    # Older .NET versions already enable TLS 1.2 by default.
}

function Write-Info([string]$Message) { Write-Host "==> $Message" -ForegroundColor Green }
function Write-Note([string]$Message) { Write-Host "    $Message" -ForegroundColor DarkGray }
function Write-Warn([string]$Message) { Write-Host "warning: $Message" -ForegroundColor Yellow }

function Get-Target {
    $arch = $env:PROCESSOR_ARCHITEW6432
    if (-not $arch) { $arch = $env:PROCESSOR_ARCHITECTURE }
    switch ($arch.ToUpperInvariant()) {
        "AMD64" { return "x86_64-pc-windows-msvc" }
        "X86_64" { return "x86_64-pc-windows-msvc" }
        "ARM64" { return "aarch64-pc-windows-msvc" }
        default { throw "unsupported architecture: $arch (x64 and arm64 Windows are supported)" }
    }
}

if (-not $InstallDir) {
    $localAppData = $env:LOCALAPPDATA
    if (-not $localAppData) { $localAppData = Join-Path $env:USERPROFILE "AppData\Local" }
    $InstallDir = Join-Path $localAppData "Programs\taskcode"
}
$InstallDir = [System.IO.Path]::GetFullPath($InstallDir)
$ExePath = Join-Path $InstallDir "$BinName.exe"
$ProfilePath = $PROFILE

function Remove-MarkerBlock {
    param([string]$File, [string]$Start, [string]$End)
    if (-not (Test-Path -LiteralPath $File)) { return }
    $lines = Get-Content -LiteralPath $File -ErrorAction SilentlyContinue
    if (-not $lines) { return }
    if (-not ($lines | Where-Object { $_ -eq $Start })) { return }
    $kept = New-Object System.Collections.Generic.List[string]
    $skip = $false
    foreach ($line in $lines) {
        if ($line -eq $Start) { $skip = $true; continue }
        if ($line -eq $End) { $skip = $false; continue }
        if (-not $skip) { $kept.Add($line) }
    }
    Set-Content -LiteralPath $File -Value $kept -Encoding UTF8
    Write-Note "Removed entries from $File"
}

function Remove-UserPath {
    param([string]$Dir)
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $current) { return }
    $parts = $current -split ";" | Where-Object { $_ -and ($_.Trim().TrimEnd("\") -ne $Dir.TrimEnd("\")) }
    $updated = ($parts -join ";")
    [Environment]::SetEnvironmentVariable("Path", $updated, "User")
    $env:Path = ($env:Path -split ";" | Where-Object { $_ -and ($_.Trim().TrimEnd("\") -ne $Dir.TrimEnd("\")) }) -join ";"
    Write-Note "Removed $Dir from the user PATH"
}

function Add-UserPath {
    param([string]$Dir)
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if ($current) { $parts = $current -split ";" | Where-Object { $_ } }
    $present = $false
    foreach ($part in $parts) {
        if ($part.Trim().TrimEnd("\").ToLowerInvariant() -eq $Dir.TrimEnd("\").ToLowerInvariant()) { $present = $true }
    }
    if (-not $present) {
        $updated = (($parts + $Dir) -join ";")
        [Environment]::SetEnvironmentVariable("Path", $updated, "User")
        Write-Note "Added $Dir to the user PATH"
    }
    if ($env:Path -notlike "*$Dir*") {
        $env:Path = "$env:Path;$Dir"
    }
}

if ($Uninstall) {
    Write-Info "Uninstalling TASK CODE"
    foreach ($candidate in @($ExePath, (Join-Path $InstallDir "$BinName.old"), (Join-Path $InstallDir ".$BinName.new.exe"))) {
        if (Test-Path -LiteralPath $candidate) {
            if ($DryRun) { Write-Note "Would remove $candidate" }
            else {
                Remove-Item -LiteralPath $candidate -Force
                Write-Note "Removed $candidate"
            }
        }
    }
    $completionFile = Join-Path $InstallDir "completions\taskcode.ps1"
    if (Test-Path -LiteralPath $completionFile) {
        if ($DryRun) { Write-Note "Would remove $completionFile" }
        else { Remove-Item -LiteralPath $completionFile -Force }
    }
    if (-not $DryRun) {
        Remove-MarkerBlock -File $ProfilePath -Start $CompStart -End $CompEnd
        Remove-MarkerBlock -File $ProfilePath -Start $PathStart -End $PathEnd
        Remove-UserPath -Dir $InstallDir
    }
    if ($Purge) {
        $configDir = Join-Path $env:USERPROFILE ".taskcode"
        if (Test-Path -LiteralPath $configDir) {
            if ($DryRun) { Write-Note "Would remove $configDir" }
            else {
                Remove-Item -LiteralPath $configDir -Recurse -Force
                Write-Note "Removed $configDir"
            }
        }
    }
    Write-Info "TASK CODE uninstalled"
    if (-not $Purge) { Write-Note "Configuration in $env:USERPROFILE\.taskcode was kept (use -Purge to remove it)." }
    exit 0
}

$Target = Get-Target
if ($Version) { $Version = $Version.TrimStart("v") }

Write-Info "TASK CODE installer"
Write-Note "platform:  $Target"
Write-Note "directory: $InstallDir"
if ($FromSource) { Write-Note "source:    build from source" }
elseif ($Version) { Write-Note "version:   v$Version" }
else { Write-Note "version:   latest release" }

if ($DryRun) {
    if ($FromSource) {
        Write-Note "Would build with Cargo and install to $ExePath"
    } else {
        Write-Note "Would download taskcode-v${Version}-${Target}.zip from GitHub Releases"
        Write-Note "Would verify SHA256SUMS and install to $ExePath"
    }
    if (-not $NoModifyPath) { Write-Note "Would add $InstallDir to the user PATH if needed" }
    if (-not $NoCompletions) { Write-Note "Would install PowerShell completions" }
    exit 0
}

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("taskcode-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TempDir -Force | Out-Null

try {
    $Binary = $null
    if ($FromSource) {
        $cargo = Get-Command cargo -ErrorAction SilentlyContinue
        if (-not $cargo) { throw "cargo is required for -FromSource (install Rust from https://rustup.rs)" }
        Write-Info "Building TASK CODE from source (this can take a few minutes)"
        $scriptDir = $PSScriptRoot
        if ($scriptDir -and (Test-Path (Join-Path $scriptDir "Cargo.toml")) -and (Test-Path (Join-Path $scriptDir "crates\cli"))) {
            Push-Location $scriptDir
            try {
                & cargo build --release --locked
                if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
            } finally {
                Pop-Location
            }
            $Binary = Join-Path $scriptDir "target\release\$BinName.exe"
        } else {
            $cargoRoot = Join-Path $TempDir "cargo-root"
            $cargoArgs = @("install", "--git", "https://github.com/$Repo.git", "--locked", "--force", "--root", $cargoRoot)
            if ($Version) { $cargoArgs += @("--tag", "v$Version") }
            & cargo @cargoArgs
            if ($LASTEXITCODE -ne 0) { throw "cargo install failed" }
            $Binary = Join-Path $cargoRoot "bin\$BinName.exe"
        }
    } else {
        if (-not $Version) {
            Write-Info "Looking up the latest release"
            $headers = @{ "User-Agent" = "taskcode-installer"; "Accept" = "application/vnd.github+json" }
            try {
                $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers
                $Version = ([string]$release.tag_name).TrimStart("v")
            } catch {
                throw "could not find a published release. Try: .\install.ps1 -FromSource"
            }
            if (-not $Version) { throw "could not determine the latest version" }
            Write-Note "latest version: v$Version"
        }
        $asset = "$BinName-v$Version-$Target.zip"
        $baseUrl = "https://github.com/$Repo/releases/download/v$Version"
        $zipPath = Join-Path $TempDir $asset
        Write-Info "Downloading $asset"
        Invoke-WebRequest -Uri "$baseUrl/$asset" -OutFile $zipPath -UseBasicParsing
        Write-Info "Verifying checksum"
        $sumsPath = Join-Path $TempDir "SHA256SUMS"
        try {
            Invoke-WebRequest -Uri "$baseUrl/SHA256SUMS" -OutFile $sumsPath -UseBasicParsing
        } catch {
            throw "could not download SHA256SUMS for v$Version; refusing to install an unverified binary"
        }
        $expected = $null
        foreach ($line in (Get-Content -LiteralPath $sumsPath)) {
            $parts = ($line.Trim() -split "\s+")
            if ($parts.Count -ge 2) {
                $name = $parts[1].TrimStart("*")
                $name = $name.Substring($name.LastIndexOf("/") + 1)
                if ($name -eq $asset) { $expected = $parts[0].ToLowerInvariant(); break }
            }
        }
        if (-not $expected) { throw "SHA256SUMS has no entry for $asset" }
        $actual = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $expected) {
            throw "checksum mismatch for $asset (expected $expected, got $actual)"
        }
        Write-Note "checksum ok"
        $extractDir = Join-Path $TempDir "extract"
        Expand-Archive -LiteralPath $zipPath -DestinationPath $extractDir -Force
        $found = Get-ChildItem -LiteralPath $extractDir -Recurse -Filter "$BinName.exe" | Select-Object -First 1
        if (-not $found) { throw "release archive did not contain $BinName.exe" }
        $Binary = $found.FullName
    }

    if (-not (Test-Path -LiteralPath $Binary)) { throw "built binary was not found at $Binary" }
    Write-Info "Installing to $ExePath"
    $oldPath = Join-Path $InstallDir "$BinName.old"
    if (Test-Path -LiteralPath $oldPath) { Remove-Item -LiteralPath $oldPath -Force -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath $ExePath) {
        try {
            Move-Item -LiteralPath $ExePath -Destination $oldPath -Force
        } catch {
            throw "could not replace $ExePath. Close running taskcode processes and retry."
        }
    }
    Copy-Item -LiteralPath $Binary -Destination $ExePath -Force
    Remove-Item -LiteralPath $oldPath -Force -ErrorAction SilentlyContinue

    try {
        $installed = & $ExePath --version 2>$null
        if ($installed) { Write-Info "Installed $($installed | Select-Object -First 1)" }
    } catch {
        Write-Warn "installed binary could not be executed"
    }

    if (-not $NoCompletions) {
        $completionDir = Join-Path $InstallDir "completions"
        New-Item -ItemType Directory -Path $completionDir -Force | Out-Null
        $completionFile = Join-Path $completionDir "taskcode.ps1"
        try {
            & $ExePath completions powershell | Out-File -LiteralPath $completionFile -Encoding utf8
            if (-not $NoModifyPath) {
                $block = @(
                    $CompStart,
                    "if (Test-Path `"$completionFile`") { . `"$completionFile`" }",
                    $CompEnd
                ) -join "`r`n"
                $profileDir = Split-Path -Parent $ProfilePath
                if ($profileDir -and -not (Test-Path -LiteralPath $profileDir)) {
                    New-Item -ItemType Directory -Path $profileDir -Force | Out-Null
                }
                $existing = ""
                if (Test-Path -LiteralPath $ProfilePath) { $existing = Get-Content -LiteralPath $ProfilePath -Raw -ErrorAction SilentlyContinue }
                if ($existing -notlike "*$CompStart*") {
                    Add-Content -LiteralPath $ProfilePath -Value "`r`n$block" -Encoding UTF8
                    Write-Note "Added completions to $ProfilePath"
                }
            }
            Write-Note "Installed PowerShell completion"
        } catch {
            Write-Warn "could not install PowerShell completions: $($_.Exception.Message)"
        }
    }

    if (-not $NoModifyPath) {
        Add-UserPath -Dir $InstallDir
    }

    Write-Info "Done. Open a new terminal and run 'taskcode --help' to get started."
    Write-Note "Set an API key: `$env:ANTHROPIC_API_KEY = '...' (or OPENAI_API_KEY / GEMINI_API_KEY / ...)"
    Write-Note "Then run: taskcode doctor"
} finally {
    if (Test-Path -LiteralPath $TempDir) {
        Remove-Item -LiteralPath $TempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
