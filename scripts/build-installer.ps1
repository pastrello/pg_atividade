param()
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$root = (Get-Location).Path
if (-not (Test-Path 'dist\pgactivity.exe' -PathType Leaf)) { throw 'Execute scripts/build.ps1 antes de gerar o instalador.' }
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$').Groups[1].Value
if (-not $version) { throw 'Versao invalida em Cargo.toml.' }
$expected = (Get-Content 'dist\pgactivity.exe.sha256' -Raw).Trim().Split(' ')[0]
if ((Get-FileHash 'dist\pgactivity.exe' -Algorithm SHA256).Hash -ne $expected) { throw 'Hash do executavel nao confere.' }
$command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
$compiler = if ($command) { $command.Source } else { $null }
if (-not $compiler) {
    $roots = @($env:ProgramFiles, [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) | Where-Object { $_ }
    foreach ($p in $roots) {
        $candidate = Join-Path $p 'Inno Setup 6\ISCC.exe'
        if (Test-Path $candidate -PathType Leaf) { $compiler = $candidate; break }
    }
}
if (-not $compiler) { throw 'Instale Inno Setup 6 (https://jrsoftware.org/isinfo.php) com ISCC.exe.' }
New-Item -ItemType Directory -Force 'installer-dist' | Out-Null
$name = "PGActivity-RS-$version-windows-x64-setup.exe"
$output = Join-Path $root "installer-dist\$name"
if (Test-Path $output) { Remove-Item -LiteralPath $output -Force }
& $compiler "/DAppVersion=$version" (Join-Path $root 'installer\pgactivity.iss')
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $output -PathType Leaf)) { throw 'Falha ao compilar instalador.' }
$hash = (Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $name" | Set-Content -LiteralPath "$output.sha256" -Encoding ascii
Write-Host "Installer: $output"
