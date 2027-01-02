$ErrorActionPreference = 'Stop'
$program = $env:AM_PROGRAM
$stage = $env:AM_STAGE
$new = Join-Path $stage 'update.exe'
$old = Join-Path $stage 'previous.exe'
$parent = Get-Process -Id $env:AM_PARENT -ErrorAction SilentlyContinue
Remove-Item Env:AM_PROGRAM, Env:AM_STAGE, Env:AM_PARENT
if ($parent) { $parent.WaitForExit() }

try {
    # Replace in one operation so the pinned shortcut never loses its target.
    [IO.File]::Replace($new, $program, $old)
    $child = Start-Process -FilePath $program -PassThru
    if ($child.WaitForExit(4000)) { throw 'Update exited during startup' }
} catch {
    if (Test-Path -LiteralPath $old) {
        if (Test-Path -LiteralPath $program) {
            [IO.File]::Replace($old, $program, $new)
        } else {
            [IO.File]::Move($old, $program)
        }
    }
    Start-Process -FilePath $program
}
Remove-Item -LiteralPath $stage -Recurse -Force
