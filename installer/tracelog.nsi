; TraceLog 설치 프로그램. scripts\build-installer.ps1이 VERSION, BIN, OUT을 넘겨 빌드한다.
; 관리자 권한 없이 현재 사용자에게만 설치한다. 활동 기록(%LOCALAPPDATA%\TraceLog\data)은 설치 폴더 밖에 있다.

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!include MUI2.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TraceLog"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
!define WEBVIEW2_KEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "TraceLog"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\TraceLog"
BrandingText "TraceLog ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "TraceLog"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "TraceLog Setup"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Taruboy"

!define MUI_ICON "..\crates\daemon\app.ico"
!define MUI_UNICON "..\crates\daemon\app.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${NSISDIR}\Contrib\Graphics\Wizard\nsis3-grey.bmp"

!define MUI_WELCOMEPAGE_TITLE "TraceLog ${VERSION} 설치"
!define MUI_WELCOMEPAGE_TEXT "TraceLog는 트레이에서 실행되며 하루의 활동을 그림으로 남깁니다.$\r$\n$\r$\n기록하는 것: 마우스 이동·클릭·스크롤, 키보드 구역별 타수, 사용한 앱의 실행 파일 이름과 시각$\r$\n$\r$\n기록하지 않는 것: 입력한 글자와 순서, 창 제목, 웹 주소$\r$\n$\r$\n기록은 이 PC에만 저장됩니다."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\tracelog.exe"
!define MUI_FINISHPAGE_RUN_TEXT "TraceLog 실행"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Korean"

; 실행 중인 뷰어와 수집기에 창 닫기를 보낸다. 수집기는 남은 기록을 저장하고 끝난다.
; 파일을 쓰기로 열 수 있으면 프로세스까지 끝난 것이다.
!macro CLOSE_APP CLASS TITLE FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    FindWindow $0 "${CLASS}" "${TITLE}"
    ${If} $0 <> 0
      SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=5000
    ${EndIf}
    StrCpy $1 0
    ${Do}
      ClearErrors
      FileOpen $2 "$INSTDIR\${FILE}" a
      ${IfNot} ${Errors}
        FileClose $2
        ${ExitDo}
      ${EndIf}
      IntOp $1 $1 + 1
      ${If} $1 > 50
        MessageBox MB_OK|MB_ICONSTOP "TraceLog가 아직 실행 중입니다. 트레이 메뉴에서 종료한 뒤 다시 시도하세요." /SD IDOK
        SetErrorLevel 2
        Quit
      ${EndIf}
      Sleep 200
    ${Loop}
  ${EndIf}
!macroend

!macro CLOSE_ALL
  !insertmacro CLOSE_APP "Tauri Window" "TraceLog" "tracelog-viewer.exe"
  !insertmacro CLOSE_APP "TraceLogCollector" "TraceLog" "tracelog.exe"
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "TraceLog는 64비트 Windows 10 이상에서 실행됩니다." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
FunctionEnd

Section
  !insertmacro CLOSE_ALL
  SetOutPath "$INSTDIR"
  File "${BIN}\tracelog.exe"
  File "${BIN}\tracelog-viewer.exe"
  SetOutPath "$INSTDIR\licenses"
  File "..\crates\viewer\ui\fonts\*.txt"
  File "..\LICENSE"
  File "..\THIRD_PARTY_NOTICES.txt"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\TraceLog.lnk" "$INSTDIR\tracelog.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "TraceLog"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\tracelog.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "TraceLog"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ; Windows 11에는 들어 있고, 일부 Windows 10에는 없다.
  ReadRegStr $0 HKLM "${WEBVIEW2_KEY}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "${WEBVIEW2_KEY}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_YESNO|MB_ICONINFORMATION "로그를 보려면 Microsoft Edge WebView2 런타임이 필요합니다. 기록은 지금부터 쌓을 수 있습니다.$\r$\n$\r$\nMicrosoft 다운로드 페이지를 열까요?" /SD IDNO IDNO +2
    ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/"
  ${EndIf}
SectionEnd

Section "Uninstall"
  !insertmacro CLOSE_ALL
  Delete "$INSTDIR\tracelog.exe"
  Delete "$INSTDIR\tracelog-viewer.exe"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\licenses\JetBrainsMono-OFL.txt"
  Delete "$INSTDIR\licenses\Pretendard-LICENSE.txt"
  Delete "$INSTDIR\licenses\LICENSE"
  Delete "$INSTDIR\licenses\THIRD_PARTY_NOTICES.txt"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\TraceLog.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"

  ; 다른 위치의 TraceLog가 등록한 자동 실행은 건드리지 않는다.
  ReadRegStr $0 HKCU "${RUN_KEY}" "TraceLog"
  ${If} $0 == '"$INSTDIR\tracelog.exe"'
    DeleteRegValue HKCU "${RUN_KEY}" "TraceLog"
    DeleteRegValue HKCU "${APPROVED_KEY}" "TraceLog"
  ${EndIf}

  ; 뷰어의 WebView2 캐시와 테마 설정
  RMDir /r "$LOCALAPPDATA\app.tracelog.viewer"

  ${If} ${FileExists} "$LOCALAPPDATA\TraceLog\data\*.*"
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "지금까지 쌓인 활동 기록도 지울까요? 지우면 되돌릴 수 없습니다.$\r$\n$\r$\n$LOCALAPPDATA\TraceLog\data" /SD IDNO IDNO +3
    RMDir /r "$LOCALAPPDATA\TraceLog\data"
    RMDir "$LOCALAPPDATA\TraceLog"
  ${EndIf}
SectionEnd
