# Run with build/b10/harness/ui.py, pushing common.ps1, the compiled vt-default.exe and tests/visual/wrap-reflow.txt.
param([string]$Exe,[string]$Out,[string]$Class)
. C:\v7\b10\common.ps1
$ErrorActionPreference = 'Stop'
$esc = [string][char]27
[IO.File]::WriteAllText("$Out\type.ans", "$esc[38;2;17;34;51mCMD_TYPE$esc[0m`r`n")
[IO.File]::WriteAllText("$Out\echo.cmd", "@echo off`r`necho $esc[38;2;17;34;51mCMD_ECHO$esc[0m`r`n")
[IO.File]::WriteAllText("$Out\config", "shell-integration = none`n")
[IO.File]::WriteAllText("$Out\config-off", "shell-integration = none`nv7-win7-vt = false`n")

function Capture($Name, $Shell, $Command, $Off=$false) {
    $config = "$Out\config"
    if ($Off) { $config += '-off' }
    $snapshot = "$Out\$Name"
    $app,$window = Start-Ui $Exe "$Class$Name" "--warp --diag-file $snapshot --diag-capture --shell `"$Shell`"" $config
    try {
        Start-Sleep -Milliseconds 800
        [B9Ui]::Command($window, $Command)
        Start-Sleep -Milliseconds 900
        if (![B9Ui]::PostMessage($window, 0x8002, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw "Snapshot request failed for $Name"
        }
        for ($attempt=0; $attempt -lt 50; $attempt++) {
            if (Test-Path "$snapshot.bmp") { return }
            Start-Sleep -Milliseconds 100
        }
        throw "Snapshot missing for $Name"
    } finally {
        [void][B9Ui]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
        if (!$app.WaitForExit(3000)) { Stop-Process -Id $app.Id }
    }
}

Capture cmd 'cmd.exe /d /q' "type $Out\type.ans"
Capture echo 'cmd.exe /d /q' "$Out\echo.cmd"
Capture ps2 'powershell.exe -Version 2 -NoLogo -NoProfile' 'Write-Host ([string][char]27+"[38;2;17;34;51mPS_HOST"+[char]27+"[0m")'
Capture mixed 'cmd.exe /d /q' "$base\vt-default.exe & if errorlevel 1 echo PROBE_FAILED"
Capture off 'cmd.exe /d /q' "type $Out\type.ans" $true
Capture classic 'cmd.exe /d /q' "$base\vt-default.exe classic & if errorlevel 1 echo PROBE_FAILED"
Capture classicoff 'cmd.exe /d /q' "$base\vt-default.exe classic & if errorlevel 1 echo PROBE_FAILED" $true
Capture wow64 'cmd.exe /d /q' "type $Out\type.ans & %SystemRoot%\SysWOW64\cmd.exe /d /c type $Out\type.ans"
[IO.File]::WriteAllText("$Out\plain.cmd", "@echo off`r`nchcp 65001 >nul`r`ntype $base\wrap-reflow.txt`r`n")
Capture utf8 'cmd.exe /d /q' "$Out\plain.cmd"
