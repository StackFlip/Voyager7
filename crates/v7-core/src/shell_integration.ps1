# Original Voyager7 hook; profiles have already run before this command.
$global:V7OriginalPrompt = $function:prompt
$global:V7TitleEnabled = __TITLE__
$global:V7LastTitle = $Host.UI.RawUI.WindowTitle
$global:V7OwnTitle = $true
function global:prompt {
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
    $v7Visible
}
if ($global:V7TitleEnabled -and (Get-Module PSReadLine)) {
    $global:V7Accept = Get-PSReadLineKeyHandler -Bound | Where-Object { $_.Key -eq 'Enter' } | Select-Object -First 1
    # Preserve custom Enter handlers; only wrap PSReadLine's standard AcceptLine.
    if ($global:V7Accept.Function -eq 'AcceptLine') {
        Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
            if ($Host.UI.RawUI.WindowTitle -ne $global:V7LastTitle) { $global:V7OwnTitle = $false }
            $v7Line = $null; $v7Cursor = 0
            [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$v7Line, [ref]$v7Cursor)
            if ($global:V7OwnTitle) {
                $Host.UI.RawUI.WindowTitle = ($v7Line -replace '[\x00-\x1f\x7f]', '')
                $global:V7LastTitle = $Host.UI.RawUI.WindowTitle
            }
            [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
        }
    }
}
