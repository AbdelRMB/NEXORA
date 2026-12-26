; NSIS installer of NEXORA, built by `cargo xtask package`.
;
; The folder, the uninstall key and the executable name never change:
; installing it over an earlier version updates it in place.
; The data of the user (%APPDATA%\NEXORA, %LOCALAPPDATA%\NEXORA and the
; secrets of the system vault) are never touched by an update. The
; uninstaller keeps them unless asked to delete them (a box, not checked;
; /DELETEDATA with /S): NEXORA itself does it, before it is removed.
;
; Defines passed by xtask: VERSION (x.y.z), BINARY (path of nexora.exe),
; OUTFILE (path of the installer), optional SCOPE=user (per-user install
; without administrator rights), SIGN (command that signs a file, given
; last) and TEST (`cargo xtask installer-test`: another product, beside an
; installed NEXORA).

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "Sections.nsh"

!ifndef VERSION
    !error "VERSION is required"
!endif
!ifndef BINARY
    !error "BINARY is required"
!endif
!ifndef OUTFILE
    !error "OUTFILE is required"
!endif

!ifdef TEST
    !define PRODUCT "NEXORA Test"
    !define SCHEME "nexora-test"
    !define AUMID "com.nexora.app.test"
!else
    !define PRODUCT "NEXORA"
    !define SCHEME "nexora"
    !define AUMID "com.nexora.app"
!endif
!define EXE "nexora.exe"
; Company + product. Never changes.
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXORA${PRODUCT}"
; The links that open a page of NEXORA, for this user or this computer.
!define LINKS_KEY "Software\Classes\${SCHEME}"
; NEXORA in "Open with", in the default applications and on the folders.
!define FILES_ID "${SCHEME}.file"
!define FILES_KEY "Software\Classes\${FILES_ID}"
!define FOLDER_KEY "Software\Classes\Directory\shell\${SCHEME}"
!define PRODUCT_KEY "Software\${PRODUCT}"
!define CAPABILITIES "${PRODUCT_KEY}\Capabilities"
; AddTypes and RemoveTypes, written by xtask (`opens.rs`).
!include "${TYPES}"

!macro RemoveOpen
    !insertmacro RemoveTypes
    DeleteRegKey ${ROOT} "${FILES_KEY}"
    DeleteRegKey ${ROOT} "${FOLDER_KEY}"
    DeleteRegKey ${ROOT} "${CAPABILITIES}"
    DeleteRegKey /ifempty ${ROOT} "${PRODUCT_KEY}"
    DeleteRegValue ${ROOT} "Software\RegisteredApplications" "${PRODUCT}"
!macroend
!ifdef SIGN
    !uninstfinalize '${SIGN} "%1"' = 0
!endif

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
; 164 x 314, twice as large for the screens of high density.
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
UninstPage custom un.DataPage un.DataPageLeave
!insertmacro MUI_UNPAGE_INSTFILES

