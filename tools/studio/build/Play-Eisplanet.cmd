@echo off
setlocal DisableDelayedExpansion
rem The native game currently opens assets relative to its working directory.
pushd "%~dp0" || exit /b 1
set "BEVY_ASSET_ROOT="
set "CARGO_MANIFEST_DIR="
"%~dp0eisplanet.exe"
set "game_exit=%errorlevel%"
popd
exit /b %game_exit%
