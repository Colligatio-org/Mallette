param(
    [string]$Version = '1.0.0-rc2',
    [switch]$NoSource
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $root
try {
    $name = "Mallette-$Version-win64"
    $dist = Join-Path $root 'dist'
    $stage = Join-Path $dist $name
    $zipPath = Join-Path $dist "$name.zip"

    # static CRT + path remap. RUSTFLAGS overrides .cargo/config.toml,
    # so the CRT flags have to be repeated here.
    $profile = $env:USERPROFILE
    if ([string]::IsNullOrWhiteSpace($profile)) { throw 'USERPROFILE not set' }
    $env:RUSTFLAGS = @(
        '-C target-feature=+crt-static',
        '-C link-arg=-static-libgcc',
        '-C link-arg=-Wl,-Bstatic',
        '-C link-arg=-lpthread',
        '-C link-arg=-Wl,-Bdynamic',
        '-C link-arg=-Wl,--major-subsystem-version,6',
        '-C link-arg=-Wl,--minor-subsystem-version,1',
        "--remap-path-prefix=$profile=/build"
    ) -join ' '

    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed: $LASTEXITCODE" }

    $exe = Join-Path $root 'target\release\mallette.exe'
    if (-not (Test-Path $exe)) { throw "no binary at $exe" }

    # hard stop on leaked build paths
    $text = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($exe))
    if ($text.Contains($profile)) { throw "leak in exe: $profile" }
    if ($text.Contains($env:USERNAME)) { throw "leak in exe: $($env:USERNAME)" }

    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    New-Item -ItemType Directory -Path $stage -Force | Out-Null
    Copy-Item $exe (Join-Path $stage 'Mallette.exe')

    foreach ($doc in 'README.md', 'README.zh-CN.md', 'README.fr.md', 'README.de.md', 'README.ja.md', 'LICENSE', 'CHANGELOG.md') {
        $src = Join-Path $root $doc
        if (Test-Path $src) { Copy-Item $src $stage }
    }

    if (Test-Path (Join-Path $root 'docs')) {
        Copy-Item (Join-Path $root 'docs') $stage -Recurse -Force
    }

    if (-not $NoSource) {
        # GPLv3 section 6: ship the source next to the binary
        $crate = Join-Path $stage 'source'
        New-Item -ItemType Directory -Path (Join-Path $crate 'src') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $crate '.cargo') -Force | Out-Null
        Copy-Item (Join-Path $root 'src\main.rs') (Join-Path $crate 'src')
        Copy-Item (Join-Path $root 'src\mallette.rc') (Join-Path $crate 'src')
        Copy-Item (Join-Path $root 'src\mallette.ico') (Join-Path $crate 'src')
        Copy-Item (Join-Path $root 'Cargo.toml') $crate
        Copy-Item (Join-Path $root 'rust-toolchain.toml') $crate
        Copy-Item (Join-Path $root 'Cargo.lock') $crate
        Copy-Item (Join-Path $root 'build.rs') $crate
        Copy-Item (Join-Path $root 'build.ps1') $crate
        Copy-Item (Join-Path $root '.cargo\config.toml') (Join-Path $crate '.cargo')
    }

    # no placeholders, no user name inside the archive
    $bad = @(
        ('this-' + 'repo'),
        ('example.' + 'invalid'),
        ('../' + '../releases'),
        $profile,
        $env:USERNAME
    )
    Get-ChildItem $stage -Recurse -File |
        Where-Object { $_.Extension -in '.md', '.toml', '.rs', '.ps1', '.rc' } |
        ForEach-Object {
            $body = [System.IO.File]::ReadAllText($_.FullName)
            foreach ($needle in $bad) {
                if (-not [string]::IsNullOrWhiteSpace($needle) -and $body.Contains($needle)) {
                    throw "$($_.Name) contains '$needle'"
                }
            }
        }

    if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
    Compress-Archive -Path $stage -DestinationPath $zipPath -CompressionLevel Optimal

    $hash = (Get-FileHash $zipPath -Algorithm SHA256).Hash
    "$hash  $name.zip" | Out-File -FilePath "$zipPath.sha256" -Encoding ascii

    Write-Host ("exe  {0:N0} bytes" -f (Get-Item (Join-Path $stage 'Mallette.exe')).Length)
    Write-Host ("zip  {0:N0} bytes" -f (Get-Item $zipPath).Length)
    Write-Host "sha  $hash"
}
finally {
    Pop-Location
}
