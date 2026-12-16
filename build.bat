@echo off
setlocal
title Building Twitch Category Picker
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust ^(cargo^) was not found. Install it from https://rustup.rs and run this again.
  pause
  exit /b 1
)

echo Building... the first build downloads libraries and can take 5-10 minutes.
cd src-tauri
cargo build --release
if errorlevel 1 (
  echo.
  echo Build failed. Scroll up for the first "error" line.
  pause
  exit /b 1
)
cd ..

if not exist dist mkdir dist
copy /y "src-tauri\target\release\twitch-category-picker.exe" "dist\TwitchCategoryPicker.exe" >nul
echo.
echo Done! Your app is at: %cd%\dist\TwitchCategoryPicker.exe
echo config.ini and a logs folder are created next to it on first launch.
start "" explorer "%cd%\dist"
pause
