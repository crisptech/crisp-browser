@echo off
rem Starts our WebKit MiniBrowser with its app data redirected into trial\profiles, for
rem crisp-guard idle runs:  crisp-guard idle --exe cmd.exe --seconds 300 -- /c trial\idle-minibrowser.cmd
setlocal
set "PROFILE=%~dp0profiles\minibrowser-idle-%RANDOM%"
mkdir "%PROFILE%\AppData\Local" "%PROFILE%\AppData\Roaming" "%PROFILE%\Temp" >nul 2>&1
set "USERPROFILE=%PROFILE%"
set "LOCALAPPDATA=%PROFILE%\AppData\Local"
set "APPDATA=%PROFILE%\AppData\Roaming"
set "TEMP=%PROFILE%\Temp"
set "TMP=%PROFILE%\Temp"
"%~dp0..\third_party\WebKit\WebKitBuild\Release\bin\MiniBrowser.exe" about:blank
