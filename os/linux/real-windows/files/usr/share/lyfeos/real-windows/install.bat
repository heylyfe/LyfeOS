@echo off
rem Runs once inside Windows, as the last step of its installation.

rem The installer paused Windows' own updates until 2035. Security updates stay on.
for %%v in (PauseFeatureUpdatesStartTime PauseFeatureUpdatesEndTime PauseQualityUpdatesStartTime PauseQualityUpdatesEndTime PauseUpdatesStartTime PauseUpdatesExpiryTime FlightSettingsMaxPauseDays) do reg delete "HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings" /v %%v /f

rem This Windows lets one session in at a time, and LyfeOS brings it.
reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoAdminLogon /t REG_SZ /d 0 /f

rem Each connection asks for the helper too, but in its first minutes this Windows ignores that.
reg add "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run" /v LyfeOS /t REG_SZ /d "C:\Windows\System32\conhost.exe --headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\OEM\helper.ps1" /f

rem Turning off is how LyfeOS knows that the installation is done.
shutdown /s /t 30
