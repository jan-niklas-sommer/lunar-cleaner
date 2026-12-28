@echo off
setlocal
cd /d "%~dp0"
set "FOREST_ASSET_ROOT=%~dp0runtime-assets"
set "FOREST_PROOF="
set "FOREST_TOOL_REVIEW="
set "FOREST_TOOL_VFX="
set "FOREST_MATERIAL_WIDE="
set "FOREST_REVIEW_ROUTE="
set "FOREST_MATERIAL_PROOF="
set "FOREST_GLOBAL_PROOF="
set "FOREST_GLOBAL_GAMEPLAY_PROOF="
set "FOREST_MATERIAL_GLOBE="
set "FOREST_MATERIAL_AUDIT="
set "FOREST_NATURE_PIXELS="
set "FOREST_SANDBOX="
set "FOREST_LOAD="
set "FOREST_SAVE_PATH="

set "FOREST_FLEET_PROOF="
set "FOREST_FLEET_AUDIO_PROOF="
set "FOREST_FLEET_CLIP="
"%~dp0Waldflotte.exe" --fahrzeuge --probefahrt
if errorlevel 1 (
  echo Die Waldflotte ist mit einem Fehler beendet worden.
  pause
  exit /b 1
)
endlocal
