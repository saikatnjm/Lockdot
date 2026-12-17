# Removes Lockdot for the current user. Settings are kept.
Get-Process lockdotd, lockdot -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Lockdot.lnk') -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath('Startup')) 'Lockdot engine.lnk') -ErrorAction SilentlyContinue
Remove-Item (Join-Path $env:LOCALAPPDATA 'Programs\Lockdot') -Recurse -Force -ErrorAction SilentlyContinue
Write-Host 'Lockdot removed.'
