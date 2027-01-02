$ErrorActionPreference = 'Stop'
$program = $env:AM_PROGRAM
$stage = $env:AM_STAGE
$new = Join-Path $stage 'update.exe'
$old = Join-Path $stage 'previous.exe'
$parent = Get-Process -Id $env:AM_PARENT -ErrorAction SilentlyContinue
Remove-Item Env:AM_PROGRAM, Env:AM_STAGE, Env:AM_PARENT
if ($parent) { $parent.WaitForExit() }

# File.Replace can briefly remove the destination while making its backup.
# Keep the shortcut target present during both installation and rollback.
function Install-Executable($source) {
    $MOVEFILE_REPLACE_EXISTING = 1
    if (-not [UpdateFiles]::MoveFileEx($source, $program, $MOVEFILE_REPLACE_EXISTING)) {
        throw [ComponentModel.Win32Exception]::new([Runtime.InteropServices.Marshal]::GetLastWin32Error())
    }
}

$installed = $false
try {
    Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class UpdateFiles {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern bool MoveFileEx(string source, string destination, int flags);
}
'@
    [IO.File]::Copy($program, $old)
    Install-Executable $new
    $installed = $true
    $child = Start-Process -FilePath $program -PassThru
    if ($child.WaitForExit(4000)) { throw 'Update exited during startup' }
} catch {
    if ($installed) { Install-Executable $old }
    Start-Process -FilePath $program
}
Remove-Item -LiteralPath $stage -Recurse -Force
