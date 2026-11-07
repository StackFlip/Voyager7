$ErrorActionPreference = 'Stop'
$base = 'C:\v7\package'
$target = "$env:LOCALAPPDATA\Programs\Voyager7-package-test"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7'
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Voyager7.lnk"
$report = "$base\report.txt"
function Check($condition, $label) { if (!$condition) { throw "FAIL $label" }; Add-Content $report "PASS $label" }
function Setup($arguments) { $p = Start-Process "$base\Setup.exe" -ArgumentList $arguments -Wait -PassThru; Check ($p.ExitCode -eq 0) "setup $arguments exit $($p.ExitCode)" }
$modern = [int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuildNumber -ge 17763
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class PackageWindows {
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@
$stale = [PackageWindows]::FindWindow($null, 'Setup.exe - System Error')
if ($stale -ne [IntPtr]::Zero) { $null = [PackageWindows]::PostMessage($stale, 16, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep -Seconds 1 }
$createdConfig = $false
$config = "$env:APPDATA\Voyager7\config"
function Close-OwnedGui {
 $owned = @(Get-Process voyager7 -ErrorAction SilentlyContinue | Where-Object { try { $_.MainModule.FileName -eq "$target\voyager7.exe" } catch { $false } })
 foreach ($window in $owned) { $null = $window.CloseMainWindow(); $null = $window.WaitForExit(10000) }
}
Set-Content $report "User $env:USERNAME"
try {
 Check ($env:USERNAME -eq 'Sal') 'interactive user Sal'
 if ((Test-Path $key) -and ((Get-ItemProperty $key).InstallLocation -eq $target)) {
  Close-OwnedGui
  $cleanup = Start-Process "$target\uninstall.exe" -ArgumentList '/S' -Wait -PassThru
  Start-Sleep -Seconds 4
 }
 Check (!(Test-Path $key)) 'no pre-existing installation registration'
 $dialog = Start-Process "$base\Setup.exe" -PassThru
 Start-Sleep -Seconds 3
 Check (!$dialog.HasExited) 'interactive setup remains open'
 Add-Type -AssemblyName System.Windows.Forms
 Add-Type -AssemblyName System.Drawing
 $bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds
 $bitmap = New-Object Drawing.Bitmap $bounds.Width,$bounds.Height
 $graphics = [Drawing.Graphics]::FromImage($bitmap)
 $graphics.CopyFromScreen($bounds.Location,[Drawing.Point]::Empty,$bounds.Size)
 $bitmap.Save("$base\dialog.png",[Drawing.Imaging.ImageFormat]::Png)
 $graphics.Dispose(); $bitmap.Dispose()
 $null = $dialog.CloseMainWindow()
 $dialog.WaitForExit()
 if (!(Test-Path $config)) { New-Item -ItemType Directory -Force (Split-Path $config) | Out-Null; Set-Content $config '# package acceptance'; $createdConfig = $true }
 $before = [Convert]::ToBase64String([IO.File]::ReadAllBytes($config))
 Setup "/S /D=$target"
 foreach ($file in @('voyager7.exe','voyager7.com','uninstall.exe','fonts\CascadiaMono.ttf','fonts\NotoColorEmoji.ttf','fonts\NotoEmoji-Regular.ttf','fonts\LICENSE','NOTICE','LICENSE')) { Check (Test-Path "$target\$file") "installed $file" }
 Copy-Item "$target\uninstall.exe" "$base\uninstall.exe" -Force
 Check ((Test-Path "$target\conpty.dll") -eq $modern) 'OS-gated ConPTY DLL'
 Check ((Test-Path "$target\OpenConsole.exe") -eq $modern) 'OS-gated modern console host'
 Check (Test-Path $shortcut) 'shortcut exists'
 $shell = New-Object -ComObject WScript.Shell
 Check ($shell.CreateShortcut($shortcut).TargetPath -eq "$target\voyager7.exe") 'shortcut resolves to executable'
 Check (((Get-ItemProperty 'HKCU:\Environment').Path -split ';') -contains $target) 'user PATH'
 Check ((Get-ItemProperty $key).InstallLocation -eq $target) 'uninstall registration'
 $cmd = "@echo off`r`nset PATH=$target;%PATH%`r`necho BEFORE> $base\order.txt`r`nvoyager7 +version >> $base\order.txt`r`nif errorlevel 1 exit /b 1`r`necho AFTER>> $base\order.txt`r`nvoyager7 +unknown >nul 2>nul`r`nif not errorlevel 1 exit /b 2`r`nvoyager7 +version | findstr Voyager7 > $base\pipe.txt`r`nexit /b %errorlevel%`r`n"
 [IO.File]::WriteAllText("$base\cli.cmd", $cmd)
 $p = Start-Process cmd.exe -ArgumentList "/d /c $base\cli.cmd" -Wait -PassThru
 Check ($p.ExitCode -eq 0) 'cmd helper and exit codes'
 $lines = @(Get-Content "$base\order.txt")
 Check (($lines[0] -eq 'BEFORE') -and ($lines[1] -match '^Voyager7 ') -and ($lines[$lines.Count - 1] -eq 'AFTER')) 'synchronous output ordering and redirection'
 Check ((Get-Content "$base\pipe.txt") -match 'Voyager7') 'pipe output'
 $p = Start-Process cmd.exe -ArgumentList "/d /c start /wait $target\voyager7.exe +version > $base\exe.txt" -Wait -PassThru
 Check ($p.ExitCode -eq 0) 'exe with start /wait exit' 
 $env:PATH = "$target;$env:PATH"
 Add-Content $report "PowerShell resolver: $(@(Get-Command voyager7)[0].Definition); PATHEXT=$env:PATHEXT"
 $output = & "$target\voyager7.com" +version
 Check (($LASTEXITCODE -eq 0) -and ($output -match 'Voyager7')) 'PowerShell explicit helper' 
 $output = & voyager7 +version
 Check (($LASTEXITCODE -eq 0) -and ($output -match 'Voyager7')) 'PowerShell helper'
 if ($modern -and (Test-Path "$base\git.7z.exe")) { . "$base\shells.ps1" }
 $info = New-Object Diagnostics.ProcessStartInfo
 $info.FileName = "$target\voyager7.com"
 $info.Arguments = '--font-size=14'
 $info.UseShellExecute = $false
 $p = [Diagnostics.Process]::Start($info)
 Check ($p.WaitForExit(3000)) 'GUI helper exits within three seconds' 
 Check ($p.ExitCode -eq 0) 'GUI helper returns immediately'
 Start-Sleep -Seconds 3
 $windows = @(Get-Process voyager7 -ErrorAction SilentlyContinue | Where-Object { try { $_.MainModule.FileName -eq "$target\voyager7.exe" } catch { $false } })
 Check ($windows.Count -gt 0) 'GUI child remains'
 foreach ($window in $windows) {
  $probeInfo = New-Object Diagnostics.ProcessStartInfo
  $probeInfo.FileName = "$base\console-probe.exe"; $probeInfo.Arguments = [string]$window.Id; $probeInfo.UseShellExecute = $false
  $probe = [Diagnostics.Process]::Start($probeInfo)
  Check ($probe.WaitForExit(10000)) 'console probe exits'
  Check ($probe.ExitCode -eq 0) "GUI child has no console (probe status $($probe.ExitCode))"
 }
 $p = Start-Process "$base\Setup.exe" -ArgumentList "/S /D=$target" -Wait -PassThru
 Check ($p.ExitCode -ne 0) 'running GUI blocks upgrade'
 foreach ($window in $windows) { $null = $window.CloseMainWindow(); $window.WaitForExit() }
 Setup "/S /D=$target"
 Check ([Convert]::ToBase64String([IO.File]::ReadAllBytes($config)) -eq $before) 'upgrade preserves config'
 $expectedChoices = '11110'; if ($modern) { $expectedChoices = '11111' }
 Check ((Get-ItemProperty $key).Choices -eq $expectedChoices) 'upgrade preserves choices'
 $p = Start-Process "$target\uninstall.exe" -ArgumentList '/S' -Wait -PassThru
 Check ($p.ExitCode -eq 0) 'uninstall exit'
 Start-Sleep -Seconds 4
 Check (!(Test-Path $target)) 'install folder removed'
 Check (!(Test-Path $shortcut)) 'shortcut removed'
 Check (!(Test-Path $key)) 'uninstall key removed'
 Check (!(((Get-ItemProperty 'HKCU:\Environment').Path -split ';') -contains $target)) 'PATH removed'
 Check ([Convert]::ToBase64String([IO.File]::ReadAllBytes($config)) -eq $before) 'uninstall preserves config'
 Setup "/S /D=$target /nofonts /noemoji /noshortcut /nopath /noconpty"
 Check (!(Test-Path "$target\fonts\CascadiaMono.ttf")) 'terminal font opt out'
 Check (!(Test-Path "$target\fonts\NotoColorEmoji.ttf")) 'emoji opt out'
 Check (!(Test-Path $shortcut)) 'shortcut opt out'
 Check (!(Test-Path "$target\conpty.dll")) '/noconpty DLL absent'
 Check (!(Test-Path "$target\OpenConsole.exe")) '/noconpty host absent'
 Check ((Get-ItemProperty $key).Choices -eq '00000') 'options saved'
 Setup "/S /D=$target"
 Check ((Get-ItemProperty $key).Choices -eq '00000') 'upgrade preserves disabled choices'
 $uninstallDialog = Start-Process "$target\uninstall.exe" -PassThru
 Start-Sleep -Seconds 2
 $uninstallDialog.Refresh()
 $handle = $uninstallDialog.MainWindowHandle
 Check ($handle -ne [IntPtr]::Zero) 'interactive uninstaller opens'
 $null = [PackageWindows]::PostMessage($handle, 273, [IntPtr]1, [IntPtr]::Zero)
 Start-Sleep -Seconds 4
 Check (!$uninstallDialog.HasExited) 'uninstall finish state remains open'
 Check (Test-Path "$target\uninstall.exe") 'cleanup waits for interactive Finish'
 $null = [PackageWindows]::PostMessage($handle, 273, [IntPtr]1, [IntPtr]::Zero)
 Check ($uninstallDialog.WaitForExit(10000)) 'interactive Finish exits'
 Start-Sleep -Seconds 4
 Check (!(Test-Path $target)) 'second uninstall cleanup'
 Add-Content $report 'ALL PACKAGE CHECKS PASSED'
} catch { Add-Content $report $_.Exception.ToString() }
finally {
 if ($uninstallDialog -and !$uninstallDialog.HasExited) { $null = $uninstallDialog.CloseMainWindow(); $null = $uninstallDialog.WaitForExit(10000) }
 Close-OwnedGui
 if (Test-Path "$target\uninstall.exe") { $p = Start-Process "$target\uninstall.exe" -ArgumentList "/S /D=$target" -Wait -PassThru; Start-Sleep -Seconds 4 }
 if ($createdConfig) { Remove-Item $config; $folder = Split-Path $config; if (@(Get-ChildItem $folder -Force).Count -eq 0) { Remove-Item $folder } }
 Set-Content "$base\done" 'done'
}
