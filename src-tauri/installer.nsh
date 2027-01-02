; PREINSTALL stops the service and app: an upgrade overwrites locked binaries.
!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToLog 'sc.exe stop SciroccoService'
  Pop $0
  Sleep 1000
  Sleep 1000
  Sleep 1000
  Sleep 1000
  Sleep 1000
  nsExec::ExecToLog "powershell.exe -NoProfile -NonInteractive -Command $\"Get-Process -Name scirocco -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '$INSTDIR\Scirocco.exe' -or $$_.Path -eq '$INSTDIR\scirocco.exe' } | Stop-Process -Force$\""
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM scirocco-service.exe'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$INSTDIR\scirocco-service.exe"
    nsExec::ExecToLog 'sc.exe query SciroccoService'
    Pop $0
    ${If} $0 == 0
      nsExec::ExecToLog 'sc.exe config SciroccoService binPath= $\"$INSTDIR\scirocco-service.exe$\"'
      Pop $0
    ${Else}
      nsExec::ExecToLog 'sc.exe create SciroccoService binPath= $\"$INSTDIR\scirocco-service.exe$\" start= auto DisplayName= $\"Scirocco Tunnel Service$\"'
      Pop $0
    ${EndIf}
    nsExec::ExecToLog 'sc.exe start SciroccoService'
    Pop $0
  ${EndIf}

  ${If} ${FileExists} "$INSTDIR\scirocco-cli.exe"
    CreateDirectory "$LOCALAPPDATA\Scirocco\bin"
    Delete "$LOCALAPPDATA\Scirocco\bin\scirocco.exe.old"
    IfFileExists "$LOCALAPPDATA\Scirocco\bin\scirocco.exe" 0 +3
      Rename "$LOCALAPPDATA\Scirocco\bin\scirocco.exe" "$LOCALAPPDATA\Scirocco\bin\scirocco.exe.old"
      Delete /REBOOTOK "$LOCALAPPDATA\Scirocco\bin\scirocco.exe.old"
    CopyFiles /SILENT "$INSTDIR\scirocco-cli.exe" "$LOCALAPPDATA\Scirocco\bin\scirocco.exe"
    ReadRegStr $1 HKCU "Software\Scirocco" "CliOnPath"
    ${If} $1 != "1"
      nsExec::ExecToLog "powershell.exe -NoProfile -NonInteractive -Command $\"$$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $$true); if ($$k) { $$p = $$k.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$t = '$LOCALAPPDATA\Scirocco\bin'.TrimEnd('\'); $$parts = @($$p -split ';' | Where-Object { $$_ }); if (-not ($$parts | Where-Object { $$_.TrimEnd('\') -ieq $$t })) { $$parts += $$t; $$k.SetValue('Path', ($$parts -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString) }; $$k.Close() }$\""
      Pop $0
      WriteRegStr HKCU "Software\Scirocco" "CliOnPath" "1"
      SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=2000
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'sc.exe stop SciroccoService'
  Pop $0
  Sleep 500
  nsExec::ExecToLog 'taskkill /F /IM scirocco-service.exe'
  Pop $0
  nsExec::ExecToLog 'sc.exe delete SciroccoService'
  Pop $0
  Delete "$LOCALAPPDATA\Scirocco\bin\scirocco.exe"
  Delete "$LOCALAPPDATA\Scirocco\bin\scirocco.exe.old"
  RMDir "$LOCALAPPDATA\Scirocco\bin"
  RMDir "$LOCALAPPDATA\Scirocco"
  nsExec::ExecToLog "powershell.exe -NoProfile -NonInteractive -Command $\"$$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $$true); if ($$k) { $$p = $$k.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$t = '$LOCALAPPDATA\Scirocco\bin'.TrimEnd('\'); $$parts = ($$p -split ';') | Where-Object { $$_ -and $$_.TrimEnd('\') -ine $$t }; $$k.SetValue('Path', ($$parts -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString); $$k.Close() }$\""
  Pop $0
  DeleteRegValue HKCU "Software\Scirocco" "CliOnPath"
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=2000
!macroend
