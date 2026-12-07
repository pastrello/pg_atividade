# Only intended for a disposable Windows CI runner. Never use against existing installs.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Teste restrito ao runner descartavel do GitHub Actions.' }
Set-Location (Join-Path $PSScriptRoot '..')
$setup = @(Get-ChildItem 'installer-dist\PGActivity-RS-*-windows-x64-setup.exe' -File)
if ($setup.Count -ne 1) { throw 'Esperado exatamente um instalador.' }
$install = Join-Path $env:RUNNER_TEMP "pgactivity-installer-test-$([guid]::NewGuid())"
$data = Join-Path $env:LOCALAPPDATA 'PGActivity-RS'
if (Test-Path $data) { throw 'Dados existentes; teste interrompido para evitar alteracao.' }
$null = New-Item -ItemType Directory $data
$sentinel = Join-Path $data 'profiles.toml'
$fixture = "ci-installer-preserve-$([guid]::NewGuid())"
Set-Content -LiteralPath $sentinel -Value $fixture -Encoding utf8
function Run-Checked([string]$Exe, [string]$Arguments) {
    $proc = Start-Process -FilePath $Exe -ArgumentList $Arguments -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw "Processo falhou: $Exe (exit $($proc.ExitCode))" }
}
function Assert-Installed {
    $target = Join-Path $install 'pgactivity.exe'
    if (-not (Test-Path $target -PathType Leaf)) { throw 'Executavel nao instalado.' }
    if ((Get-FileHash $target).Hash -ne (Get-FileHash 'dist\pgactivity.exe').Hash) { throw 'Executavel instalado diverge do original.' }
    if ((Get-Content $sentinel -Raw).Trim() -ne $fixture) { throw 'Dados de usuario alterados.' }
    if (-not (Test-Path (Join-Path $install 'unins000.exe'))) { throw 'Desinstalador ausente.' }
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'PGActivity-RS.lnk'
    if (-not (Test-Path $shortcut -PathType Leaf)) { throw 'Atalho do menu iniciar ausente.' }
}
try {
    $arguments = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=""$install"" /TASKS="""" /LOG=""$env:RUNNER_TEMP\pgactivity-install.log"""
    Run-Checked $setup[0].FullName $arguments
    Assert-Installed
    Run-Checked $setup[0].FullName $arguments
    Assert-Installed
    Run-Checked (Join-Path $install 'unins000.exe') "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART"
    if (Test-Path (Join-Path $install 'pgactivity.exe')) { throw 'Desinstalacao deixou executavel.' }
    if ((Get-Content $sentinel -Raw).Trim() -ne $fixture) { throw 'Desinstalacao alterou dados de usuario.' }
    Write-Host 'PASS: instalacao, reinstalacao, atalho, hash, desinstalacao e preservacao de perfil.'
} finally {
    if (Test-Path $sentinel) { Remove-Item -LiteralPath $sentinel -Force }
    if ((Test-Path $data) -and -not (Get-ChildItem -LiteralPath $data -Force)) { Remove-Item -LiteralPath $data }
}
