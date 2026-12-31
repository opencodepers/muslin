; Muslin Windows installer (NSIS). Built by scripts/package-windows.ps1.
Unicode True
!ifndef APP_VERSION
  !define APP_VERSION "0.0.0"
!endif
!ifndef STAGE_DIR
  !define STAGE_DIR "dist\.stage"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "dist\muslin-setup.exe"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "packaging\windows\muslin.ico"
!endif
Name "Muslin ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Muslin"
RequestExecutionLevel user
Icon "${ICON_FILE}"
UninstallIcon "${ICON_FILE}"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section "Muslin"
  SetOutPath "$INSTDIR"
  File "${STAGE_DIR}\muslin.exe"
  File "${STAGE_DIR}\muslin-editor.exe"
  File "${STAGE_DIR}\README.md"
  File "${STAGE_DIR}\LICENSE"
  File /r "${STAGE_DIR}\examples"
  CreateDirectory "$SMPROGRAMS\Muslin"
  CreateShortcut "$SMPROGRAMS\Muslin\Muslin Editor.lnk" "$INSTDIR\muslin-editor.exe" "" "$INSTDIR\muslin-editor.exe" 0
  CreateShortcut "$SMPROGRAMS\Muslin\Muslin CLI.lnk" "$INSTDIR\muslin.exe" "" "$INSTDIR\muslin.exe" 0
  CreateShortcut "$SMPROGRAMS\Muslin\Uninstall Muslin.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Muslin Editor.lnk" "$INSTDIR\muslin-editor.exe" "" "$INSTDIR\muslin-editor.exe" 0
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Muslin" "DisplayName" "Muslin"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Muslin" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Muslin" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Muslin" "Publisher" "Muslin"
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\muslin.exe"
  Delete "$INSTDIR\muslin-editor.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /r "$INSTDIR\examples"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Muslin\Muslin Editor.lnk"
  Delete "$SMPROGRAMS\Muslin\Muslin CLI.lnk"
  Delete "$SMPROGRAMS\Muslin\Uninstall Muslin.lnk"
  RMDir "$SMPROGRAMS\Muslin"
  Delete "$DESKTOP\Muslin Editor.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Muslin"
SectionEnd
