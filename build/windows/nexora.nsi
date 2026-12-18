; NSIS installer of NEXORA, built by `cargo xtask package`.
;
; Same identity as the installer of the Go version (folder, uninstall key,
; executable name): installing it over the Go version updates it in place.
; The data of the user (%APPDATA%\NEXORA, %LOCALAPPDATA%\NEXORA and the
; secrets of the system vault) are never touched, neither by the update nor by
; the uninstallation.
;
; Defines passed by xtask: VERSION (x.y.z), BINARY (path of nexora.exe),
; OUTFILE (path of the installer), optional SCOPE=user (per-user install
; without administrator rights).

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
    !error "VERSION is required"
!endif
!ifndef BINARY
    !error "BINARY is required"
!endif
!ifndef OUTFILE
    !error "OUTFILE is required"
!endif

!define PRODUCT "NEXORA"
!define EXE "nexora.exe"
; Key written by the installer of the Go version (company + product).
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXORANEXORA"

!ifdef SCOPE
    !if "${SCOPE}" != "user"
        !error "SCOPE must be user or undefined"
    !endif
    !define ROOT HKCU
    RequestExecutionLevel user
    InstallDir "$LOCALAPPDATA\Programs\${PRODUCT}"
!else
    !define ROOT HKLM
    RequestExecutionLevel admin
    InstallDir "$PROGRAMFILES64\${PRODUCT}\${PRODUCT}"
!endif

Name "${PRODUCT}"
OutFile "${OUTFILE}"
ShowInstDetails show
ShowUninstDetails show
BrandingText "${PRODUCT} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIFileVersion "${VERSION}.0"
VIAddVersionKey /LANG=0 "CompanyName" "${PRODUCT}"
VIAddVersionKey /LANG=0 "FileDescription" "${PRODUCT} Installer"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "ProductName" "${PRODUCT}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "LegalCopyright" "(c) 2026 ${PRODUCT}"

!define MUI_ICON "..\..\crates\nexora-app\resources\icon.ico"
!define MUI_UNICON "..\..\crates\nexora-app\resources\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; English first: the default when the language of Windows is neither.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString Running ${LANG_ENGLISH} "${PRODUCT} is running. Close it, then select Retry."
LangString Running ${LANG_FRENCH} "${PRODUCT} est ouvert. Fermez-le, puis choisissez Réessayer."
LangString Needs64 ${LANG_ENGLISH} "${PRODUCT} needs a 64-bit (x64) version of Windows 10 or later."
LangString Needs64 ${LANG_FRENCH} "${PRODUCT} nécessite une version 64 bits (x64) de Windows 10 ou plus récente."

; Started by NEXORA itself to update (/UPDATE): waits for it to close,
; keeps the shortcuts the user removed, starts it again at the end.
Var Updating

; Removes the executable, asking to close NEXORA while it is in use. An
; update first waits up to 30 seconds for NEXORA to finish closing.
!macro RemoveExe UN
Function ${UN}RemoveExe
    StrCpy $1 0
    retry:
    ClearErrors
    Delete "$INSTDIR\${EXE}"
    ${If} ${Errors}
    ${AndIf} $Updating == "1"
    ${AndIf} $1 < 60
        IntOp $1 $1 + 1
        Sleep 500
        Goto retry
    ${EndIf}
    ${If} ${Errors}
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
        Abort
    ${EndIf}
FunctionEnd
!macroend
!insertmacro RemoveExe ""
!insertmacro RemoveExe "un."

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "$(Needs64)" /SD IDOK
        Abort
    ${EndIf}
    SetRegView 64
    StrCpy $Updating "0"
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/UPDATE" $R1
    ${IfNot} ${Errors}
        StrCpy $Updating "1"
    ${EndIf}
    ; Update in place: reuse the folder of an installed version (Go or Rust).
    ReadRegStr $0 ${ROOT} "${UNINST_KEY}" "InstallLocation"
    ${If} $0 == ""
        ; The Go installer wrote no InstallLocation: use its uninstaller.
        ReadRegStr $0 ${ROOT} "${UNINST_KEY}" "UninstallString"
        ${If} $0 != ""
            StrCpy $1 $0 1
            ${If} $1 == '"'
                StrCpy $0 $0 "" 1
                StrCpy $0 $0 -1
            ${EndIf}
            ${GetParent} $0 $0
        ${EndIf}
    ${EndIf}
    ${If} $0 != ""
    ${AndIf} ${FileExists} "$0\*.*"
        StrCpy $INSTDIR $0
    ${EndIf}
FunctionEnd

Section "Install"
    !ifdef SCOPE
        SetShellVarContext current
    !else
        SetShellVarContext all
    !endif
    SetRegView 64
    SetOutPath "$INSTDIR"
    Call RemoveExe
    File "/oname=${EXE}" "${BINARY}"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
    ${If} $Updating != "1"
        CreateShortcut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
    ${EndIf}

    WriteRegStr ${ROOT} "${UNINST_KEY}" "DisplayName" "${PRODUCT}"
    WriteRegStr ${ROOT} "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr ${ROOT} "${UNINST_KEY}" "Publisher" "${PRODUCT}"
    WriteRegStr ${ROOT} "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE}"
    WriteRegStr ${ROOT} "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr ${ROOT} "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr ${ROOT} "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD ${ROOT} "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD ${ROOT} "${UNINST_KEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD ${ROOT} "${UNINST_KEY}" "EstimatedSize" "$0"

    ; Cache of the WebView2 of the Go version, useless to the Rust version.
    SetShellVarContext current
    RMDir /r "$APPDATA\${EXE}\EBWebView"
    RMDir "$APPDATA\${EXE}"

    ; After an update, start NEXORA again, through the shell so that it
    ; never runs with the rights of an elevated installer.
    ${If} $Updating == "1"
        Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
    ${EndIf}
SectionEnd

Section "Uninstall"
    !ifdef SCOPE
        SetShellVarContext current
    !else
        SetShellVarContext all
    !endif
    SetRegView 64
    Call un.RemoveExe
    Delete "$INSTDIR\uninstall.exe"
    ; Only the files of the installer: never a recursive removal of a
    ; folder the user may have chosen.
    RMDir "$INSTDIR"
    !ifndef SCOPE
        ${GetParent} "$INSTDIR" $0
        ${If} $0 == "$PROGRAMFILES64\${PRODUCT}"
            RMDir "$0"
        ${EndIf}
    !endif
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
    Delete "$DESKTOP\${PRODUCT}.lnk"
    DeleteRegKey ${ROOT} "${UNINST_KEY}"
    ; Start with Windows (Settings > General), written by the application.
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCT}"
    SetShellVarContext current
    RMDir /r "$APPDATA\${EXE}\EBWebView"
    RMDir "$APPDATA\${EXE}"
SectionEnd
