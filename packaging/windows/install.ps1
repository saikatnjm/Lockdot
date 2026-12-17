# Installs Lockdot for the current user (no admin needed).
$ErrorActionPreference = 'Stop'
$src  = Split-Path -Parent $MyInvocation.MyCommand.Path
$dest = Join-Path $env:LOCALAPPDATA 'Programs\Lockdot'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Get-Process lockdotd -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item (Join-Path $src 'lockdot.exe'), (Join-Path $src 'lockdotd.exe') $dest -Force

$shell = New-Object -ComObject WScript.Shell
$start = Join-Path ([Environment]::GetFolderPath('Programs')) 'Lockdot.lnk'
$s = $shell.CreateShortcut($start); $s.TargetPath = Join-Path $dest 'lockdot.exe'; $s.WorkingDirectory = $dest; $s.Save()
$boot = Join-Path ([Environment]::GetFolderPath('Startup')) 'Lockdot engine.lnk'
$s = $shell.CreateShortcut($boot); $s.TargetPath = Join-Path $dest 'lockdotd.exe'; $s.WorkingDirectory = $dest; $s.WindowStyle = 7; $s.Save()

Start-Process (Join-Path $dest 'lockdotd.exe') -WindowStyle Hidden
Write-Host 'Lockdot installed. Open Lockdot from the Start Menu to set your PIN.'
