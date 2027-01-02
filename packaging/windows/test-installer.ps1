# Installs the program with the installer given, checks what it left, and removes it.
# With `-Old`, an installer up to 0.3.2, also checks that its copy is taken over.
# Meant for the machines of GitHub: it changes the programs of the computer.
param([Parameter(Mandatory)][string]$Setup, [string]$Old)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'only for GitHub Actions' }

function Assert($ok, $what) { if (-not $ok) { throw "failed: $what" } else { "ok: $what" } }
function Invoke-Waiting($file, $arguments) {
    $process = Start-Process -FilePath $file -ArgumentList $arguments -PassThru -Wait
    Assert ($process.ExitCode -eq 0) "$(Split-Path $file -Leaf) $arguments ends with 0"
}

$Setup = (Resolve-Path $Setup).Path
$name = 'Apple Music Rust'
$folder = "$env:ProgramFiles\$name"
$own = "$env:LOCALAPPDATA\Programs\$name"
$menu = [Environment]::GetFolderPath('CommonPrograms') + "\$name.lnk"
$ownMenu = [Environment]::GetFolderPath('Programs') + "\$name.lnk"
$desktop = [Environment]::GetFolderPath('CommonDesktopDirectory') + "\$name.lnk"
$ownDesktop = [Environment]::GetFolderPath('Desktop') + "\$name.lnk"
$key = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C0E5B0B-3F0A-4B55-9E1C-5B8A2F6D41A7}_is1'
$entry = "HKLM:\$key"
$ownEntry = "HKCU:\$key"
$class = 'HKCU:\Software\Classes\AppleMusicRust.Link'
$links = 'HKCU:\Software\AppleMusicRust\Capabilities'
$apps = 'HKCU:\Software\RegisteredApplications'
$silent = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'