; English first: the default when the language of Windows is neither.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString Running ${LANG_ENGLISH} "${PRODUCT} is running. Close it, then select Retry."
LangString Running ${LANG_FRENCH} "${PRODUCT} est ouvert. Fermez-le, puis choisissez Réessayer."
LangString Needs64 ${LANG_ENGLISH} "${PRODUCT} needs a 64-bit (x64) version of Windows 10 or later."
LangString Needs64 ${LANG_FRENCH} "${PRODUCT} nécessite une version 64 bits (x64) de Windows 10 ou plus récente."
LangString Desktop ${LANG_ENGLISH} "Desktop shortcut"
LangString Desktop ${LANG_FRENCH} "Raccourci sur le bureau"
LangString DesktopAbout ${LANG_ENGLISH} "Puts a shortcut to ${PRODUCT} on the desktop."
LangString DesktopAbout ${LANG_FRENCH} "Place un raccourci vers ${PRODUCT} sur le bureau."
LangString Links ${LANG_ENGLISH} "Links to ${PRODUCT}"
LangString Links ${LANG_FRENCH} "Liens vers ${PRODUCT}"
LangString LinksAbout ${LANG_ENGLISH} "Opens the ${SCHEME}:// links, which show a project or a page of ${PRODUCT}."
LangString LinksAbout ${LANG_FRENCH} "Ouvre les liens ${SCHEME}://, qui montrent un projet ou une page de ${PRODUCT}."
LangString Open ${LANG_ENGLISH} "Open files with ${PRODUCT}"
LangString Open ${LANG_FRENCH} "Ouvrir les fichiers avec ${PRODUCT}"
LangString OpenAbout ${LANG_ENGLISH} "Offers ${PRODUCT} for text files, code and folders in the Explorer. Your default applications do not change."
LangString OpenAbout ${LANG_FRENCH} "Propose ${PRODUCT} pour les fichiers texte, le code et les dossiers dans l'Explorateur. Vos applications par défaut ne changent pas."
LangString OpenFolder ${LANG_ENGLISH} "Open with ${PRODUCT}"
LangString OpenFolder ${LANG_FRENCH} "Ouvrir avec ${PRODUCT}"
LangString TextFile ${LANG_ENGLISH} "Text file"
LangString TextFile ${LANG_FRENCH} "Fichier texte"
LangString Editor ${LANG_ENGLISH} "Code and text editor"
LangString Editor ${LANG_FRENCH} "Éditeur de code et de texte"
LangString Required ${LANG_ENGLISH} "The application and its shortcut in the Start menu."
LangString Required ${LANG_FRENCH} "L'application et son raccourci dans le menu Démarrer."
LangString DataTitle ${LANG_ENGLISH} "Your data"
LangString DataTitle ${LANG_FRENCH} "Vos données"
LangString DataSubtitle ${LANG_ENGLISH} "Choose what happens to what ${PRODUCT} keeps for you."
LangString DataSubtitle ${LANG_FRENCH} "Choisissez ce que devient ce que ${PRODUCT} garde pour vous."
LangString DataAbout ${LANG_ENGLISH} "${PRODUCT} keeps a list of your projects, your tasks, notes and snippets, your settings, its backups, and your GitHub connection. Kept, they are found again if you install ${PRODUCT} later.$\r$\n$\r$\nThe folders of your projects are never deleted."
LangString DataAbout ${LANG_FRENCH} "${PRODUCT} garde la liste de vos projets, vos tâches, notes et snippets, vos paramètres, ses sauvegardes et votre connexion GitHub. Conservées, ces données seront retrouvées si vous réinstallez ${PRODUCT} plus tard.$\r$\n$\r$\nLes dossiers de vos projets ne sont jamais supprimés."
LangString DataDelete ${LANG_ENGLISH} "Also delete my data. This cannot be undone."
LangString DataDelete ${LANG_FRENCH} "Supprimer aussi mes données. C'est définitif."
LangString DataLeft ${LANG_ENGLISH} "Some data could not be deleted. What is left is in %APPDATA%\NEXORA and %LOCALAPPDATA%\NEXORA."
LangString DataLeft ${LANG_FRENCH} "Certaines données n'ont pas pu être supprimées. Ce qui reste est dans %APPDATA%\NEXORA et %LOCALAPPDATA%\NEXORA."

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

Section "${PRODUCT}" SecApp
    SectionIn RO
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

    ; Replaced by the section of the links when it is selected.
    WriteRegStr ${ROOT} "${UNINST_KEY}" "Links" "0"
    DeleteRegKey ${ROOT} "${LINKS_KEY}"
    ; The same for "Open with".
    WriteRegStr ${ROOT} "${UNINST_KEY}" "Open" "0"
    !insertmacro RemoveOpen
SectionEnd

Section "$(Desktop)" SecDesktop
    CreateShortcut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
SectionEnd

Section "$(Links)" SecLinks
    ; Nothing after --open is an option: see `links.rs`.
    WriteRegStr ${ROOT} "${LINKS_KEY}" "" "URL:${PRODUCT}"
    WriteRegStr ${ROOT} "${LINKS_KEY}" "URL Protocol" ""
    WriteRegStr ${ROOT} "${LINKS_KEY}\DefaultIcon" "" "$INSTDIR\${EXE},0"
    WriteRegStr ${ROOT} "${LINKS_KEY}\shell\open\command" "" '"$INSTDIR\${EXE}" --open "%1"'
    WriteRegStr ${ROOT} "${UNINST_KEY}" "Links" "1"
SectionEnd

Section "$(Open)" SecOpen
    ; One more choice: the default applications of the user are not touched.
    WriteRegStr ${ROOT} "${FILES_KEY}" "" "$(TextFile)"
    WriteRegStr ${ROOT} "${FILES_KEY}\DefaultIcon" "" "$INSTDIR\${EXE},0"
    WriteRegStr ${ROOT} "${FILES_KEY}\shell\open\command" "" '"$INSTDIR\${EXE}" --file "%1"'
    WriteRegStr ${ROOT} "${CAPABILITIES}" "ApplicationName" "${PRODUCT}"
    WriteRegStr ${ROOT} "${CAPABILITIES}" "ApplicationDescription" "$(Editor)"
    WriteRegStr ${ROOT} "Software\RegisteredApplications" "${PRODUCT}" "${CAPABILITIES}"
    WriteRegStr ${ROOT} "${FOLDER_KEY}" "" "$(OpenFolder)"
    WriteRegStr ${ROOT} "${FOLDER_KEY}" "Icon" "$INSTDIR\${EXE},0"
    WriteRegStr ${ROOT} "${FOLDER_KEY}\command" "" '"$INSTDIR\${EXE}" --file "%1"'
    !insertmacro AddTypes
    WriteRegStr ${ROOT} "${UNINST_KEY}" "Open" "1"
