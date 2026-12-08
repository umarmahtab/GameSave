param(
    [string]$AppPath,
    [string]$SetupName
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$project = Split-Path -Parent $PSScriptRoot
$release = Join-Path $project 'release'
$version = (Get-Content -Raw (Join-Path $project 'tauri.conf.json') | ConvertFrom-Json).version
$app = Get-Item -LiteralPath $(if ($AppPath) { $AppPath } else { Join-Path $project 'target\release\gamesave.exe' })
if (!$SetupName) { $SetupName = "GameSave-Setup-$version.exe" }
$stage = Join-Path $project ('target\installer-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $stage
$msi = Join-Path $stage 'GameSave.msi'
$cab = Join-Path $stage 'GameSave.cab'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$identity = Join-Path $PSScriptRoot 'InstallerIdentity.cs'
$uninstallerPath = Join-Path $stage 'Uninstall GameSave.exe'
$compilerOptions = @('/nologo', '/target:winexe', '/platform:x64', '/optimize+',
    "/win32icon:$project\icons\icon.ico", '/reference:System.Windows.Forms.dll')
& $compiler @compilerOptions "/out:$uninstallerPath" $identity "$PSScriptRoot\Uninstall.cs"
if ($LASTEXITCODE) { throw 'Could not compile the GameSave uninstaller.' }
$uninstaller = Get-Item -LiteralPath $uninstallerPath

Add-Type -Path @((Join-Path $PSScriptRoot 'MsiDatabase.cs'), $identity)
$columns = @{}
function Sql([string]$query) { [MsiDatabase]::Execute($db, $query, $null) }
function Row([string]$table, [object[]]$values) {
    $fields = ($columns[$table] | ForEach-Object { [char]96 + $_ + [char]96 }) -join ', '
    $parameters = (1..$values.Length | ForEach-Object { '?' }) -join ', '
    [MsiDatabase]::Execute($db, "INSERT INTO $table ($fields) VALUES ($parameters)", $values)
}
function Actions([string]$table, [System.Collections.IDictionary]$entries) {
    foreach ($entry in $entries.GetEnumerator()) { Row $table @($entry.Key, $null, $entry.Value) }
}

$ddf = Join-Path $stage 'payload.ddf'
@(
    '.Set Cabinet=ON'
    '.Set Compress=ON'
    '.Set CompressionType=MSZIP'
    '.Set MaxDiskSize=0'
    '.Set MaxCabinetSize=0'
    '.Set CabinetNameTemplate=GameSave.cab'
    ('.Set DiskDirectoryTemplate="{0}"' -f $stage)
    ('.Set InfFileName="{0}"' -f (Join-Path $stage 'cabinet.inf'))
    ('.Set RptFileName="{0}"' -f (Join-Path $stage 'cabinet.rpt'))
    ('"{0}" GameSaveExe' -f $app.FullName)
    ('"{0}" UninstallExe' -f $uninstaller.FullName)
) | Set-Content -LiteralPath $ddf -Encoding Default
& makecab.exe /F $ddf | Out-Null
if ($LASTEXITCODE -or !(Test-Path -LiteralPath $cab)) { throw 'Could not create the installation cabinet.' }

$db = [MsiDatabase]::Create($msi)
try {
    $summary = [MsiDatabase]::Summary($db)
    try {
        $fields = @{
            1 = 1252; 2 = 'GameSave Setup'; 3 = 'GameSave'; 4 = 'GameSave'
            7 = 'x64;1033'; 9 = ('{' + [guid]::NewGuid().ToString().ToUpperInvariant() + '}')
            14 = 200; 15 = 10; 19 = 2
        }
        foreach ($field in $fields.GetEnumerator()) {
            [MsiDatabase]::SetSummary($summary, $field.Key, $field.Value)
        }
        [MsiDatabase]::Check([MsiDatabase]::MsiSummaryInfoPersist($summary), 'Saving summary')
    } finally {
        [void][MsiDatabase]::MsiCloseHandle($summary)
    }
    $schema = @'
CREATE TABLE Property (Property CHAR(72) NOT NULL, Value CHAR(0) NOT NULL LOCALIZABLE PRIMARY KEY Property)
CREATE TABLE Directory (Directory CHAR(72) NOT NULL, Directory_Parent CHAR(72), DefaultDir CHAR(255) NOT NULL LOCALIZABLE PRIMARY KEY Directory)
CREATE TABLE Component (Component CHAR(72) NOT NULL, ComponentId CHAR(38), Directory_ CHAR(72) NOT NULL, Attributes SHORT NOT NULL, Condition CHAR(255), KeyPath CHAR(72) PRIMARY KEY Component)
CREATE TABLE Feature (Feature CHAR(38) NOT NULL, Feature_Parent CHAR(38), Title CHAR(64) LOCALIZABLE, Description CHAR(255) LOCALIZABLE, Display SHORT, Level SHORT NOT NULL, Directory_ CHAR(72), Attributes SHORT NOT NULL PRIMARY KEY Feature)
CREATE TABLE FeatureComponents (Feature_ CHAR(38) NOT NULL, Component_ CHAR(72) NOT NULL PRIMARY KEY Feature_, Component_)
CREATE TABLE File (File CHAR(72) NOT NULL, Component_ CHAR(72) NOT NULL, FileName CHAR(255) NOT NULL LOCALIZABLE, FileSize LONG NOT NULL, Version CHAR(72), Language CHAR(20), Attributes SHORT, Sequence SHORT NOT NULL PRIMARY KEY File)
CREATE TABLE Media (DiskId SHORT NOT NULL, LastSequence SHORT NOT NULL, DiskPrompt CHAR(64) LOCALIZABLE, Cabinet CHAR(255), VolumeLabel CHAR(32), Source CHAR(72) PRIMARY KEY DiskId)
CREATE TABLE Registry (Registry CHAR(72) NOT NULL, Root SHORT NOT NULL, `Key` CHAR(255) NOT NULL LOCALIZABLE, Name CHAR(255) LOCALIZABLE, Value CHAR(0) LOCALIZABLE, Component_ CHAR(72) NOT NULL PRIMARY KEY Registry)
CREATE TABLE RemoveFile (FileKey CHAR(72) NOT NULL, Component_ CHAR(72) NOT NULL, FileName CHAR(255) LOCALIZABLE, DirProperty CHAR(72) NOT NULL, InstallMode SHORT NOT NULL PRIMARY KEY FileKey)
CREATE TABLE AppSearch (Property CHAR(72) NOT NULL, Signature_ CHAR(72) NOT NULL PRIMARY KEY Property, Signature_)
CREATE TABLE Signature (Signature CHAR(72) NOT NULL, FileName CHAR(255) NOT NULL, MinVersion CHAR(20), MaxVersion CHAR(20), MinSize LONG, MaxSize LONG, MinDate LONG, MaxDate LONG, Languages CHAR(255) PRIMARY KEY Signature)
CREATE TABLE RegLocator (Signature_ CHAR(72) NOT NULL, Root SHORT NOT NULL, `Key` CHAR(255) NOT NULL, Name CHAR(255), Type SHORT PRIMARY KEY Signature_)
CREATE TABLE Shortcut (Shortcut CHAR(72) NOT NULL, Directory_ CHAR(72) NOT NULL, Name CHAR(128) NOT NULL LOCALIZABLE, Component_ CHAR(72) NOT NULL, Target CHAR(72) NOT NULL, Arguments CHAR(255), Description CHAR(255) LOCALIZABLE, Hotkey SHORT, Icon_ CHAR(72), IconIndex SHORT, ShowCmd SHORT, WkDir CHAR(72), DisplayResourceDLL CHAR(255), DisplayResourceId SHORT, DescriptionResourceDLL CHAR(255), DescriptionResourceId SHORT PRIMARY KEY Shortcut)
CREATE TABLE InstallExecuteSequence (Action CHAR(72) NOT NULL, Condition CHAR(255), Sequence SHORT PRIMARY KEY Action)
CREATE TABLE AdminExecuteSequence (Action CHAR(72) NOT NULL, Condition CHAR(255), Sequence SHORT PRIMARY KEY Action)
CREATE TABLE Icon (Name CHAR(72) NOT NULL, Data OBJECT NOT NULL PRIMARY KEY Name)
'@
    foreach ($line in ($schema -split '\r?\n')) {
        if (!$line) { continue }
        Sql $line
        if ($line -match '^CREATE TABLE (\w+) \((.+?) PRIMARY KEY') {
            $columns[$Matches[1]] = foreach ($definition in ($Matches[2] -split ', ')) {
                ($definition -split ' ')[0].Trim([char]96)
            }
        }
    }
    foreach ($entry in ([ordered]@{
        ProductName = 'GameSave'; Manufacturer = 'GameSave'; ProductVersion = $version
        ProductCode = [InstallerIdentity]::ProductCode; ProductLanguage = '1033'
        ARPNOMODIFY = '1'; ARPNOREPAIR = '1'; ARPPRODUCTICON = 'GameSave.ico'
        SecureCustomProperties = 'INSTALLDIR;ARPINSTALLLOCATION'
    }).GetEnumerator()) { Row 'Property' @($entry.Key, $entry.Value) }
    Row 'Directory' @('TARGETDIR', $null, 'SourceDir')
    Row 'Directory' @('LocalAppDataFolder', 'TARGETDIR', '.')
    Row 'Directory' @('GameSaveData', 'LocalAppDataFolder', 'GSAPPDAT|dev.umarmahtab.gamesave')
    Row 'Directory' @('ProgramsFolder', 'LocalAppDataFolder', 'Programs')
    Row 'Directory' @('INSTALLDIR', 'ProgramsFolder', 'GameSave')
    Row 'Directory' @('ProgramMenuFolder', 'TARGETDIR', '.')
    Row 'Feature' @('Main', $null, 'GameSave', $null, 1, 1, 'INSTALLDIR', 0)
    Row 'Component' @('GameSaveComponent', '{4A11A0EC-5956-444B-8C67-872DA7D56A2D}', 'INSTALLDIR', 260, $null, 'InstalledMarker')
    Row 'Component' @('UninstallComponent', '{CE6B7342-276A-4873-888F-03247496FC7F}', 'INSTALLDIR', 260, $null, 'UninstallerMarker')
    Row 'FeatureComponents' @('Main', 'GameSaveComponent')
    Row 'FeatureComponents' @('Main', 'UninstallComponent')
    Row 'File' @('GameSaveExe', 'GameSaveComponent', 'GameSave.exe', $app.Length, $null, $null, 16384, 1)
    Row 'File' @('UninstallExe', 'UninstallComponent', 'UNINSTAL.EXE|Uninstall GameSave.exe', $uninstaller.Length, $null, $null, 16384, 2)
    Row 'Media' @(1, 2, $null, '#GameSave.cab', $null, $null)
    Row 'Registry' @('InstalledMarker', 1, 'Software\GameSave\Installer', 'Installed', '#1', 'GameSaveComponent')
    Row 'Registry' @('InstalledLocation', 1, 'Software\GameSave\Installer', 'InstallLocation', '[INSTALLDIR]', 'GameSaveComponent')
    Row 'RegLocator' @('ExistingLocation', 1, 'Software\GameSave\Installer', 'InstallLocation', 18)
    Row 'AppSearch' @('INSTALLDIR', 'ExistingLocation')
    Row 'Registry' @('UninstallerMarker', 1, 'Software\GameSave\Installer', 'UninstallerInstalled', '#1', 'UninstallComponent')
    Row 'Registry' @('RemoveGameSaveRegistry', 1, 'Software\GameSave', '-', $null, 'GameSaveComponent')
    Row 'RemoveFile' @('TrackingSettings', 'GameSaveComponent', 'settings.json', 'GameSaveData', 2)
    Row 'RemoveFile' @('TrackingTempFiles', 'GameSaveComponent', 'settings.*.tmp', 'GameSaveData', 2)
    Row 'RemoveFile' @('EmptyDataFolder', 'GameSaveComponent', $null, 'GameSaveData', 2)
    Row 'Shortcut' @('GameSaveShortcut', 'ProgramMenuFolder', 'GameSave', 'GameSaveComponent', '[#GameSaveExe]', $null, 'Open GameSave', $null, $null, $null, 1, 'INSTALLDIR', $null, $null, $null, $null)
    Actions 'InstallExecuteSequence' ([ordered]@{
        AppSearch = 400; CostInitialize = 800; FileCost = 900; CostFinalize = 1000
        InstallValidate = 1400; InstallInitialize = 1500; ProcessComponents = 1600
        UnpublishFeatures = 1800; RemoveRegistryValues = 2600; RemoveShortcuts = 3200
        RemoveFiles = 3500; InstallFiles = 4000; CreateShortcuts = 4500
        WriteRegistryValues = 5000; RegisterUser = 6000; RegisterProduct = 6100
        PublishFeatures = 6300; PublishProduct = 6400; InstallFinalize = 6600
    })
    Actions 'AdminExecuteSequence' ([ordered]@{
        CostInitialize = 800; FileCost = 900; CostFinalize = 1000
        InstallValidate = 1400; InstallInitialize = 1500; InstallAdminPackage = 3900
        InstallFiles = 4000; InstallFinalize = 6600
    })

    foreach ($stream in @(
        @{ Sql = 'INSERT INTO _Streams (Name, Data) VALUES (?, ?)'; Name = 'GameSave.cab'; File = $cab }
        @{ Sql = 'INSERT INTO Icon (Name, Data) VALUES (?, ?)'; Name = 'GameSave.ico'; File = (Join-Path $project 'icons\icon.ico') }
    )) {
        [MsiDatabase]::Execute($db, $stream.Sql, @($stream.Name, [IO.FileInfo]$stream.File))
    }
    [MsiDatabase]::Check([MsiDatabase]::MsiDatabaseCommit($db), 'Committing database')
} finally {
    [void][MsiDatabase]::MsiCloseHandle($db)
}

$setup = Join-Path $release $SetupName
$arguments = @("/out:$setup",
    "/resource:$msi,GameSave.msi", "/resource:$PSScriptRoot\Terms.txt,Terms.txt",
    '/reference:System.Drawing.dll', $identity, "$PSScriptRoot\Setup.cs")
& $compiler @compilerOptions @arguments
if ($LASTEXITCODE) { throw 'Could not compile the GameSave setup window.' }
Write-Output "SETUP=$setup"
Write-Output "MSI=$msi"