# What `register` in link_handler.rs writes.
function Register-Links($path) {
    New-Item "$class\shell\open\command" -Force | Out-Null
    Set-Item "$class\shell\open\command" "`"$path`" --open `"%1`""
    New-Item "$links\URLAssociations" -Force | Out-Null
    if (-not (Test-Path $apps)) { New-Item $apps -Force | Out-Null }
    Set-ItemProperty $apps $name 'Software\AppleMusicRust\Capabilities'
}
function Get-Target($shortcut) { (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath }
function Assert-Installed($where) {
    Assert (Test-Path "$where\apple-music-rust.exe") "the program is in $where"
    Assert ((Get-Target $menu) -eq "$where\apple-music-rust.exe") 'the Start menu opens it'
    Assert ((Get-ItemProperty $entry).InstallLocation.TrimEnd('\') -eq $where) 'the folder in Installed apps'
}
function Uninstall($where) {
    $command = (Get-ItemProperty $entry).UninstallString.Trim('"')
    Assert ((Split-Path $command) -eq $where) 'the uninstaller is beside the program'
    Invoke-Waiting $command $silent
    # The uninstaller goes on for a moment in a copy of itself.
    foreach ($i in 1..60) { if (-not (Test-Path $entry)) { break }; Start-Sleep -Milliseconds 500 }
    Assert (-not (Test-Path $entry)) 'no entry in Installed apps'
    Assert (-not (Test-Path "$where\apple-music-rust.exe")) 'no program'
    Assert (-not (Test-Path $menu)) 'no shortcut'
}

'--- a new installation'
Invoke-Waiting $Setup $silent
Assert-Installed $folder
$shown = Get-ItemProperty $entry
Assert ($shown.DisplayName -eq $name) 'the name in Installed apps'
Assert ((Get-Content Cargo.toml -Raw).Contains("`nversion = `"$($shown.DisplayVersion)`"")) "the version $($shown.DisplayVersion)"
Assert (-not (Test-Path $ownEntry)) 'nothing for this user only'
Invoke-Waiting "$folder\apple-music-rust.exe" '--version'

# Links that open in another copy are left alone.
Register-Links 'C:\elsewhere\apple-music-rust.exe'
Set-Content "$folder\apple-music-rust.exe.old" 'old'
Set-Content "$folder\mine.txt" 'not of the program'
Uninstall $folder
Assert (-not (Test-Path "$folder\apple-music-rust.exe.old")) 'nothing left by updates'
Assert (Test-Path "$folder\mine.txt") 'files of the user stay'
Assert (Test-Path $class) 'links of another copy stay'
Remove-Item $folder -Recurse

'--- another folder, remembered, then changed'
$chosen = 'C:\Music apps\Rust'
Invoke-Waiting $Setup "$silent /DIR=`"$chosen`""
Assert-Installed $chosen
Invoke-Waiting $Setup $silent
Assert-Installed $chosen
Assert (-not (Test-Path $folder)) 'no second copy'
Invoke-Waiting $Setup "$silent /DIR=`"$folder`""
Assert-Installed $folder
Assert (-not (Test-Path $chosen)) 'the folder before is gone'

'--- an update from inside the app'
$open = New-Object System.Threading.Mutex($false, 'AppleMusicRust.Running')
$written = (Get-Item "$folder\unins000.dat").LastWriteTimeUtc
$update = Start-Process $Setup "$silent /UPDATE=1" -PassThru
$seen = $null
foreach ($i in 1..120) {
    if ([System.Threading.Mutex]::TryOpenExisting('AppleMusicRust.Setup', [ref]$seen)) { break }
    Start-Sleep -Milliseconds 250
}
Assert ($null -ne $seen) 'the installer says that it waits'
$seen.Dispose()
Start-Sleep 3
Assert (-not $update.HasExited) 'it waits while the app is open'
Assert ((Get-Item "$folder\unins000.dat").LastWriteTimeUtc -eq $written) 'nothing is changed before'
$open.Dispose()
Assert ($update.WaitForExit(120000)) 'it goes on once the app is closed'
Assert-Installed $folder
Get-Process apple-music-rust -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2

Register-Links "$folder\apple-music-rust.exe"
Uninstall $folder
Assert (-not (Test-Path $class)) 'no class of links'
Assert (-not (Test-Path 'HKCU:\Software\AppleMusicRust')) 'no capabilities of links'
Assert ($null -eq (Get-Item $apps).GetValue($name)) 'not among the apps Windows offers'

if (-not $Old) { return }
$Old = (Resolve-Path $Old).Path

'--- over a copy of one user'
Invoke-Waiting $Old "$silent /CURRENTUSER /TASKS=desktopicon"
Assert ((Test-Path $ownEntry) -and (Test-Path $ownMenu) -and (Test-Path $ownDesktop)) 'the old copy is there'
Set-Content "$own\mine.txt" 'not of the program'
Invoke-Waiting $Setup $silent
Assert-Installed $own
Assert (-not (Test-Path $ownEntry)) 'one entry in Installed apps'
Assert (-not (Test-Path $ownMenu)) 'one shortcut in the Start menu'
Assert ((Test-Path $desktop) -and -not (Test-Path $ownDesktop)) 'one shortcut on the desktop'
Assert (@(Get-ChildItem "$own\unins*.exe").Count -eq 1) 'one uninstaller'
Assert (Test-Path "$own\mine.txt") 'files of the user stay'
Uninstall $own
Assert (-not (Test-Path $desktop)) 'no shortcut on the desktop'
Remove-Item $own -Recurse

'--- over a copy of one user, in another folder'
Invoke-Waiting $Old "$silent /CURRENTUSER"
Invoke-Waiting $Setup "$silent /DIR=`"$folder`""
Assert-Installed $folder
Assert (-not (Test-Path $ownEntry)) 'one entry in Installed apps'
Assert (-not (Test-Path $ownMenu)) 'one shortcut in the Start menu'
Assert (-not (Test-Path $own)) 'the old folder is gone'
Uninstall $folder
