; Instalador de Windows (Inno Setup 6): iscc /DVersion=0.1.0 /DBinario=ruta\solapa.exe windows.iss
#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Binario
  #define Binario "..\..\target\release\solapa.exe"
#endif
[Setup]
AppId={{6B0C7A52-3B1E-4C0B-9B53-5C2D5B7E50A1}
AppName=Solapa
AppVersion={#Version}
AppPublisher=Solapa
DefaultDirName={autopf}\Solapa
DisableProgramGroupPage=yes
DisableDirPage=auto
; Se instala solo para quien la ejecuta: no pide permisos de administrador.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\..\dist
OutputBaseFilename=Solapa-{#Version}-Setup
SetupIconFile=..\..\assets\icono\solapa.ico
UninstallDisplayIcon={app}\Solapa.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
[Tasks]
Name: "escritorio"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
[Files]
Source: "{#Binario}"; DestDir: "{app}"; DestName: "Solapa.exe"; Flags: ignoreversion
[Icons]
Name: "{autoprograms}\Solapa"; Filename: "{app}\Solapa.exe"; AppUserModelID: "app.solapa.Solapa"
Name: "{autodesktop}\Solapa"; Filename: "{app}\Solapa.exe"; Tasks: escritorio
[Run]
Filename: "{app}\Solapa.exe"; Description: "{cm:LaunchProgram,Solapa}"; Flags: nowait postinstall skipifsilent