SectionEnd

; Windows keeps the icons it has drawn: an update with another icon would
; still show the old one in the taskbar. SHCNE_UPDATEITEM with SHCNF_PATHW
; for the executable, then SHCNE_ASSOCCHANGED with SHCNF_FLUSH.
Section "-Icons"
    System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x0005, w "$INSTDIR\${EXE}", p 0)'
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
SectionEnd

; After an update, start NEXORA again, through the shell so that it never
; runs with the rights of an elevated installer.
Section "-Restart"
    !ifndef TEST
        ${If} $Updating == "1"
            Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
        ${EndIf}
    !endif
SectionEnd

; After the sections, whose numbers it uses.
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
    ; Update in place: reuse the folder of an installed version.
    ReadRegStr $0 ${ROOT} "${UNINST_KEY}" "InstallLocation"
    ${If} $0 != ""
    ${AndIf} ${FileExists} "$0\*.*"
        StrCpy $INSTDIR $0
    ${EndIf}
    ; An update keeps the shortcuts and the links as they are; the links
    ; did not exist before the version that writes "Links".
    ${If} $Updating == "1"
        !insertmacro UnselectSection ${SecDesktop}
    ${EndIf}
    ReadRegStr $0 ${ROOT} "${UNINST_KEY}" "Links"
    ${If} $0 == "0"
        !insertmacro UnselectSection ${SecLinks}
    ${EndIf}
    ReadRegStr $0 ${ROOT} "${UNINST_KEY}" "Open"
    ${If} $0 == "0"
        !insertmacro UnselectSection ${SecOpen}
    ${EndIf}
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "$(Required)"
    !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "$(DesktopAbout)"
    !insertmacro MUI_DESCRIPTION_TEXT ${SecLinks} "$(LinksAbout)"
    !insertmacro MUI_DESCRIPTION_TEXT ${SecOpen} "$(OpenAbout)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; "1": the data of the user go too.
Var DeleteData
Var DeleteBox

Function un.onInit
    StrCpy $DeleteData "0"
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/DELETEDATA" $R1
    ${IfNot} ${Errors}
        StrCpy $DeleteData "1"
    ${EndIf}
FunctionEnd

Function un.DataPage
    !insertmacro MUI_HEADER_TEXT "$(DataTitle)" "$(DataSubtitle)"
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 0 100% 70u "$(DataAbout)"
    Pop $0
    ${NSD_CreateCheckbox} 0 80u 100% 12u "$(DataDelete)"
    Pop $DeleteBox
    ${If} $DeleteData == "1"
        ${NSD_Check} $DeleteBox
    ${EndIf}
    nsDialogs::Show
FunctionEnd

Function un.DataPageLeave
    ${NSD_GetState} $DeleteBox $0
    ${If} $0 == ${BST_CHECKED}
        StrCpy $DeleteData "1"
    ${Else}
        StrCpy $DeleteData "0"
    ${EndIf}
FunctionEnd

; NEXORA deletes its data: 0 done, 2 it is running, else something is left.
Function un.EraseData
    retry:
    ClearErrors
    ExecWait '"$INSTDIR\${EXE}" --uninstall-cleanup' $0
    ${If} ${Errors}
        StrCpy $0 1
    ${EndIf}
    ${If} $0 == 2
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
        Abort
    ${ElseIf} $0 != 0
        MessageBox MB_OK|MB_ICONEXCLAMATION "$(DataLeft)" /SD IDOK
    ${EndIf}
FunctionEnd

Section "Uninstall"
    !ifdef SCOPE
        SetShellVarContext current
    !else
        SetShellVarContext all
    !endif
    SetRegView 64
    ${If} $DeleteData == "1"
        Call un.EraseData
    ${EndIf}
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
    DeleteRegKey ${ROOT} "${LINKS_KEY}"
    !insertmacro RemoveOpen
    ; Start with Windows (Settings > General), written by the application.
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCT}"
    ; The name and icon of the notifications of Windows, idem.
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\${AUMID}"
    !ifndef TEST
        SetShellVarContext current
        RMDir /r "$APPDATA\${EXE}\EBWebView"
        RMDir "$APPDATA\${EXE}"
    !endif
SectionEnd
