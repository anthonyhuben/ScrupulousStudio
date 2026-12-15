; packaging/windows-installer.iss
; Inno Setup Script for Scrupulous
; Requires Inno Setup 6.3 or later (https://jrsoftware.org/isdl.php)

#if PREPROCVER < 0x06030000
#error Inno Setup 6.3 or later is required.
#endif

#define MyAppName "Scrupulous"
#ifndef MyAppVersion
#error Build with packaging/build-windows.ps1 to set the workspace version.
#endif
#define MyAppPublisher "Scrupulous Studio"
#define MyAppURL "https://github.com/anthonyhuben/ScrupulousStudio"
#define MyAppSupportURL "https://github.com/anthonyhuben/ScrupulousStudio/issues"
#define MyAppExeName "scrupulous-studio.exe"
#define MyCliExeName "scrupulous-studio-cli.exe"
#ifndef MyAppArch
#define MyAppArch "x64"
#endif
#ifndef MyAppStage
#error Build with packaging/build-windows.ps1 to stage the distribution files.
#endif
#ifndef MyAppLicense
#error Build with packaging/build-windows.ps1 to generate the combined license page.
#endif
#ifndef MyAppOutputDir
#define MyAppOutputDir "..\dist"
#endif

[Setup]
AppId={{D37E6085-A6B1-4F54-9C8F-44F4911855F2}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppSupportURL}
AppUpdatesURL={#MyAppURL}
AppComments=Screenwriting and story development for Windows.
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile="{#MyAppLicense}"
OutputDir="{#MyAppOutputDir}"
OutputBaseFilename=Scrupulous-{#MyAppVersion}-Setup-{#MyAppArch}
SetupIconFile="{#MyAppStage}\scrupulous.ico"
UninstallDisplayIcon="{app}\{#MyAppExeName}"
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
#if MyAppArch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#elif MyAppArch == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#elif MyAppArch == "x86"
ArchitecturesAllowed=x86compatible
#else
#error Unsupported installer architecture.
#endif
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "associate_scrupulous"; Description: "Associate Scrupulous documents (.scrupulous, .scrupulous-deck, .scrupulous-board, .scrupulous-subs, .scrupulous-project)"; GroupDescription: "File Associations:"
Name: "associate_fountain"; Description: "Associate .fountain files with Scrupulous"; GroupDescription: "File Associations:"; Flags: unchecked
Name: "associate_scruple"; Description: "Associate .scrupule files with Scrupulous"; GroupDescription: "File Associations:"; Flags: unchecked
Name: "associate_fdx"; Description: "Associate .fdx files with Scrupulous"; GroupDescription: "File Associations:"; Flags: unchecked

[Files]
Source: "{#MyAppStage}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#MyAppStage}\{#MyCliExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#MyAppStage}\README.md"; DestDir: "{app}"; Flags: isreadme
Source: "{#MyAppStage}\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#MyAppStage}\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#MyAppStage}\scrupulous.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#MyAppStage}\BUILD-INFO.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\scrupulous.ico"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\scrupulous.ico"; Tasks: desktopicon

[Registry]
; .scrupulous association
Root: HKA; Subkey: "Software\Classes\.scrupulous"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.Screenplay"; Flags: uninsdeletevalue; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Screenplay"; ValueType: string; ValueName: ""; ValueData: "Scrupulous Screenplay"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Screenplay\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\scrupulous.ico,0"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Screenplay\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_scrupulous

; Mode-specific .scrupulous document associations
Root: HKA; Subkey: "Software\Classes\.scrupulous-deck"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.PitchDeck"; Flags: uninsdeletevalue; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.PitchDeck"; ValueType: string; ValueName: ""; ValueData: "Scrupulous Pitch Deck"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.PitchDeck\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\scrupulous.ico,0"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.PitchDeck\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_scrupulous

Root: HKA; Subkey: "Software\Classes\.scrupulous-board"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.Storyboard"; Flags: uninsdeletevalue; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Storyboard"; ValueType: string; ValueName: ""; ValueData: "Scrupulous Storyboard"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Storyboard\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\scrupulous.ico,0"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Storyboard\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_scrupulous

Root: HKA; Subkey: "Software\Classes\.scrupulous-subs"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.Subtitles"; Flags: uninsdeletevalue; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Subtitles"; ValueType: string; ValueName: ""; ValueData: "Scrupulous Subtitle Track"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Subtitles\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\scrupulous.ico,0"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Subtitles\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_scrupulous

; .scrupulous-project association
Root: HKA; Subkey: "Software\Classes\.scrupulous-project"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.Project"; Flags: uninsdeletevalue; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Project"; ValueType: string; ValueName: ""; ValueData: "Scrupulous Project Workspace"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\scrupulous.ico,0"; Flags: uninsdeletekey; Tasks: associate_scrupulous
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_scrupulous

; .fountain association
Root: HKA; Subkey: "Software\Classes\.fountain"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.Fountain"; Flags: uninsdeletevalue; Tasks: associate_fountain
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Fountain"; ValueType: string; ValueName: ""; ValueData: "Fountain Screenplay"; Flags: uninsdeletekey; Tasks: associate_fountain
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Fountain\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_fountain

; .scrupule association
Root: HKA; Subkey: "Software\Classes\.scrupule"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.Scruple"; Flags: uninsdeletevalue; Tasks: associate_scruple
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Scruple"; ValueType: string; ValueName: ""; ValueData: "Scruple Modern Screenplay (.scrupule)"; Flags: uninsdeletekey; Tasks: associate_scruple
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.Scruple\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_scruple

; .fdx association
Root: HKA; Subkey: "Software\Classes\.fdx"; ValueType: string; ValueName: ""; ValueData: "Scrupulous-Studio.FDX"; Flags: uninsdeletevalue; Tasks: associate_fdx
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.FDX"; ValueType: string; ValueName: ""; ValueData: "FDX Screenplay Document"; Flags: uninsdeletekey; Tasks: associate_fdx
Root: HKA; Subkey: "Software\Classes\Scrupulous-Studio.FDX\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Flags: uninsdeletekey; Tasks: associate_fdx

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
