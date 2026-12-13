# Instala o Battery Lobby em %LOCALAPPDATA%\Programs\BatteryLobby e inicia.
# O próprio app se registra para iniciar com o Windows (desative pelo menu da bandeja).
$ErrorActionPreference = 'Stop'
$src = Join-Path $PSScriptRoot 'dist\BatteryLobby.exe'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\BatteryLobby'
New-Item -ItemType Directory -Force $dir | Out-Null
Get-Process BatteryLobby -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300
Copy-Item $src $dir -Force
Start-Process (Join-Path $dir 'BatteryLobby.exe')
Start-Sleep -Seconds 2
$run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name BatteryLobby -ErrorAction SilentlyContinue).BatteryLobby
Write-Host "Instalado em $dir"
Write-Host "Inicio automatico: $run"
