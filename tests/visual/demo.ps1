# Windows PowerShell 2.0 through PowerShell 7. ASCII source, CRLF.
param([string]$Name = '', [switch]$NoPause,
      [Parameter(ValueFromRemainingArguments=$true)][string[]]$Extra)
$ErrorActionPreference = 'Stop'
# Accept the same --no-pause spelling as cmd and Bash.
$skipPause = $NoPause.IsPresent
foreach ($arg in $Extra) {
    if ($arg -eq '--no-pause') { $skipPause = $true }
    else { throw 'Usage: demo.ps1 [name|all] [--no-pause]' }
}
if ($Name -eq '--no-pause') { $Name = ''; $skipPause = $true }
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$catalog = @(Get-Content -LiteralPath (Join-Path $root 'demos.txt'))
if ($Name -eq '') {
    foreach ($row in $catalog) {
        $fields = $row.Split('|')
        [Console]::WriteLine(('{0,-16} {1}' -f $fields[0], $fields[3]))
    }
    return
}
$oldConsoleEncoding = [Console]::OutputEncoding
$oldOutputEncoding = $OutputEncoding
$stream = [Console]::OpenStandardOutput()
$esc = [string][char]27
function Write-Raw([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $stream.Write($bytes, 0, $bytes.Length)
    $stream.Flush()
}
try {
    [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding
    $OutputEncoding = [Console]::OutputEncoding
    $found = $false
    foreach ($row in $catalog) {
        $fields = $row.Split('|')
        $demo = $fields[0]
        if (($Name -eq $demo) -or (($Name -eq 'all') -and ($fields[1] -ne 'interactive'))) {
            if ($found -and !$skipPause) { [void](Read-Host ('Press Enter for ' + $demo)) }
            switch ($demo) {
                'truecolor' { & (Join-Path $root 'truecolor.ps1') }
                'cursor' { & (Join-Path $root 'terminal-modes.ps1') -Mode cursor }
                'screen' { & (Join-Path $root 'terminal-modes.ps1') -Mode screen }
                'sync' { & (Join-Path $root 'terminal-modes.ps1') -Mode sync }
                default { Write-Raw (Join-Path $root $fields[2]) }
            }
            $found = $true
        }
    }
    if (!$found) { throw ('Unknown demo: ' + $Name) }
} finally {
    try {
        $reset = [System.Text.Encoding]::ASCII.GetBytes($esc + '[0m')
        $stream.Write($reset, 0, $reset.Length)
        $stream.Flush()
    } finally {
        [Console]::OutputEncoding = $oldConsoleEncoding
        $OutputEncoding = $oldOutputEncoding
    }
}
