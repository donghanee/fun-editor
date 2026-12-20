# Package a locked Windows x64 release build for Microsoft Store submission.
# Generate THIRD-PARTY-LICENSES with scripts/generate_license_file.sh before packaging.
param(
    [Parameter(Mandatory)][string]$ExecutablePath,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][version]$PackageVersion
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if ($PackageVersion.Major -lt 1 -or $PackageVersion.Build -lt 0 -or
    $PackageVersion.Revision -ne 0 -or
    ($PackageVersion.Major, $PackageVersion.Minor, $PackageVersion.Build | Where-Object { $_ -gt 65535 })) {
    throw 'The Store version must have four components, a positive major version, and revision 0.'
}

$root = Split-Path -Parent $PSScriptRoot
$output = (New-Item -ItemType Directory -Force -Path $OutputDirectory).FullName
$executable = (Get-Item -LiteralPath $ExecutablePath).FullName
$sdkBin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$makeAppx = Get-ChildItem -LiteralPath $sdkBin -Directory |
    Where-Object { $_.Name -match '^10\.\d+\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64\makeappx.exe' } |
    Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
    Select-Object -First 1
if (!$makeAppx) { throw 'The x64 Windows SDK MakeAppx tool is required.' }

$stage = Join-Path ([IO.Path]::GetTempPath()) ('fun-editor-msix-' + [guid]::NewGuid())
try {
    $layout = New-Item -ItemType Directory -Path (Join-Path $stage 'layout')
    $assets = New-Item -ItemType Directory -Path (Join-Path $layout.FullName 'Assets')
    Copy-Item -LiteralPath $executable -Destination (Join-Path $layout.FullName 'funiz-editor.exe')
    foreach ($license in 'LICENCE', 'NOTICE', 'THIRD-PARTY-LICENSES') {
        Copy-Item -LiteralPath (Join-Path $root $license) -Destination $layout.FullName
    }

    Add-Type -AssemblyName System.Drawing
    $icon = [Drawing.Image]::FromFile((Join-Path $root 'assets\icon_512.png'))
    try {
        $logos = @{ StoreLogo = 50; Square44x44Logo = 44; Square150x150Logo = 150 }
        foreach ($name in $logos.Keys) {
            $size = $logos[$name]
            $bitmap = [Drawing.Bitmap]::new($size, $size)
            try {
                $graphics = [Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $graphics.DrawImage($icon, 0, 0, $size, $size)
                } finally { $graphics.Dispose() }
                $bitmap.Save((Join-Path $assets.FullName "$name.png"), [Drawing.Imaging.ImageFormat]::Png)
            } finally { $bitmap.Dispose() }
        }
    } finally { $icon.Dispose() }

    [xml]$manifest = Get-Content -LiteralPath (Join-Path $root 'resources\windows\AppxManifest.xml') -Raw
    $manifest.Package.Identity.SetAttribute('Version', $PackageVersion.ToString())
    $manifestPath = Join-Path $layout.FullName 'AppxManifest.xml'
    [IO.File]::WriteAllText($manifestPath, $manifest.OuterXml, [Text.UTF8Encoding]::new($false))

    $name = "Fun-Editor-${PackageVersion}-windows-x64-store.msix"
    $package = Join-Path $stage $name
    & $makeAppx pack /d $layout.FullName /p $package
    if ($LASTEXITCODE) { throw 'MakeAppx failed to pack Fun Editor.' }

    $destination = Join-Path $output $name
    Copy-Item -LiteralPath $package -Destination $destination
    $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$destination.sha256", "$hash  $name`n", [Text.Encoding]::ASCII)
} finally {
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
