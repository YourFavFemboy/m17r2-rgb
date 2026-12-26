@echo off
taskkill /im m17r2-rgb.exe /f >nul 2>&1
timeout /t 2 /nobreak >nul
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v m17r2-rgb /f >nul 2>&1
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\m17r2-rgb" /f >nul 2>&1
del "%APPDATA%\Microsoft\Windows\Start Menu\Programs\m17 R2 RGB.lnk" >nul 2>&1
cd /d "%TEMP%"
(goto) 2>nul & rmdir /s /q "%LOCALAPPDATA%\Programs\m17r2-rgb"
