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

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; Flags: unchecked

[Dirs]
Name: "{app}\data\logs"; Flags: uninsneveruninstall

[Files]
Source: "{#Payload}\NexPad.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userdesktop}\NexPad — {#ChannelLabel}"; Filename: "{app}\NexPad.exe"; WorkingDir: "{app}"; Tasks: desktopicon
