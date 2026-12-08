; PREINSTALL stops the service and app: an upgrade overwrites locked binaries.
!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToLog 'sc.exe stop SciroccoService'
  Pop $0
  Sleep 1000
  Sleep 1000
  Sleep 1000
  Sleep 1000
  Sleep 1000
  nsExec::ExecToLog 'taskkill /F /IM Scirocco.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM scirocco.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM scirocco-service.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM scirocco-cli.exe'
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
    CopyFiles /SILENT "$INSTDIR\scirocco-cli.exe" "$LOCALAPPDATA\Scirocco\bin\scirocco.exe"
    ReadRegStr $1 HKCU "Software\Scirocco" "CliOnPath"
    ${If} $1 != "1"
      ReadRegStr $0 HKCU "Environment" "Path"
      ${If} $0 == ""
        WriteRegStr HKCU "Environment" "Path" "$LOCALAPPDATA\Scirocco\bin"
      ${Else}
        WriteRegStr HKCU "Environment" "Path" "$0;$LOCALAPPDATA\Scirocco\bin"
      ${EndIf}
      WriteRegStr HKCU "Software\Scirocco" "CliOnPath" "1"
      SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=2000
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'sc.exe stop SciroccoService'
  Pop $0
  nsExec::ExecToLog 'sc.exe delete SciroccoService'
  Pop $0
  Delete "$LOCALAPPDATA\Scirocco\bin\scirocco.exe"
  RMDir "$LOCALAPPDATA\Scirocco\bin"
  RMDir "$LOCALAPPDATA\Scirocco"
  DeleteRegValue HKCU "Software\Scirocco" "CliOnPath"
!macroend
