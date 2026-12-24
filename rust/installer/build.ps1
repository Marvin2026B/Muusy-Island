$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (!(Test-Path $compiler) -and $env:GITHUB_ACTIONS -eq 'true') {
    $inno = Join-Path $env:RUNNER_TEMP 'inno-6.7.3.exe'
    Invoke-WebRequest 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_3/innosetup-6.7.3.exe' -OutFile $inno
    if ((Get-FileHash $inno).Hash -ne '9c73c3bae7ed48d44112a0f48e66742c00090bdb5bef71d9d3c056c66e97b732') { throw 'Compiler hash mismatch' }
    $dir = Join-Path $env:RUNNER_TEMP 'Inno6'
    $process = Start-Process $inno -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /DIR=""$dir""" -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode) { throw 'Compiler installation failed' }
    $compiler = Join-Path $dir 'ISCC.exe'
}
if (!(Test-Path $compiler)) { throw 'Install Inno Setup 6 first.' }
if ((Get-FileHash Muusy-Firefox-1.5.9.xpi).Hash -ne '800B6A5BABB0192DD6B2B7DFC496DF2FB4ABC137454CEF4D00CEA942108DF5D6') { throw 'Unexpected Firefox package' }
foreach ($name in 'Chrome','Opera','Opera GX','Firefox') {
    $manifest = Get-Content "../portable/bridges/$name Bridge/manifest.json" -Raw | ConvertFrom-Json
    if ($manifest.version -ne '1.5.9') { throw "Bridge mismatch: $name" }
}
& $compiler /Qp setup.iss
if ($LASTEXITCODE) { throw 'Setup build failed' }
Get-FileHash ../release/Muusy-Island-Setup.exe
