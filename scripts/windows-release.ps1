# Build from a Windows x64 checkout with Rust, Visual Studio C++ Build Tools,
# Git for Windows, Strawberry Perl, NASM, Python 3, cargo-about and cargo-packager.
param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$out = (New-Item -Force -ItemType Directory -Path $OutputDirectory).FullName
$stage = Join-Path ([IO.Path]::GetTempPath()) ("fun-editor-" + [guid]::NewGuid())
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw 'The x64 Visual C++ build tools are required.' }
    Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
    Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64'
    if (!(& rustc -vV | Select-String '^host: x86_64-pc-windows-msvc$')) {
        throw 'An x64 MSVC Rust toolchain is required.'
    }
    if (!$env:OPENSSL_SRC_PERL) { $env:OPENSSL_SRC_PERL = (Get-Command perl.exe).Source }
    $gitRoot = Split-Path -Parent (Split-Path -Parent (Get-Command git.exe).Source)
    & "$gitRoot\bin\bash.exe" scripts/generate_license_file.sh
    if ($LASTEXITCODE) { throw 'Generating third-party licenses failed.' }

    $metadata = & cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE) { throw 'Reading Cargo package metadata failed.' }
    $metadata = $metadata | ConvertFrom-Json
    $package = $metadata.packages | Where-Object name -eq 'funiz-editor'
    $version = $package.version
    $binaries = Join-Path $metadata.target_directory 'release'
    & cargo packager --release --formats nsis --out-dir $stage --binaries-dir $binaries
    if ($LASTEXITCODE) { throw 'Building the NSIS installer failed.' }

    $installer = Get-Item -LiteralPath "$stage\$($package.name)_${version}_x64-setup.exe"
    if ($installer.VersionInfo.ProductName -ne 'Fun Editor' -or
        $installer.VersionInfo.ProductVersion -ne $version) {
        throw 'Unexpected installer product name or version.'
    }
    $name = "Fun-Editor-$version-windows-x64-setup.exe"
    $destination = Join-Path $out $name
    Copy-Item -LiteralPath $installer.FullName -Destination $destination
    $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$destination.sha256", "$hash  $name`n", [Text.Encoding]::ASCII)
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $stage) { Remove-Item -Recurse -Force -LiteralPath $stage }
}
