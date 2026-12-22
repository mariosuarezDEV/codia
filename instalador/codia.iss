; Instalador de Codia. Se genera con herramientas\crear-instalador.ps1, que indica la versión.
; Todo va en la carpeta del usuario: no pide permisos de administrador (RF-45).
#ifndef Version
  #error Usa herramientas\crear-instalador.ps1
#endif

[Setup]
; Identifica a Codia en Windows. Si cambia, una versión nueva no reemplazaría a la anterior.
AppId={{6D0B1C0E-5F0A-4E0B-9C55-0B8B7E2C41D7}
AppName=Codia
AppVersion={#Version}
AppVerName=Codia {#Version}
AppPublisher=Codia
VersionInfoVersion={#Version}
VersionInfoDescription=Instalador de Codia
PrivilegesRequired=lowest
DefaultDirName={userpf}\Codia
DisableProgramGroupPage=yes
DisableDirPage=auto
; El mismo nombre que en crates\infraestructura\src\windows_api.rs.
AppMutex=CodiaAbierta
SetupMutex=InstaladorDeCodia
MinVersion=10.0.22000
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern dark windows11
WizardImageFile=..\crates\interfaz\recursos\logo\codia-instalador.png
SetupIconFile=..\crates\interfaz\recursos\logo\codia.ico
WizardSmallImageFile=..\crates\interfaz\recursos\logo\codia-128.png
UninstallDisplayIcon={app}\codia.exe
UninstallDisplayName=Codia
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\instalador
OutputBaseFilename=Codia-{#Version}-instalador

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "Crear un acceso directo en el escritorio"; Flags: unchecked
Name: "explorador"; Description: "Agregar «Abrir con Codia» al menú de las carpetas en el Explorador"

[Files]
Source: "..\target\entrega\codia.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\instalador\licencias.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Codia"; Filename: "{app}\codia.exe"
Name: "{userdesktop}\Codia"; Filename: "{app}\codia.exe"; Tasks: escritorio

[Registry]
; Con dos tarjetas gráficas, la integrada. Se respeta lo que el usuario ya hubiera elegido (RNF-07).
Root: HKCU; Subkey: "Software\Microsoft\DirectX\UserGpuPreferences"; ValueType: string; ValueName: "{app}\codia.exe"; ValueData: "GpuPreference=1;"; Flags: createvalueifdoesntexist uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Codia"; ValueType: string; ValueData: "Abrir con Codia"; Flags: uninsdeletekey; Tasks: explorador
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Codia"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\codia.exe"""; Tasks: explorador
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Codia\command"; ValueType: string; ValueData: """{app}\codia.exe"" ""%V"""; Tasks: explorador
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\Codia"; ValueType: string; ValueData: "Abrir con Codia"; Flags: uninsdeletekey; Tasks: explorador
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\Codia"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\codia.exe"""; Tasks: explorador
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\Codia\command"; ValueType: string; ValueData: """{app}\codia.exe"" ""%V"""; Tasks: explorador

[Run]
Filename: "{app}\codia.exe"; Description: "Abrir Codia"; Flags: nowait postinstall skipifsilent

[Code]
// Los proyectos no se tocan nunca. Las preferencias, solo si el usuario lo pide.
procedure CurUninstallStepChanged(Paso: TUninstallStep);
begin
  if Paso <> usPostUninstall then
    exit;
  if SuppressibleMsgBox('¿Borrar también tus preferencias de Codia?' + #13#10#13#10 +
    'Son los ajustes, la lista de recientes, las plantillas propias y las copias de lo que no guardaste. ' +
    'Tus proyectos no se tocan en ningún caso.',
    mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
  begin
    DelTree(ExpandConstant('{userappdata}\Codia'), True, True, True);
    DelTree(ExpandConstant('{localappdata}\Codia'), True, True, True);
  end;
end;
