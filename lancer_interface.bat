@echo off
REM Lance l interface du tableau a palettes
cd /d "%~dp0"
py fia_gui.py
if errorlevel 1 pause
