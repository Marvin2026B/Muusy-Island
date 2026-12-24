$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Only run on a disposable GitHub runner' }
Set-Location $PSScriptRoot
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Muusy Island 2'
$settings = Join-Path $env:LOCALAPPDATA 'Muusy Island 2\settings.json'
if ((Test-Path $dir) -or (Test-Path $settings)) { throw 'Expected a clean runner' }
function Invoke-SetupCheck([string]$File) {
    $p = Start-Process $File -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LANG=de' -Wait -WindowStyle Hidden -PassThru
    if ($p.ExitCode) { throw "$File failed with $($p.ExitCode)" }
}
Invoke-SetupCheck '../release/Muusy-Island-Setup.exe'
$exe = Join-Path $dir 'MuusyIsland2.exe'
if ((Get-FileHash $exe).Hash -ne (Get-FileHash ../portable/MuusyIsland2.exe).Hash) { throw 'Wrong executable' }
$shell = New-Object -ComObject WScript.Shell
foreach ($shortcut in @("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Muusy Island\Muusy Island.lnk", "$([Environment]::GetFolderPath('Desktop'))\Muusy Island.lnk")) {
    if ($shell.CreateShortcut($shortcut).TargetPath -ne $exe) { throw "Wrong shortcut: $shortcut" }
}
foreach ($file in 'connect.html','bridges\Muusy-Firefox-1.5.9.xpi','bridges\Chrome Bridge\manifest.json','bridges\Opera Bridge\manifest.json','bridges\Opera GX Bridge\manifest.json') {
    if (!(Test-Path (Join-Path $dir $file))) { throw "Missing $file" }
}
New-Item -ItemType Directory -Force (Split-Path $settings) | Out-Null
Set-Content $settings '{"apps":[],"marker":"preserve"}'
$before = (Get-FileHash $settings).Hash
Invoke-SetupCheck '../release/Muusy-Island-Setup.exe'
if ((Get-FileHash $settings).Hash -ne $before) { throw 'Settings lost on upgrade' }
Invoke-SetupCheck (Join-Path $dir 'unins000.exe')
if ((Test-Path $exe) -or (Get-FileHash $settings).Hash -ne $before) { throw 'Uninstall failed' }
