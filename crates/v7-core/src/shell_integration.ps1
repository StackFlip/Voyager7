# Original Voyager7 hook; profiles have already run before this command.
$global:V7OriginalPrompt = $function:prompt
$global:V7TitleEnabled = __TITLE__
$global:V7LastTitle = $Host.UI.RawUI.WindowTitle
$global:V7OwnTitle = $true
$global:V7LastExit = $global:LASTEXITCODE
# Write-Error -ErrorAction Ignore (PowerShell 3+) sets $? without touching $Error.
# Ghostty's ssh-env/ssh-terminfo: ssh runs voyager7 +ssh (empty when off).
# __SSH__
$global:V7Quiet = if ($PSVersionTable.PSVersion.Major -ge 3) { 'Ignore' } else { 'SilentlyContinue' }
function global:prompt {
    $v7Ok = $?
    # OSC 133: D ends the last command with its exit code (the native
    # program's if it set a new one, else 1 for a failure), A starts the
    # prompt. A fresh-lines, so a prompt that follows output without a line
    # break starts with P instead; redraw=0: PowerShell never redraws it.
    $v7Code = 0
    if (-not $v7Ok) {
        $v7Code = 1
        if ($global:LASTEXITCODE -is [int] -and $global:LASTEXITCODE -ne 0 -and $global:LASTEXITCODE -ne $global:V7LastExit) {
            $v7Code = $global:LASTEXITCODE
        }
    }
    $global:V7LastExit = $global:LASTEXITCODE
    $v7Start = if ($Host.UI.RawUI.CursorPosition.X -eq 0) { 'A;redraw=0' } else { 'P;k=i' }
    [Console]::Write([char]27 + ']133;D;' + $v7Code + [char]27 + '\' + [char]27 + ']133;' + $v7Start + [char]27 + '\')
    # The original prompt sees the last command's $?.
    if (-not $v7Ok) { Write-Error '' -ErrorAction $global:V7Quiet }
    $v7Visible = & $global:V7OriginalPrompt
    $v7CurrentTitle = $Host.UI.RawUI.WindowTitle
    if ($v7CurrentTitle -ne $global:V7LastTitle) { $global:V7OwnTitle = $false }
    if ($PWD.Provider.Name -eq 'FileSystem') {
        $v7Uri = [Uri]$PWD.ProviderPath
        $v7Path = '/' + $v7Uri.AbsolutePath.TrimStart('/')
        if ($PWD.ProviderPath.StartsWith('\\')) {
            $v7Path = '/' + (($PWD.ProviderPath -split '\\' | ForEach-Object { [Uri]::EscapeDataString($_) }) -join '/')
        }
        [Console]::Write(([char]27 + ']7;file://' + $env:COMPUTERNAME + $v7Path + [char]7))
        if ($global:V7TitleEnabled -and $global:V7OwnTitle) {
            $Host.UI.RawUI.WindowTitle = ($PWD.ProviderPath -replace '[\x00-\x1f\x7f]', '')
            $global:V7LastTitle = $Host.UI.RawUI.WindowTitle
        }
    }
    # PowerShell shows "PS>" for an empty prompt; B marks where input starts.
    $v7Text = "$v7Visible"
    if (-not $v7Text) { $v7Text = 'PS>' }
    $v7Text + [char]27 + ']133;B' + [char]27 + '\'
}
if (Get-Module PSReadLine) {
    $global:V7Accept = Get-PSReadLineKeyHandler -Bound | Where-Object { $_.Key -eq 'Enter' } | Select-Object -First 1
    # Preserve custom Enter handlers; only wrap PSReadLine's standard AcceptLine.
    if ($global:V7Accept.Function -eq 'AcceptLine') {
        Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
            $v7Line = $null; $v7Cursor = 0
            [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$v7Line, [ref]$v7Cursor)
            if ($global:V7TitleEnabled) {
                if ($Host.UI.RawUI.WindowTitle -ne $global:V7LastTitle) { $global:V7OwnTitle = $false }
                if ($global:V7OwnTitle) {
                    $Host.UI.RawUI.WindowTitle = ($v7Line -replace '[\x00-\x1f\x7f]', '')
                    $global:V7LastTitle = $Host.UI.RawUI.WindowTitle
                }
            }
            # OSC 133;C: the command line runs.
            [Console]::Write([char]27 + ']133;C' + [char]27 + '\')
            [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
        }
    }
}
