# Explicit --desktop / vm-shells only. Never invoked by default vm-package.
$ErrorActionPreference = 'Stop'
$base = 'C:\v7\package'
$target = "$env:LOCALAPPDATA\Programs\Voyager7-package-test"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7'
$programs = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$shortcut = "$programs\Voyager7.lnk"
$report = "$base\report.txt"
function Log($text) { Add-Content -Path $report -Value $text -Encoding UTF8 }
function Check($condition, $label) { if (!$condition) { throw "FAIL $label" }; Log "PASS $label" }
function Setup($arguments) { $p = Start-Process "$base\Setup.exe" -ArgumentList $arguments -Wait -PassThru; Check ($p.ExitCode -eq 0) "setup $arguments exit $($p.ExitCode)" }
$modern = [int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuildNumber -ge 17763
if ([int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuildNumber -lt 9200) { $shortcut = "$programs\Voyager7\Voyager7.lnk" }
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class PackageWindows {
 [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);
 public struct Rect { public int Left, Top, Right, Bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int width, int height, uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@
$previousPower = [PackageWindows]::SetThreadExecutionState([uint32]2147483651)
$createdConfig = $false
$config = "$env:APPDATA\Voyager7\config"
function Start-Gui($file) {
 $info = New-Object Diagnostics.ProcessStartInfo
 $info.FileName = $file; $info.UseShellExecute = $false; $info.WindowStyle = [Diagnostics.ProcessWindowStyle]::Normal
 $process = [Diagnostics.Process]::Start($info)
 $null = $process.WaitForInputIdle(15000)
 for ($attempt = 0; $attempt -lt 30; $attempt++) { $process.Refresh(); if ($process.HasExited -or $process.MainWindowHandle -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 200 }
 if ($process.HasExited) { throw "GUI process exited before dialog: $file, code $($process.ExitCode)" }
 return $process
}
function Close-OwnedGui {
 $owned = @(Get-Process voyager7 -ErrorAction SilentlyContinue | Where-Object { try { $_.MainModule.FileName -eq "$target\voyager7.exe" } catch { $false } })
 foreach ($window in $owned) { $null = $window.CloseMainWindow(); $null = $window.WaitForExit(10000) }
}
Set-Content -Encoding UTF8 $report "User $env:USERNAME"
try {
 Check ($env:USERNAME -eq 'Sal') 'interactive user Sal'
 if ((Test-Path $key) -and ((Get-ItemProperty $key).InstallLocation -eq $target)) {
  Close-OwnedGui
  $cleanup = Start-Process "$target\uninstall.exe" -ArgumentList '/S' -Wait -PassThru
  Start-Sleep -Seconds 4
 }
 Check (!(Test-Path $key)) 'no pre-existing installation registration'
 $dialog = Start-Gui "$base\Setup.exe"
 Check (!$dialog.HasExited) 'interactive setup remains open'
 Add-Type -AssemblyName System.Windows.Forms
 Add-Type -AssemblyName System.Drawing
 $dialog.Refresh()
 $bounds = New-Object PackageWindows+Rect
 Check ([PackageWindows]::GetWindowRect($dialog.MainWindowHandle, [ref]$bounds)) 'native dialog bounds'
 $bitmap = New-Object Drawing.Bitmap ($bounds.Right - $bounds.Left),($bounds.Bottom - $bounds.Top)
 Check ([PackageWindows]::IsWindowVisible([PackageWindows]::GetDlgItem($dialog.MainWindowHandle,1))) 'Install control visible'
 Check ([PackageWindows]::IsWindowVisible([PackageWindows]::GetDlgItem($dialog.MainWindowHandle,2))) 'Cancel control visible'
 $null = [PackageWindows]::SetWindowPos($dialog.MainWindowHandle,[IntPtr](-1),0,0,0,0,67)
 Start-Sleep -Milliseconds 500
 $graphics = [Drawing.Graphics]::FromImage($bitmap)
 $graphics.CopyFromScreen((New-Object Drawing.Point $bounds.Left,$bounds.Top),[Drawing.Point]::Empty,$bitmap.Size)
 $bitmap.Save("$base\dialog.png",[Drawing.Imaging.ImageFormat]::Png)
 $graphics.Dispose(); $bitmap.Dispose()
 $null = $dialog.CloseMainWindow()
 $dialog.WaitForExit()
 if (!(Test-Path $config)) { New-Item -ItemType Directory -Force (Split-Path $config) | Out-Null; Set-Content $config '# package acceptance'; $createdConfig = $true }
 $before = [Convert]::ToBase64String([IO.File]::ReadAllBytes($config))
 Setup "/S /D=$target"
 foreach ($file in @('voyager7.exe','voyager7.com','uninstall.exe','fonts\CascadiaMono.ttf','fonts\NotoColorEmoji.ttf','fonts\NotoEmoji-Regular.ttf','fonts\LICENSE','NOTICE','LICENSE','fonts\anakron-8x12.v7bf.z','fonts\ANAKRON-OFL.txt')) { Check (Test-Path "$target\$file") "installed $file" }
 Check (Test-Path "$target\fonts\SymbolsNerdFont-Regular.ttf") 'Nerd Font on by default'
 Copy-Item "$target\uninstall.exe" "$base\uninstall.exe" -Force
 Check ((Test-Path "$target\conpty.dll") -eq $modern) 'OS-gated ConPTY DLL'
 Check ((Test-Path "$target\OpenConsole.exe") -eq $modern) 'OS-gated modern console host'
 Check ((Test-Path "$target\OpenConsoleProxy.dll") -eq $modern) 'OS-gated handoff proxy'
 Check (Test-Path $shortcut) 'shortcut exists'
 $shell = New-Object -ComObject WScript.Shell
 Check ($shell.CreateShortcut($shortcut).TargetPath -eq "$target\voyager7.exe") 'shortcut resolves to executable'
 Check (((Get-ItemProperty 'HKCU:\Environment').Path -split ';') -contains $target) 'user PATH'
 $registration = Get-ItemProperty $key
 Check ($registration.InstallLocation -eq $target) 'uninstall registration'
 Check (($registration.DisplayName -eq 'Voyager7') -and $registration.DisplayVersion -and $registration.Publisher) 'uninstall display metadata'
 Check (($registration.EstimatedSize -gt 0) -and ($registration.DisplayIcon -eq "$target\voyager7.exe")) 'uninstall size and icon'
 Check (($registration.UninstallString -match 'uninstall.exe') -and ($registration.QuietUninstallString -match '/S')) 'uninstall commands'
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
 Log "PowerShell resolver: $(@(Get-Command voyager7)[0].Definition); PATHEXT=$env:PATHEXT"
 $output = & "$target\voyager7.com" +version
 Check (($LASTEXITCODE -eq 0) -and ($output -match 'Voyager7')) 'PowerShell explicit helper' 
 $output = & voyager7 +version
 Check (($LASTEXITCODE -eq 0) -and ($output -match 'Voyager7')) 'PowerShell helper'
 $mixedInfo = New-Object Diagnostics.ProcessStartInfo
 $mixedInfo.FileName = "$target\voyager7.exe"; $mixedInfo.Arguments = '+version'; $mixedInfo.UseShellExecute = $false; $mixedInfo.RedirectStandardError = $true
 $mixed = [Diagnostics.Process]::Start($mixedInfo)
 Check ($mixed.WaitForExit(10000)) 'mixed console/pipe exe exits'
 Check ($mixed.ExitCode -eq 0) 'exe console stdout with redirected stderr'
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
 $expectedChoices = '1111011'; if ($modern) { $expectedChoices = '1111111' }
 Check ((Get-ItemProperty $key).Choices -eq $expectedChoices) 'upgrade preserves choices'
 $p = Start-Process "$target\uninstall.exe" -ArgumentList '/S' -Wait -PassThru
 Check ($p.ExitCode -eq 0) 'uninstall exit'
 Start-Sleep -Seconds 4
 Check (!(Test-Path $target)) 'install folder removed'
 Check (!(Test-Path $shortcut)) 'shortcut removed'
 Check (!(Test-Path $key)) 'uninstall key removed'
 Check (!(((Get-ItemProperty 'HKCU:\Environment').Path -split ';') -contains $target)) 'PATH removed'
 Check ([Convert]::ToBase64String([IO.File]::ReadAllBytes($config)) -eq $before) 'uninstall preserves config'
 Setup "/S /D=$target\ /nofonts /noemoji /noshortcut /nopath /noconpty /nonerdfont /noanakron"
 Check (!(Test-Path "$target\fonts\anakron-8x12.v7bf.z")) 'nostalgia font opt out'
 Check (!(Test-Path "$target\fonts\CascadiaMono.ttf")) 'terminal font opt out'
 Check (!(Test-Path "$target\fonts\NotoColorEmoji.ttf")) 'emoji opt out'
 Check (!(Test-Path $shortcut)) 'shortcut opt out'
 Check (!(Test-Path "$target\conpty.dll")) '/noconpty DLL absent'
 Check (!(Test-Path "$target\OpenConsole.exe")) '/noconpty host absent'
 Check (!(Test-Path "$target\OpenConsoleProxy.dll")) '/noconpty proxy absent'
 Check ((Get-ItemProperty $key).Choices -eq '0000000') 'options saved'
 Setup "/S /D=$target\"
 Check ((Get-ItemProperty $key).InstallLocation.EndsWith('\')) 'trailing separator destination retained'
 Check ((Get-ItemProperty $key).Choices -eq '0000000') 'upgrade preserves disabled choices'
 $uninstallDialog = Start-Gui "$target\uninstall.exe"
 Start-Sleep -Seconds 1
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
 Log 'ALL PACKAGE CHECKS PASSED'
} catch { Log $_.Exception.ToString() }
finally {
 if ($dialog -and !$dialog.HasExited) { $null = $dialog.CloseMainWindow(); $null = $dialog.WaitForExit(10000) }
 if ($uninstallDialog -and !$uninstallDialog.HasExited) { $null = $uninstallDialog.CloseMainWindow(); $null = $uninstallDialog.WaitForExit(10000) }
 Close-OwnedGui
 if (Test-Path "$target\uninstall.exe") { $p = Start-Process "$target\uninstall.exe" -ArgumentList "/S /D=$target" -Wait -PassThru; Start-Sleep -Seconds 4 }
 if ($createdConfig) { Remove-Item $config; $folder = Split-Path $config; if (@(Get-ChildItem $folder -Force).Count -eq 0) { Remove-Item $folder } }
 if ($previousPower) { $null = [PackageWindows]::SetThreadExecutionState($previousPower) }
 Set-Content "$base\done" 'done'
}
