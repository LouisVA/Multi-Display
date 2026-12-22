Unicode true
Name "Multi-Display Rust"
OutFile "dist\Multi-Display-Rust-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Multi-Display-Rust"
RequestExecutionLevel user
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section
  SetOutPath "$INSTDIR"
  File "target\release\multi-display.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Multi-Display Rust.lnk" "$INSTDIR\multi-display.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MultiDisplayRust" "DisplayName" "Multi-Display Rust"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MultiDisplayRust" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Multi-Display Rust.lnk"
  Delete "$INSTDIR\multi-display.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MultiDisplayRust"
SectionEnd
