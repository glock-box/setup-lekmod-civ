; LEKMOD / Lekmap installer for Sid Meier's Civilization V (Windows)
; Build with installer\build.ps1 (or: ISCC.exe lekmod-setup.iss after versions.iss has been generated).
; The wizard collects choices; installer\lekmod-setup.ps1 does the download, backup, install and cleanup.

#define MyAppName "LEKMOD Installer"
#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif


[Setup]
AppId={{7C1E4B62-5D3A-4F0E-9B8A-2E6D1F0C3A57}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=glock-box
AppPublisherURL=https://github.com/glock-box/setup-lekmod-civ
DefaultDirName={code:GetDefaultCiv5Dir}
DirExistsWarning=no
AppendDefaultDirName=no
UsePreviousAppDir=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=admin
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=LekmodCivSetup-{#MyAppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName={#MyAppName} (LEKMOD / Lekmap for Civilization V)
SetupLogging=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
SelectDirLabel3=Setup will install LEKMOD into [name/ver]'s Assets\DLC folder and Lekmap into its Assets\Maps folder.
SelectDirBrowseLabel=Civilization V is usually in C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization V. Click Next to continue. If Setup could not find it, click Browse and pick the Civilization V folder.

[Files]
Source: "lekmod-setup.ps1"; DestDir: "{app}\.lekmod-installer"; Flags: ignoreversion
Source: "versions.json"; DestDir: "{app}\.lekmod-installer"; Flags: ignoreversion

[UninstallDelete]
Type: filesandordirs; Name: "{app}\.lekmod-installer"

[Code]
#include "versions.iss"
var
  LekmodPage: TInputOptionWizardPage;
  LekmapPage: TInputOptionWizardPage;
  SourcePage: TInputFileWizardPage;
  LekmodIds, LekmapIds: TArrayOfString;
  DetectedDir: String;
  EngineFailed: Boolean;
  EngineError: String;

function TrimQuotes(const S: String): String;
var
  R: String;
begin
  R := Trim(S);
  if (Length(R) >= 2) and (R[1] = '"') and (R[Length(R)] = '"') then
    R := Copy(R, 2, Length(R) - 2);
  Result := R;
end;

function LooksLikeCiv5(const Dir: String): Boolean;
begin
  Result := (Dir <> '') and DirExists(Dir) and
    (FileExists(AddBackslash(Dir) + 'CivilizationV.exe') or
     FileExists(AddBackslash(Dir) + 'CivilizationV_DX11.exe') or
     DirExists(AddBackslash(Dir) + 'Assets\DLC'));
end;

function ReadSteamPath: String;
var
  S: String;
begin
  S := '';
  if not RegQueryStringValue(HKCU, 'Software\Valve\Steam', 'SteamPath', S) then
    if not RegQueryStringValue(HKLM32, 'SOFTWARE\Valve\Steam', 'InstallPath', S) then
      RegQueryStringValue(HKLM64, 'SOFTWARE\Valve\Steam', 'InstallPath', S);
  Result := TrimQuotes(S);
  StringChangeEx(Result, '/', '\', True);
end;

{ Pulls every "path" "..." value (and old-style "1" "D:\\Lib") out of libraryfolders.vdf. }
procedure CollectLibraries(const SteamRoot: String; Libraries: TStringList);
var
  Lines: TArrayOfString;
  I, P, Q: Integer;
  Line, Value, Lower: String;
begin
  if (SteamRoot <> '') and DirExists(SteamRoot) then
    Libraries.Add(RemoveBackslashUnlessRoot(SteamRoot));
  if not LoadStringsFromFile(AddBackslash(SteamRoot) + 'steamapps\libraryfolders.vdf', Lines) then
    Exit;
  for I := 0 to GetArrayLength(Lines) - 1 do
  begin
    Line := Trim(Lines[I]);
    Lower := Lowercase(Line);
    if (Pos('"path"', Lower) = 1) or ((Length(Line) > 2) and (Line[1] = '"') and (Line[2] >= '0') and (Line[2] <= '9')) then
    begin
      P := Pos('"', Copy(Line, 2, Length(Line)));
      if P = 0 then Continue;
      P := P + 1; { closing quote of the key }
      Value := Copy(Line, P + 1, Length(Line));
      P := Pos('"', Value);
      if P = 0 then Continue;
      Value := Copy(Value, P + 1, Length(Value));
      Q := Pos('"', Value);
      if Q = 0 then Continue;
      Value := Copy(Value, 1, Q - 1);
      StringChangeEx(Value, '\\', '\', True);
      if (Pos(':', Value) = 2) and (Libraries.IndexOf(RemoveBackslashUnlessRoot(Value)) < 0) then
        Libraries.Add(RemoveBackslashUnlessRoot(Value));
    end;
  end;
end;

function DetectCiv5: String;
var
  Libraries: TStringList;
  I: Integer;
  Candidate: String;
begin
  Result := '';
  Libraries := TStringList.Create;
  try
    CollectLibraries(ReadSteamPath, Libraries);
    for I := 0 to Libraries.Count - 1 do
    begin
      Candidate := AddBackslash(Libraries[I]) + 'steamapps\common\Sid Meier''s Civilization V';
      if LooksLikeCiv5(Candidate) then
      begin
        Result := Candidate;
        Break;
      end;
    end;
  finally
    Libraries.Free;
  end;
  if Result = '' then
  begin
    Candidate := ExpandConstant('{commonpf32}\Steam\steamapps\common\Sid Meier''s Civilization V');
    if LooksLikeCiv5(Candidate) then Result := Candidate;
  end;
end;

function GetDefaultCiv5Dir(Param: String): String;
begin
  if DetectedDir = '' then
    DetectedDir := DetectCiv5;
  if DetectedDir <> '' then
    Result := DetectedDir
  else
    Result := ExpandConstant('{commonpf32}\Steam\steamapps\common\Sid Meier''s Civilization V');
end;

function NextDirPage(CurPageID: Integer): Integer;
begin
  Result := LekmodPage.ID;
end;

procedure LoadManifest;
var
  I: Integer;
  Label_: String;
begin
  SetArrayLength(LekmodIds, LekmodCount);
  LekmodPage.Add('Don''t install / change LEKMOD (maps only)');
  for I := 0 to LekmodCount - 1 do
  begin
    LekmodIds[I] := LekmodId(I);
    Label_ := LekmodName(I);
    if LekmodDate(I) <> '' then Label_ := Label_ + '  (' + LekmodDate(I) + ')';
    if LekmodDefault(I) then Label_ := Label_ + '  - latest';
    LekmodPage.Add(Label_);
    if LekmodDefault(I) then LekmodPage.SelectedValueIndex := I + 1;
  end;
  if LekmodPage.SelectedValueIndex < 0 then LekmodPage.SelectedValueIndex := 1;

  SetArrayLength(LekmapIds, LekmapCount);
  for I := 0 to LekmapCount - 1 do
  begin
    LekmapIds[I] := LekmapId(I);
    Label_ := LekmapName(I);
    if LekmapDate(I) <> '' then Label_ := Label_ + '  (' + LekmapDate(I) + ')';
    if LekmapDefault(I) then Label_ := Label_ + '  - latest';
    LekmapPage.Add(Label_);
    LekmapPage.Values[I] := LekmapDefault(I);
  end;
  LekmapPage.Add('Remove Lekmap packs installed by this installer');
end;

procedure ApplyCommandLineChoices;
var
  V, Item: String;
  I, P: Integer;
begin
  V := Lowercase(ExpandConstant('{param:lekmod|}'));
  if V <> '' then
  begin
    if (V = 'none') or (V = 'skip') then
      LekmodPage.SelectedValueIndex := 0
    else
      for I := 0 to GetArrayLength(LekmodIds) - 1 do
        if Lowercase(LekmodIds[I]) = V then LekmodPage.SelectedValueIndex := I + 1;
  end;
  V := Lowercase(ExpandConstant('{param:lekmap|}'));
  if V <> '' then
  begin
    for I := 0 to LekmapCount - 1 do LekmapPage.Values[I] := False;
    LekmapPage.Values[LekmapCount] := (V = 'none');
    V := V + ',';
    repeat
      P := Pos(',', V);
      Item := Trim(Copy(V, 1, P - 1));
      Delete(V, 1, P);
      for I := 0 to LekmapCount - 1 do
        if Lowercase(LekmapIds[I]) = Item then LekmapPage.Values[I] := True;
    until V = '';
  end;
  SourcePage.Values[0] := ExpandConstant('{param:locallekmod|}');
  SourcePage.Values[1] := ExpandConstant('{param:locallekmap|}');
end;

procedure InitializeWizard;
begin
  LekmodPage := CreateInputOptionPage(wpSelectDir,
    'Choose the LEKMOD version', 'Which LEKMOD version should be installed?',
    'Pick one version. If another LEKMOD version is already installed, it is removed first ' +
    '(versions installed by hand or by the official LEKMOD installer are backed up and restored on uninstall), ' +
    'so only the chosen version is left in Assets\DLC.', True, False);
  LekmapPage := CreateInputOptionPage(LekmodPage.ID,
    'Choose Lekmap packs', 'Which Lekmap map packs should be installed?',
    'Tick any number of Lekmap versions; each goes into its own folder in Assets\Maps. ' +
    'Packs installed earlier by this installer are removed if you untick them.', False, False);
  SourcePage := CreateInputFilePage(LekmapPage.ID,
    'Download source', 'Where should the files come from?',
    'Leave these empty to download from the official LEKMOD Google Drive links. ' +
    'If you already downloaded the zips (or are offline), pick them here.');
  SourcePage.Add('Local LEKMOD zip (optional):', 'Zip files|*.zip|All files|*.*', '.zip');
  SourcePage.Add('Local Lekmap zip (optional, only when one Lekmap pack is ticked):', 'Zip files|*.zip|All files|*.*', '.zip');
  LoadManifest;
  ApplyCommandLineChoices;
end;

function SelectedLekmod: String;
begin
  if LekmodPage.SelectedValueIndex <= 0 then Result := ''
  else Result := LekmodIds[LekmodPage.SelectedValueIndex - 1];
end;

function SelectedLekmaps: String;
var
  I: Integer;
begin
  Result := '';
  for I := 0 to LekmapCount - 1 do
    if LekmapPage.Values[I] then
    begin
      if Result <> '' then Result := Result + ',';
      Result := Result + LekmapIds[I];
    end;
end;

function SelectedLekmapCount: Integer;
var
  I: Integer;
begin
  Result := 0;
  for I := 0 to LekmapCount - 1 do
    if LekmapPage.Values[I] then Result := Result + 1;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    if not LooksLikeCiv5(WizardDirValue) then
      Result := MsgBox('This folder does not look like a Civilization V installation ' +
        '(no CivilizationV.exe or Assets\DLC folder found):' + #13#10 + WizardDirValue + #13#10#13#10 +
        'Use it anyway?', mbConfirmation, MB_YESNO) = IDYES;
  end
  else if CurPageID = LekmapPage.ID then
  begin
    if (SelectedLekmod = '') and (SelectedLekmapCount = 0) and not LekmapPage.Values[LekmapCount] then
    begin
      MsgBox('Choose a LEKMOD version, or tick at least one Lekmap pack.', mbError, MB_OK);
      Result := False;
    end;
  end
  else if CurPageID = SourcePage.ID then
  begin
    if (SourcePage.Values[1] <> '') and (SelectedLekmapCount <> 1) then
    begin
      MsgBox('A local Lekmap zip can only be used when exactly one Lekmap pack is ticked.', mbError, MB_OK);
      Result := False;
    end;
  end;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
var
  S, Maps: String;
  I: Integer;
begin
  S := 'Civilization V folder:' + NewLine + Space + WizardDirValue + NewLine;
  if SelectedLekmod = '' then
    S := S + NewLine + 'LEKMOD: leave unchanged' + NewLine
  else
    S := S + NewLine + 'LEKMOD: ' + LekmodPage.CheckListBox.ItemCaption[LekmodPage.SelectedValueIndex] + NewLine;
  Maps := '';
  for I := 0 to LekmapCount - 1 do
    if LekmapPage.Values[I] then Maps := Maps + Space + LekmapPage.CheckListBox.ItemCaption[I] + NewLine;
  if LekmapPage.Values[LekmapCount] then Maps := Space + 'Remove Lekmap packs installed by this installer' + NewLine;
  if Maps = '' then Maps := Space + 'Leave unchanged' + NewLine;
  S := S + NewLine + 'Lekmap:' + NewLine + Maps;
  if SourcePage.Values[0] <> '' then S := S + NewLine + 'Local LEKMOD zip: ' + SourcePage.Values[0] + NewLine;
  if SourcePage.Values[1] <> '' then S := S + NewLine + 'Local Lekmap zip: ' + SourcePage.Values[1] + NewLine;
  Result := S;
end;

function PsQuote(const S: String): String;
var
  R: String;
begin
  R := S;
  StringChangeEx(R, '''', '''''', True);
  Result := '''' + R + '''';
end;

function PowerShellExe: String;
begin
  Result := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
end;

function RunEngine(const Args: String; var ErrMsg: String): Boolean;
var
  ResultCode: Integer;
  ResultFile, Cmd: String;
  Lines: TArrayOfString;
begin
  ResultFile := ExpandConstant('{tmp}\lekmod-result.txt');
  DeleteFile(ResultFile);
  Cmd := '-NoProfile -ExecutionPolicy Bypass -File ' +
    PsQuote(ExpandConstant('{app}\.lekmod-installer\lekmod-setup.ps1')) +
    ' -ManifestPath ' + PsQuote(ExpandConstant('{app}\.lekmod-installer\versions.json')) +
    ' -ResultFile ' + PsQuote(ResultFile) + ' ' + Args;
  Log('Running PowerShell ' + Cmd);
  if not Exec(PowerShellExe, Cmd, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    ErrMsg := 'Could not start Windows PowerShell.';
    Result := False;
    Exit;
  end;
  Result := (ResultCode = 0);
  ErrMsg := '';
  if not Result then
  begin
    if LoadStringsFromFile(ResultFile, Lines) and (GetArrayLength(Lines) > 1) then
      ErrMsg := Lines[1]
    else
      ErrMsg := 'The install script failed (exit code ' + IntToStr(ResultCode) + ').';
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Args, ErrMsg: String;
begin
  if CurStep = ssPostInstall then
  begin
    WizardForm.StatusLabel.Caption := 'Downloading and installing LEKMOD / Lekmap. This can take a few minutes...';
    Args := '-Action Install -Civ5Path ' + PsQuote(ExpandConstant('{app}'));
    if SelectedLekmod <> '' then Args := Args + ' -LekmodVersion ' + PsQuote(SelectedLekmod);
    if SelectedLekmaps <> '' then Args := Args + ' -LekmapVersions ' + PsQuote(SelectedLekmaps);
    if LekmapPage.Values[LekmapCount] then Args := Args + ' -RemoveLekmap';
    if SourcePage.Values[0] <> '' then Args := Args + ' -LocalLekmodZip ' + PsQuote(SourcePage.Values[0]);
    if SourcePage.Values[1] <> '' then Args := Args + ' -LocalLekmapZips ' + PsQuote(SourcePage.Values[1]);
    EngineFailed := not RunEngine(Args, ErrMsg);
    EngineError := ErrMsg;
    if EngineFailed and not WizardSilent then
      MsgBox('LEKMOD / Lekmap could not be installed:' + #13#10#13#10 + ErrMsg + #13#10#13#10 +
        'Details: %ProgramData%\LekmodCivSetup\install.log', mbError, MB_OK);
  end
  else if CurStep = ssDone then
  begin
    if EngineFailed then
      Log('Engine failed: ' + EngineError);
  end;
end;

function GetCustomSetupExitCode: Integer;
begin
  if EngineFailed then Result := 10 else Result := 0;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
  Cmd: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    Cmd := '-NoProfile -ExecutionPolicy Bypass -File ' +
      PsQuote(ExpandConstant('{app}\.lekmod-installer\lekmod-setup.ps1')) +
      ' -Action Uninstall -Civ5Path ' + PsQuote(ExpandConstant('{app}'));
    Exec(PowerShellExe, Cmd, '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;
