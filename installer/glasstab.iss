; GlassTab per-user installer (Inno Setup 6). Build with build-installer.bat.
; Installs to %LOCALAPPDATA%\Programs\GlassTab without admin rights, adds a Start menu
; shortcut, installs Microsoft Edge WebView2 if it is missing, and uninstalls cleanly.

#define AppName "GlassTab"
; Keep in sync with Cargo.toml.
#define AppVersion "0.2.1"
#define AppExe "GlassTab.exe"
#define WebView2Key "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
#define WebView2Bootstrapper "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId={{8C3F5E2A-6B1D-4F7A-9E2C-3D4B5A6C7E8F}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 1809 or later: needed for WebView2 and capture-exclusion APIs.
MinVersion=10.0.17763
OutputDir=..\dist
OutputBaseFilename=GlassTab-Setup-{#AppVersion}
SetupIconFile=glasstab.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
; Shown before installing: what GlassTab connects to, and the WebView2 install.
InfoBeforeFile=..\PRIVACY.md
; Matches the app's single-instance mutex, so setup asks the user to quit a running GlassTab.
AppMutex=GlassTab.SingleInstance
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\glasstab.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

[Icons]
; Shortcuts use the icon embedded in GlassTab.exe.
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch GlassTab"; Flags: nowait postinstall skipifsilent
; In-app updates run setup silently; start GlassTab again once it finishes.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: WizardSilent

[Code]
function HasWebView2Version(RootKey: Integer; SubKey: String): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(RootKey, SubKey, 'pv', Version) and (Version <> '') and (Version <> '0.0.0.0');
end;

function IsWebView2Installed: Boolean;
begin
  Result := HasWebView2Version(HKLM, 'SOFTWARE\WOW6432Node\{#WebView2Key}')
    or HasWebView2Version(HKCU, 'Software\{#WebView2Key}');
end;

{ Runs before files are copied (also in silent installs). Returning text aborts setup with that message. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Result := '';
  if IsWebView2Installed then
    Exit;
  try
    DownloadTemporaryFile('{#WebView2Bootstrapper}', 'MicrosoftEdgeWebview2Setup.exe', '', nil);
  except
    Result := 'GlassTab needs Microsoft Edge WebView2, and it could not be downloaded (' + GetExceptionMessage + '). '
      + 'Check your internet connection and run setup again.';
    Exit;
  end;
  if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ResultCode)
    or (ResultCode <> 0) then
    Result := 'Microsoft Edge WebView2 could not be installed (code ' + IntToStr(ResultCode) + '). '
      + 'Install it from {#WebView2Bootstrapper} and run setup again.';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  StartupCommand: String;
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;
  { Remove the "Start with Windows" entry, but only if it points at this installation. }
  if RegQueryStringValue(HKCU, '{#RunKey}', '{#AppName}', StartupCommand)
    and (Pos(Lowercase(ExpandConstant('{app}')), Lowercase(StartupCommand)) > 0) then
    RegDeleteValue(HKCU, '{#RunKey}', '{#AppName}');
  if not UninstallSilent and (MsgBox('Also delete your GlassTab settings and website sign-ins?',
    mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
  begin
    DelTree(ExpandConstant('{userappdata}\{#AppName}'), True, True, True);
    DelTree(ExpandConstant('{localappdata}\{#AppName}'), True, True, True);
  end;
end;
