# Instala o Peripherals Lobby em %LOCALAPPDATA%\Programs\PeripheralsLobby e inicia.
# O próprio app se registra para iniciar com o Windows (desative em Configurações).
$ErrorActionPreference = 'Stop'
# Release zip: the exe is next to this script; repository checkout: dist\.
$src = Join-Path $PSScriptRoot 'PeripheralsLobby.exe'
if (-not (Test-Path $src)) { $src = Join-Path $PSScriptRoot 'dist\PeripheralsLobby.exe' }
$dir = Join-Path $env:LOCALAPPDATA 'Programs\PeripheralsLobby'

# Versão antiga (Battery Lobby): encerra e remove.
Get-Process BatteryLobby, PeripheralsLobby -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300
$old = Join-Path $env:LOCALAPPDATA 'Programs\BatteryLobby'
if (Test-Path $old) { Remove-Item $old -Recurse -Force }
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name BatteryLobby -ErrorAction SilentlyContinue

New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item $src $dir -Force
Start-Process (Join-Path $dir 'PeripheralsLobby.exe')
Start-Sleep -Seconds 2
$run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name PeripheralsLobby -ErrorAction SilentlyContinue).PeripheralsLobby
Write-Host "Instalado em $dir"
Write-Host "Inicio automatico: $run"
