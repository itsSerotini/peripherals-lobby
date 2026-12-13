# Confere a migração Battery Lobby -> Peripherals Lobby.
$new = Get-ItemProperty 'HKCU:\Software\PeripheralsLobby' -ErrorAction SilentlyContinue
$run = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
"Migrated:        $($new.Migrated)"
"Devices salvos:  $((($new.Devices) -split "`n").Count)"
"E9Pro salvo:     $([bool]$new.E9Pro)"
"Run novo:        $($run.PeripheralsLobby)"
"Run antigo:      $(if ($run.BatteryLobby) { $run.BatteryLobby } else { '(removido)' })"
"Pasta antiga:    $(if (Test-Path "$env:LOCALAPPDATA\Programs\BatteryLobby") { 'ainda existe' } else { '(removida)' })"
"Processos:       $((Get-Process PeripheralsLobby, BatteryLobby -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ')"
