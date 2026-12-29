@echo off
setlocal DisableDelayedExpansion
rem Local selected Forest candidate only. No user arguments or execution-policy overrides.
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -File "%~dp0Start-ForestCandidate.ps1"
exit /b %errorlevel%
