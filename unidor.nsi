; Instalador NSIS para Unidor GoPro
!include "MUI2.nsh"

; Configuración general
Name "Unidor GoPro"
OutFile "UnidorGoPro-Setup.exe"
InstallDir "$PROGRAMFILES64\Unidor GoPro"
InstallDirRegKey "HKLM\Software\Unidor GoPro" "InstallDir"
RequestExecutionLevel admin

; Icono del instalador
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"

; Idiomas
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"

; Paginas de instalacion
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Paginas de desinstalacion
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

UninstallText "Uninstall Unidor GoPro"

; Seccion principal: instalar archivos
Section "Unidor GoPro"
  SectionIn RO
  SetOutPath "$INSTDIR"

  ; Ejecutable principal
  File "target\x86_64-pc-windows-gnu\release\UnidorGoPro.exe"

  ; Iconos
  File "icon.ico"
  File "icon.png"

  ; Menu Inicio
  CreateDirectory "$SMPROGRAMS\Unidor GoPro"
  CreateShortcut "$SMPROGRAMS\Unidor GoPro\Unidor GoPro.lnk" "$INSTDIR\UnidorGoPro.exe"

  ; Acceso directo en escritorio
  CreateShortcut "$DESKTOP\Unidor GoPro.lnk" "$INSTDIR\UnidorGoPro.exe"

  ; Registro del directorio para reinstalaciones
  WriteRegStr HKLM "Software\Unidor GoPro" "InstallDir" "$INSTDIR"

  ; Crear desinstalador
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

; Seccion de desinstalacion
Section "Uninstall"
  SectionIn RO

  ; Quitar accesos directos
  Delete "$SMPROGRAMS\Unidor GoPro\Unidor GoPro.lnk"
  RMDir "$SMPROGRAMS\Unidor GoPro"
  Delete "$DESKTOP\Unidor GoPro.lnk"

  ; Quitar archivos
  Delete "$INSTDIR\UnidorGoPro.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\icon.png"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  ; Quitar registro
  DeleteRegKey HKLM "Software\Unidor GoPro"
SectionEnd
