; An installer like most of them: pages, a Start menu entry, one on the desktop.
Name "Teacup"
OutFile "Teacup Setup.exe"
InstallDir "$PROGRAMFILES\Teacup"
RequestExecutionLevel admin
Page directory
Page instfiles
Section
  SetOutPath $INSTDIR
  File "Teacup.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Teacup"
  CreateShortcut "$SMPROGRAMS\Teacup\Teacup.lnk" "$INSTDIR\Teacup.exe"
  CreateShortcut "$SMPROGRAMS\Teacup\Uninstall Teacup.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Teacup.lnk" "$INSTDIR\Teacup.exe"
SectionEnd
Section Uninstall
  RMDir /r "$INSTDIR"
SectionEnd
