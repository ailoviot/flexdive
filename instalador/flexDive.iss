; El instalador de flexDive: un solo archivo y sin permisos de administrador. El completo no necesita internet; el ligero
; (/DLigero) va sin los oídos y flexDive baja el de tu idioma al abrirse por primera vez.
; Se arma con instalador/armar.py. Aquí va, uno por uno, TODO lo que entra: nada de comodines sobre datos\, donde
; viven la configuración, el registro, las recetas y las voces aprendidas de quien lo usa.
#define Programa "..\target\release"
#define Voz "..\..\modelos-voz"
#define Ligeros "..\..\descargas\oidos-ligeros"

[Setup]
AppId={{6B0B0E0C-6C1B-4E57-9B0E-5B8C1D0A7C11}
AppName=flexDive
AppVersion={#Version}
AppPublisher=flexDive
AppPublisherURL=https://github.com/ailoviot/flexdive
LicenseFile=CONDICIONES.txt
DefaultDirName={localappdata}\Programs\flexDive
DisableProgramGroupPage=yes
DisableDirPage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=salida
#ifdef Ligero
OutputBaseFilename=flexDive-Ligero
#else
OutputBaseFilename=flexDive-Instalador
#endif
SetupIconFile=..\crates\app\assets\flexdive.ico
UninstallDisplayIcon={app}\flexdive.exe
Compression=lzma2/ultra64
LZMAUseSeparateProcess=yes
LZMANumBlockThreads=4
SolidCompression=yes
WizardStyle=modern dynamic
; Al actualizar, cierra solo la copia que está en esa carpeta.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"
Name: "bg"; MessagesFile: "compiler:Languages\Bulgarian.isl"
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"
Name: "da"; MessagesFile: "compiler:Languages\Danish.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "fi"; MessagesFile: "compiler:Languages\Finnish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "hu"; MessagesFile: "compiler:Languages\Hungarian.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
Name: "lt"; MessagesFile: "compiler:Languages\Lithuanian.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "sk"; MessagesFile: "compiler:Languages\Slovak.isl"
Name: "sl"; MessagesFile: "compiler:Languages\Slovenian.isl"
Name: "sv"; MessagesFile: "compiler:Languages\Swedish.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[CustomMessages]
SinAvx=flexDive needs a processor with AVX and F16C (most since 2012). This PC doesn't have them.
es.SinAvx=flexDive necesita un procesador con AVX y F16C (casi todos desde 2012). Este PC no los tiene.
BorrarDatos=Also delete your settings, learned tasks, known voices and activity log?
es.BorrarDatos=¿Borrar también tu configuración, lo aprendido, las voces conocidas y el registro?

[Tasks]
Name: "escritorio"; Description: "{cm:CreateDesktopIcon}"

; Se llamaba ControDesk: al actualizar no quedan el programa ni los accesos de antes.
[InstallDelete]
Type: files; Name: "{app}\controdesk.exe"
Type: files; Name: "{autoprograms}\ControDesk.lnk"
Type: files; Name: "{autodesktop}\ControDesk.lnk"

[Files]
Source: "{#Programa}\flexdive.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Programa}\manos.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Programa}\ligero.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\oido\portatil\Release\oido.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\boca\compilado\Release\boca.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\escucha\compilado\Release\escucha.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\escucha\compilado\Release\sherpa-onnx-c-api.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\escucha\compilado\Release\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\escucha\compilado\Release\onnxruntime_providers_shared.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENCIAS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "CONDICIONES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "licencias\BIBLIOTECAS-RUST.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\FLEXDIVE-AGPL-3.0.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\ONNXRUNTIME-TERCEROS.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\ONNXRUNTIME.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\SHERPA-ONNX.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\SLINT-GPL-3.0.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\SUPERTONIC-3.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\WHISPER-Y-SILERO.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "{#Voz}\ggml-silero-v5.1.2.bin"; DestDir: "{app}\datos\voz"; Flags: ignoreversion
Source: "{#Huella}"; DestDir: "{app}\datos\voz"; DestName: "huella.onnx"; Flags: ignoreversion
#ifndef Ligero
Source: "{#Voz}\parakeet\encoder.int8.onnx"; DestDir: "{app}\datos\voz\parakeet"; Flags: ignoreversion
Source: "{#Voz}\parakeet\decoder.int8.onnx"; DestDir: "{app}\datos\voz\parakeet"; Flags: ignoreversion
Source: "{#Voz}\parakeet\joiner.int8.onnx"; DestDir: "{app}\datos\voz\parakeet"; Flags: ignoreversion
Source: "{#Voz}\parakeet\tokens.txt"; DestDir: "{app}\datos\voz\parakeet"; Flags: ignoreversion
Source: "{#Voz}\parakeet\README.md"; DestDir: "{app}\datos\voz\parakeet"; Flags: ignoreversion
Source: "{#Ligeros}\ar.tzf.gz"; DestDir: "{app}\datos\voz\ligero"; Flags: ignoreversion
Source: "{#Ligeros}\hi-mr-ur.tzf.gz"; DestDir: "{app}\datos\voz\ligero"; Flags: ignoreversion
Source: "{#Ligeros}\ja.tzf.gz"; DestDir: "{app}\datos\voz\ligero"; Flags: ignoreversion
Source: "{#Ligeros}\ko.tzf.gz"; DestDir: "{app}\datos\voz\ligero"; Flags: ignoreversion
Source: "{#Ligeros}\zh.tzf.gz"; DestDir: "{app}\datos\voz\ligero"; Flags: ignoreversion
#endif
Source: "{#Voz}\natural\duration_predictor.int8.onnx"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\text_encoder.int8.onnx"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\vector_estimator.int8.onnx"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\vocoder.int8.onnx"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\tts.json"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\unicode_indexer.bin"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\voice.bin"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion
Source: "{#Voz}\natural\LICENSE"; DestDir: "{app}\datos\voz\natural"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\flexDive"; Filename: "{app}\flexdive.exe"
Name: "{autodesktop}\flexDive"; Filename: "{app}\flexdive.exe"; Tasks: escritorio

; El que creó install.ps1 encima de esta instalación.
[UninstallDelete]
Type: files; Name: "{autodesktop}\flexDive.lnk"

[Run]
Filename: "{app}\flexdive.exe"; Description: "{cm:LaunchProgram,flexDive}"; Flags: nowait postinstall skipifsilent

[Code]
function IsProcessorFeaturePresent(Feature: DWORD): BOOL;
external 'IsProcessorFeaturePresent@kernel32.dll stdcall';

{ Los que tienen AVX pero no F16C: Intel de 2011 (modelos 42 y 45) y los primeros AMD FX. }
function SinF16C(): Boolean;
var
  C: String;
begin
  Result := RegQueryStringValue(HKLM, 'HARDWARE\DESCRIPTION\System\CentralProcessor\0', 'Identifier', C) and
    ((Pos('Intel64 Family 6 Model 42 ', C) = 1) or (Pos('Intel64 Family 6 Model 45 ', C) = 1) or
     (Pos('AMD64 Family 21 Model 0 ', C) = 1) or (Pos('AMD64 Family 21 Model 1 ', C) = 1));
end;

function InitializeSetup(): Boolean;
begin
  Result := IsProcessorFeaturePresent(39) and not SinF16C();
  if not Result then
    SuppressibleMsgBox(CustomMessage('SinAvx'), mbError, MB_OK, IDOK);
end;

{ Los datos de quien lo usa solo se borran si dice que sí (en silencio, se conservan). }
procedure CurUninstallStepChanged(Paso: TUninstallStep);
begin
  { Los oídos bajados son del programa, no de la persona. }
  if Paso = usPostUninstall then
    DelTree(ExpandConstant('{app}\datos\voz'), True, True, True);
  if (Paso = usPostUninstall) and DirExists(ExpandConstant('{app}\datos')) then
    if SuppressibleMsgBox(CustomMessage('BorrarDatos'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
    begin
      DelTree(ExpandConstant('{app}\datos'), True, True, True);
      RemoveDir(ExpandConstant('{app}'));
    end;
end;
