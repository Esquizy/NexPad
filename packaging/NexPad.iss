#define WorkerHash GetSHA256OfFile(Payload + "\NexPad.exe")

[Setup]
AppId={#Identity}
AppName=NexPad — {#ChannelLabel}
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\{#Identity}
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=NexPad_Setup
#if VER >= EncodeVer(6,6,0)
WizardStyle=modern dark
#else
WizardStyle=modern
#endif
DisableWelcomePage=no
WizardImageFile={#WizardAssets}\welcome.bmp
InfoBeforeFile=Setup-Info.ru.txt
CloseApplications=no
; Earlier Setup versions recorded paths for unconditional deletion.
UninstallLogMode=overwrite

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; Flags: unchecked

[Dirs]
Name: "{app}\data\logs"; Flags: uninsneveruninstall

[Files]
Source: "{#WizardAssets}\info.bmp"; Flags: dontcopy
Source: "{#WizardAssets}\directory.bmp"; Flags: dontcopy
Source: "{#WizardAssets}\tasks.bmp"; Flags: dontcopy
Source: "{#WizardAssets}\ready.bmp"; Flags: dontcopy
Source: "{#WizardAssets}\finished.bmp"; Flags: dontcopy
Source: "{#Payload}\NexPad.exe"; DestDir: "{app}"; Flags: ignoreversion uninsneveruninstall
Source: "{#Payload}\NexPad.exe"; DestDir: "{app}"; DestName: "NexPad.maintenance"; Flags: ignoreversion uninsneveruninstall

[Code]
var
  WorkerPath, PlanPath: String;

procedure CurPageChanged(CurPageID: Integer);
var
  ImageName, Caption, ImagePath: String;
begin
  if WizardSilent then Exit;
  case CurPageID of
    wpInfoBefore: begin ImageName := 'info'; Caption := 'Информация · Лина, дизайнер'; end;
    wpSelectDir: begin ImageName := 'directory'; Caption := 'Папка · Рэй, разработчик'; end;
    wpSelectTasks: begin ImageName := 'tasks'; Caption := 'Опции · Нора, документация'; end;
    wpReady: begin ImageName := 'ready'; Caption := 'Проверка · Вега, релиз-менеджер'; end;
    wpFinished: ImageName := 'finished';
  else
    Exit;
  end;
  ImageName := ImageName + '.bmp';
  ImagePath := ExpandConstant('{tmp}\' + ImageName);
  try
    if not FileExists(ImagePath) then ExtractTemporaryFile(ImageName);
    if CurPageID = wpFinished then
      WizardForm.WizardBitmapImage2.Bitmap.LoadFromFile(ImagePath)
    else
    begin
      WizardForm.WizardSmallBitmapImage.Bitmap.LoadFromFile(ImagePath);
      WizardForm.PageNameLabel.Caption := Caption;
    end;
  except
    Log('Could not load optional NexPad wizard portrait');
  end;
end;

function IsWorker(const Path: String): Boolean;
begin
  Result := False;
  try
    if FileExists(Path) then
      Result := CompareText(GetSHA256OfFile(Path), '{#WorkerHash}') = 0;
  except
    Log('Could not verify NexPad maintenance payload');
  end;
end;

function RunWorker(const Args: String): Integer;
var
  ExitCode: Integer;
begin
  Result := 2;
  if not IsWorker(WorkerPath) then Exit;
  if Exec(WorkerPath, Args, ExpandConstant('{tmp}'), SW_HIDE,
      ewWaitUntilTerminated, ExitCode) then
    Result := ExitCode;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := 'Закройте NexPad или выберите другую локальную папку установки. ' +
    'Существующие файлы с неподтверждённым владельцем будут сохранены.';
  WorkerPath := ExpandConstant('{tmp}\NexPad.exe');
  try
    if not FileExists(WorkerPath) then ExtractTemporaryFile('NexPad.exe');
    if RunWorker('--setup-check ' + AddQuotes(WizardDirValue)) = 0 then
      Result := '';
  except
    Log('Could not prepare NexPad setup');
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Args: String;
begin
  if CurStep <> ssPostInstall then Exit;
  Args := '--setup-register ' + AddQuotes(ExpandConstant('{app}')) + ' {#WorkerHash}';
  if WizardIsTaskSelected('desktopicon') then Args := Args + ' --shortcut';
  if not IsWorker(ExpandConstant('{app}\NexPad.exe')) or
      not IsWorker(ExpandConstant('{app}\NexPad.maintenance')) or
      (RunWorker(Args) <> 0) then
    RaiseException('Не удалось зарегистрировать файлы установки NexPad.');
end;

function ConfirmFullCleanup(const ListPath: String): Boolean;
var
  Preview: TSetupForm;
  Paths: TNewMemo;
  ApplyButton, CancelButton: TNewButton;
begin
#if VER >= EncodeVer(6,6,0)
  Preview := CreateCustomForm(570, 360, True, True);
#else
  Preview := CreateCustomForm;
  Preview.ClientWidth := ScaleX(570);
  Preview.ClientHeight := ScaleY(360);
#endif
  try
    Preview.Caption := 'Полная очистка NexPad и пользовательских данных';
    Preview.Position := poScreenCenter;
    Paths := TNewMemo.Create(Preview);
    Paths.Parent := Preview;
    Paths.SetBounds(ScaleX(12), ScaleY(12),
      Preview.ClientWidth - ScaleX(24), Preview.ClientHeight - ScaleY(60));
    Paths.ReadOnly := True;
    Paths.ScrollBars := ssBoth;
    Paths.WordWrap := False;
    Paths.Lines.LoadFromFile(ListPath);
    ApplyButton := TNewButton.Create(Preview);
    ApplyButton.Parent := Preview;
    ApplyButton.SetBounds(Preview.ClientWidth - ScaleX(273),
      Preview.ClientHeight - ScaleY(35), ScaleX(175), ScaleY(25));
    ApplyButton.Caption := 'Удалить перечисленное';
    ApplyButton.ModalResult := mrOk;
    CancelButton := TNewButton.Create(Preview);
    CancelButton.Parent := Preview;
    CancelButton.SetBounds(Preview.ClientWidth - ScaleX(90),
      Preview.ClientHeight - ScaleY(35), ScaleX(78), ScaleY(25));
    CancelButton.Caption := 'Отмена';
    CancelButton.ModalResult := mrCancel;
    CancelButton.Cancel := True;
    CancelButton.Default := True;
    Preview.ActiveControl := CancelButton;
    Result := Preview.ShowModal = mrOk;
  finally
    Preview.Free;
  end;
end;

function InitializeUninstall: Boolean;
var
  Root, Mode, ListPath: String;
begin
  Result := False;
  Root := AddQuotes(ExpandConstant('{app}'));
  WorkerPath := ExpandConstant('{tmp}\NexPad-maintenance.exe');
  PlanPath := ExpandConstant('{tmp}\NexPad-cleanup.json');
  ListPath := ExpandConstant('{tmp}\NexPad-cleanup.txt');
  if not CopyFile(ExpandConstant('{app}\NexPad.maintenance'), WorkerPath, True) or
      not IsWorker(WorkerPath) then
  begin
    SuppressibleMsgBox('Не удалось проверить модуль удаления NexPad. Файлы сохранены.',
      mbError, MB_OK, IDOK);
    Exit;
  end;
  Mode := 'standard';
  if not UninstallSilent then
    if SuppressibleMsgBox(
        'Обычное удаление сохранит профили, настройки и журналы.' + #13#10 +
        'Показать список файлов для полной очистки этих данных?',
        mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      Mode := 'full';
  if RunWorker('--setup-preview ' + Root + ' ' + Mode + ' ' +
      AddQuotes(PlanPath) + ' ' + AddQuotes(ListPath)) <> 0 then
  begin
    SuppressibleMsgBox('Не удалось проверить список файлов. Закройте NexPad и повторите удаление.',
      mbError, MB_OK, IDOK);
    Exit;
  end;
  if Mode = 'full' then
    Result := ConfirmFullCleanup(ListPath)
  else
    Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if CurUninstallStep <> usUninstall then Exit;
  Code := RunWorker('--setup-remove ' + AddQuotes(ExpandConstant('{app}')) + ' ' + AddQuotes(PlanPath));
  if Code <> 0 then
  begin
    SuppressibleMsgBox('Удаление не завершено. Изменённые, занятые или неподтверждённые файлы сохранены.',
      mbError, MB_OK, IDOK);
    Abort;
  end;
end;
