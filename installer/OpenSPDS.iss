; Inno Setup 7, Windows x64. Keep the application ID stable across upgrades.
#ifndef PluginVersion
  #error Run installer\build.ps1
#endif

[Setup]
AppId={code:ProfileId}
AppName=Open SPDS
AppVersion={#PluginVersion}
AppVerName=Open SPDS {#PluginVersion} · Open CAD Studio 2026.53
AppPublisher=ArtemChalov
AppPublisherURL=https://github.com/ArtemChalov/Open-SPDS
AppSupportURL=https://github.com/ArtemChalov/Open-SPDS/issues
AppUpdatesURL=https://github.com/ArtemChalov/Open-SPDS/releases/latest
DefaultDirName={code:PluginDirectory}
UsePreviousAppDir=no
UsePreviousLanguage=no
ShowLanguageDialog=auto
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
DirExistsWarning=no
PrivilegesRequired=lowest
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dynamic
SetupMutex=OpenSPDS.UserPlugin.Setup
CloseApplications=no
RestartApplications=no
UninstallFilesDir={app}\uninstall
UninstallDisplayName=Open SPDS (Open CAD Studio 2026.53)
VersionInfoVersion={#FileVersion}
VersionInfoProductTextVersion={#PluginVersion}
VersionInfoDescription=Open SPDS for Open CAD Studio 2026.53 (API 108)
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Open-SPDS-{#PluginVersion}-OpenCADStudio-2026.53-x64-Setup

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Messages]
ru.WelcomeLabel2=Мастер установит Open SPDS {#PluginVersion} для текущего пользователя. Если в этом профиле уже есть Open SPDS, мастер заменит файлы расширения.%n%nСохраните чертежи и закройте Open CAD Studio перед установкой.
en.WelcomeLabel2=Setup will install Open SPDS {#PluginVersion} for the current user, replacing any previous Open SPDS files in this profile.%n%nSave your drawings and close Open CAD Studio before continuing.
ru.FinishedLabelNoIcons=Open SPDS установлен. Запустите Open CAD Studio 2026.53, подтвердите загрузку новой версии local.spds в менеджере плагинов и перезапустите редактор, если он попросит.%n%nНа вкладке Open SPDS выберите «Общие → О программе» и проверьте версию {#PluginVersion} и API 108.
en.FinishedLabelNoIcons=Open SPDS is installed. Start Open CAD Studio 2026.53, approve the new local.spds in Plugin Manager and restart the editor if prompted.%n%nOn the Open SPDS tab, open General → About and check for version {#PluginVersion} and API 108.

[CustomMessages]
ru.EditorTitle=Open CAD Studio 2026.53
en.EditorTitle=Open CAD Studio 2026.53
ru.SelectEditor=Укажите расположение редактора
en.SelectEditor=Locate the editor
ru.EditorHint=Выберите OpenCADStudio.exe версии 2026.53. Редактор не входит в установщик расширения.
en.EditorHint=Select the 2026.53 OpenCADStudio.exe. The editor is a separate download.
ru.WrongEditor=Нужен OpenCADStudio.exe версии 2026.53. Проверьте путь к редактору.
en.WrongEditor=OpenCADStudio.exe version 2026.53 is required. Check the editor path.
ru.InvalidPath=Проверьте путь к каталогу плагинов. Нужен абсолютный путь к профилю Open CAD Studio.
en.InvalidPath=The Open CAD Studio plugins directory must be an absolute path.
ru.Conflict=В каталоге local.spds обнаружен другой или повреждённый пакет. Проверьте его перед установкой.
en.Conflict=The local.spds folder contains a different or damaged package. Check it before installing.

[Files]
Source: "..\assets\fonts\GOSTTypeB-oSPDS-*"; DestDir: "{code:FontDirectory}"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\dist\local.spds\spds.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\local.spds\plugin.toml"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\assets\ocs\LICENSE"; DestDir: "{app}\docs\assets\ocs"; Flags: ignoreversion
Source: "..\assets\ocs\NOTICE.txt"; DestDir: "{app}\docs\assets\ocs"; Flags: ignoreversion
Source: "..\tests\*.md"; DestDir: "{app}\docs\tests"; Flags: ignoreversion recursesubdirs
Source: "..\dist\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}\docs"; Flags: ignoreversion

[Code]
var
  EditorPage: TInputFileWizardPage;
  DetectedEditor: String;

function PluginRoot: String;
begin
  Result := GetEnv('OCS_PLUGINS_DIR');
  if Result = '' then begin
    Result := GetEnv('APPDATA');
    if Result = '' then Result := ExpandConstant('{userappdata}');
    Result := AddBackslash(Result) + 'OpenCADStudio\plugins';
  end;
  StringChangeEx(Result, '/', '\', True);
end;

function FontDirectory(Param: String): String;
begin
  Result := GetEnv('APPDATA');
  if Result = '' then Result := ExpandConstant('{userappdata}');
  Result := AddBackslash(Result) + 'OpenCADStudio\fonts';
end;

function PluginDirectory(Param: String): String;
begin
  Result := ExpandFileName(AddBackslash(PluginRoot) + 'local.spds');
end;

function ProfileId(Param: String): String;
begin
  Result := 'OpenSPDS.local.spds.' + GetSHA256OfUnicodeString(Lowercase(PluginDirectory('')));
end;

function InitializeSetup: Boolean;
var
  Root: String;
begin
  Root := PluginRoot;
  Result := (Copy(Root, 1, 2) = '\\') or (Copy(Root, 2, 2) = ':\');
  if not Result then
    SuppressibleMsgBox(CustomMessage('InvalidPath'), mbError, MB_OK, IDOK);
end;

function SupportedEditor(Path: String): Boolean;
var
  MS, LS: Cardinal;
begin
  Result := (CompareText(ExtractFileName(Path), 'OpenCADStudio.exe') = 0) and
    GetVersionNumbers(Path, MS, LS) and (MS = (2026 shl 16) + 53);
end;

procedure InitializeWizard;
begin
  DetectedEditor := ExpandConstant('{param:EDITOR|}');
  if DetectedEditor = '' then begin
    DetectedEditor := ExpandConstant('{commonpf64}\Open CAD Studio\OpenCADStudio.exe');
    if not SupportedEditor(DetectedEditor) then
      DetectedEditor := ExpandConstant('{localappdata}\Programs\Open CAD Studio\OpenCADStudio.exe');
  end;
  EditorPage := CreateInputFilePage(wpWelcome, CustomMessage('EditorTitle'),
    CustomMessage('SelectEditor'), CustomMessage('EditorHint'));
  EditorPage.Add('OpenCADStudio.exe', 'OpenCADStudio.exe|OpenCADStudio.exe', '.exe');
  EditorPage.Values[0] := DetectedEditor;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = EditorPage.ID) and SupportedEditor(DetectedEditor);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = EditorPage.ID) and not SupportedEditor(EditorPage.Values[0]) then begin
    SuppressibleMsgBox(CustomMessage('WrongEditor'), mbError, MB_OK, IDOK);
    Result := False;
  end;
end;

function OurPackage(const Dir: String): Boolean;
var
  Lines: TArrayOfString;
  I: Integer;
  Line: String;
begin
  Result := False;
  if not FileExists(Dir + 'plugin.toml') then begin
    Result := not FileExists(Dir + 'spds.dll');
    Exit;
  end;
  if not LoadStringsFromFile(Dir + 'plugin.toml', Lines) then Exit;
  for I := 0 to GetArrayLength(Lines) - 1 do begin
    Line := Trim(Lines[I]);
    if Line = '[plugin]' then Continue;
    if Copy(Line, 1, 1) = '[' then Exit;
    if Trim(Copy(Line, 1, Pos('=', Line) - 1)) = 'id' then begin
      Result := Trim(Copy(Line, Pos('=', Line) + 1, Length(Line))) = '"local.spds"';
      Exit;
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not SupportedEditor(EditorPage.Values[0]) then
    Result := CustomMessage('WrongEditor')
  else if CompareText(ExpandConstant('{app}'), PluginDirectory('')) <> 0 then
    Result := CustomMessage('InvalidPath')
  else if not OurPackage(ExpandConstant('{app}\')) then
    Result := CustomMessage('Conflict');
end;
