<#
.SYNOPSIS
Installs devscout on Windows.

.DESCRIPTION
By default, the script downloads the release binary, compares it with its
SHA-256 checksum, copies it to the install directory and adds that directory
to the user PATH. This path needs no Rust toolchain and no C++ build tools.

With -FromSource, the script installs the build prerequisites that are
missing, then builds devscout with cargo:
  1. Build Tools for Visual Studio with the "Desktop development with C++"
     workload (link.exe, cl.exe and the Windows SDK). This step asks for
     administrator rights.
  2. rustup with the stable MSVC toolchain.
  3. cargo +stable-msvc install devscout-rs --locked.

The build names the toolchain on the cargo command line, so a default
toolchain set earlier stays as it was.

.PARAMETER FromSource
Build from crates.io instead of downloading the release binary.

.PARAMETER Version
A release version such as 0.10.0. The default is the latest release.

.PARAMETER InstallDir
The directory for the release binary. Ignored with -FromSource, because cargo
installs into %USERPROFILE%\.cargo\bin.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File .\install-windows.ps1

.EXAMPLE
powershell -ExecutionPolicy Bypass -File .\install-windows.ps1 -FromSource
#>
[CmdletBinding()]
param(
    [switch]$FromSource,
    [string]$Version = 'latest',
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\devscout')
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 renders the download progress bar so slowly that it
# dominates the download time.
$ProgressPreference = 'SilentlyContinue'
# Windows PowerShell 5.1 can default to TLS 1.0, which GitHub and Microsoft refuse.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$Repo = 'H3xas/devscout-rs'
$Asset = 'devscout-windows-x86_64.exe'
$BuildToolsUrl = 'https://aka.ms/vs/stable/vs_BuildTools.exe'
$VcToolsComponent = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'

function Write-Step([string]$Message) {
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Get-Download([string]$Url, [string]$Destination) {
    Invoke-WebRequest -Uri $Url -OutFile $Destination -UseBasicParsing
}

function Get-VersionTag {
    if ($Version -eq 'latest') { return $null }
    return 'v' + $Version.TrimStart('v')
}

function Add-UserPath([string]$Directory) {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = @()
    if ($userPath) { $entries = $userPath.Split(';') | Where-Object { $_ } }
    if ($entries -notcontains $Directory) {
        [Environment]::SetEnvironmentVariable('Path', (($entries + $Directory) -join ';'), 'User')
        Write-Step "Added $Directory to the user PATH. Open a new terminal to pick it up."
    }
    if ($env:Path.Split(';') -notcontains $Directory) {
        $env:Path = "$env:Path;$Directory"
    }
}

function New-TempDirectory {
    $path = Join-Path ([IO.Path]::GetTempPath()) ("devscout-install-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $path | Out-Null
    return $path
}

function Install-ReleaseBinary {
    if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
        Write-Warning 'There is no ARM64 release binary. The x86-64 binary runs under Windows emulation.'
    }
    $tag = Get-VersionTag
    if ($tag) {
        $base = "https://github.com/$Repo/releases/download/$tag"
    } else {
        $base = "https://github.com/$Repo/releases/latest/download"
    }

    $temp = New-TempDirectory
    try {
        $binary = Join-Path $temp $Asset
        $checksum = Join-Path $temp "$Asset.sha256"
        Write-Step "Downloading $base/$Asset"
        Get-Download "$base/$Asset" $binary
        Get-Download "$base/$Asset.sha256" $checksum

        # The checksum file is sha256sum output: "<hash> *<name>".
        $expected = ''
        $checksumText = Get-Content $checksum -Raw
        if ($checksumText) { $expected = ($checksumText.Trim() -split '\s+')[0] }
        $actual = (Get-FileHash $binary -Algorithm SHA256).Hash
        if ($actual -ne $expected) {
            throw "Checksum mismatch for ${Asset}: expected $expected, got $actual. Nothing was installed."
        }
        Write-Step 'Checksum matches.'

        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
        Copy-Item $binary (Join-Path $InstallDir 'devscout.exe') -Force
        Add-UserPath $InstallDir
    } finally {
        Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Find-VcTools {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) { return $null }
    $path = & $vswhere -latest -products * -requires $VcToolsComponent -property installationPath
    if ($path) { return $path }
    return $null
}

function Install-BuildTools {
    $existing = Find-VcTools
    if ($existing) {
        Write-Step "C++ build tools found at $existing"
        return
    }

    $temp = New-TempDirectory
    try {
        $bootstrapper = Join-Path $temp 'vs_BuildTools.exe'
        Write-Step 'Downloading Build Tools for Visual Studio'
        Get-Download $BuildToolsUrl $bootstrapper

        # The VCTools workload with its recommended components carries link.exe,
        # cl.exe and the Windows SDK. An existing Build Tools install gets the
        # workload added instead of a second copy.
        $arguments = @(
            '--quiet', '--wait', '--norestart', '--nocache',
            '--add', 'Microsoft.VisualStudio.Workload.VCTools',
            '--includeRecommended'
        )
        Write-Step 'Installing the C++ workload. Accept the administrator prompt. This takes several minutes.'
        $process = Start-Process -FilePath $bootstrapper -ArgumentList $arguments -Verb RunAs -Wait -PassThru
        # 3010 means success with a restart pending.
        if ($process.ExitCode -eq 3010) {
            Write-Warning 'The build tools installed, but Windows asks for a restart. Restart if the build fails to find link.exe.'
        } elseif ($process.ExitCode -ne 0) {
            throw "The Build Tools installer failed with exit code $($process.ExitCode). Its logs are in $env:TEMP (dd_*.log)."
        }
    } finally {
        Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
    }

    if (-not (Find-VcTools)) {
        throw "The installer finished, but vswhere does not report $VcToolsComponent."
    }
}

function Install-Rust {
    $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
    if (Test-Path (Join-Path $cargoBin 'rustup.exe')) {
        $env:Path = "$cargoBin;$env:Path"
    }

    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
        $hostTriple = 'x86_64-pc-windows-msvc'
        if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { $hostTriple = 'aarch64-pc-windows-msvc' }

        $temp = New-TempDirectory
        try {
            $rustupInit = Join-Path $temp 'rustup-init.exe'
            Write-Step 'Downloading rustup'
            Get-Download "https://static.rust-lang.org/rustup/dist/$hostTriple/rustup-init.exe" $rustupInit
            Write-Step 'Installing rustup without a default toolchain'
            & $rustupInit -y --default-host $hostTriple --default-toolchain none --profile minimal
            if ($LASTEXITCODE -ne 0) { throw "rustup-init failed with exit code $LASTEXITCODE." }
        } finally {
            Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
        # rustup-init writes the user PATH, but this session still has the old one.
        $env:Path = "$cargoBin;$env:Path"
    }

    # The toolchain is named on the cargo command line, so the default
    # toolchain of a user who already has one stays as it was.
    Write-Step 'Making sure the stable MSVC toolchain is installed'
    & rustup toolchain install stable-msvc --profile minimal
    if ($LASTEXITCODE -ne 0) { throw 'rustup could not install the stable MSVC toolchain.' }
}

function Install-FromSource {
    Install-BuildTools
    Install-Rust

    $arguments = @('+stable-msvc', 'install', 'devscout-rs', '--locked')
    $tag = Get-VersionTag
    if ($tag) { $arguments += @('--version', $tag.TrimStart('v')) }
    Write-Step "cargo $($arguments -join ' ')"
    & cargo @arguments
    if ($LASTEXITCODE -ne 0) { throw "cargo install failed with exit code $LASTEXITCODE." }
}

if ($FromSource) {
    Install-FromSource
} else {
    Install-ReleaseBinary
}

Write-Step 'Installed:'
& devscout --version
