Unicode true
SetCompressor /SOLID lzma
Name "Multi-Display Rust"
OutFile "dist\Multi-Display-Rust-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Multi-Display-Rust"
RequestExecutionLevel user
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section
  SetOutPath "$INSTDIR"
  File "${STAGE}\multi-display.exe"
  SetOutPath "$INSTDIR\ffmpeg"
  File "${STAGE}\ffmpeg\*.*"
  SetOutPath "$INSTDIR\ffmpeg\bin"
  File "${STAGE}\ffmpeg\bin\*.*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Multi-Display Rust.lnk" "$INSTDIR\multi-display.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MultiDisplayRust" "DisplayName" "Multi-Display Rust"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MultiDisplayRust" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Multi-Display Rust.lnk"
  Delete "$INSTDIR\multi-display.exe"
  Delete "$INSTDIR\ffmpeg\bin\ffmpeg.exe"
  Delete "$INSTDIR\ffmpeg\bin\ffplay.exe"
  Delete "$INSTDIR\ffmpeg\bin\ffprobe.exe"
  Delete "$INSTDIR\ffmpeg\bin\avcodec-63.dll"
  Delete "$INSTDIR\ffmpeg\bin\avdevice-63.dll"
  Delete "$INSTDIR\ffmpeg\bin\avfilter-12.dll"
  Delete "$INSTDIR\ffmpeg\bin\avformat-63.dll"
  Delete "$INSTDIR\ffmpeg\bin\avutil-61.dll"
  Delete "$INSTDIR\ffmpeg\bin\swresample-7.dll"
  Delete "$INSTDIR\ffmpeg\bin\swscale-10.dll"
  RMDir "$INSTDIR\ffmpeg\bin"
  Delete "$INSTDIR\ffmpeg\NOTICE.txt"
  Delete "$INSTDIR\ffmpeg\LICENSE.txt"
  Delete "$INSTDIR\ffmpeg\COPYING.GPLv3"
  RMDir "$INSTDIR\ffmpeg"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MultiDisplayRust"
SectionEnd
