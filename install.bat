@echo off
set "SRC=%~dp0src-tauri\target\release"
set "DST=%LOCALAPPDATA%\Programs\m17r2-rgb"
set "RUN=HKCU\Software\Microsoft\Windows\CurrentVersion\Run"
set "UN=HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\m17r2-rgb"
if not exist "%SRC%\m17r2-rgb.exe" echo Build the app first: cargo build --release & exit /b 1
taskkill /im m17r2-rgb.exe /f >nul 2>&1
timeout /t 2 /nobreak >nul
mkdir "%DST%" 2>nul
copy /y "%SRC%\m17r2-rgb.exe" "%DST%" >nul || (echo Copy failed & exit /b 1)
if exist "%SRC%\WebView2Loader.dll" copy /y "%SRC%\WebView2Loader.dll" "%DST%" >nul
copy /y "%~dp0uninstall.bat" "%DST%" >nul
powershell -NoProfile -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Programs')+'\m17 R2 RGB.lnk'); $s.TargetPath=$env:DST+'\m17r2-rgb.exe'; $s.Save()"
reg add "%UN%" /v DisplayName /d "m17 R2 RGB" /f >nul
reg add "%UN%" /v DisplayIcon /d "%DST%\m17r2-rgb.exe" /f >nul
reg add "%UN%" /v UninstallString /d "\"%DST%\uninstall.bat\"" /f >nul
reg query "%RUN%" /v m17r2-rgb >nul 2>&1 && reg add "%RUN%" /v m17r2-rgb /d "\"%DST%\m17r2-rgb.exe\" --hidden" /f >nul
start "" "%DST%\m17r2-rgb.exe"
echo Installed.
