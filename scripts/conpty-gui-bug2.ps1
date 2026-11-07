Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class UI {
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x,int y,int w,int hgt,uint flags);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@
$ws=New-Object -ComObject WScript.Shell
foreach ($kind in @('inbox','new')) {
 $trace="C:\v7\gui-$kind-trace.txt"
 $extra=if($kind -eq 'new'){' --conpty-library C:\v7\conpty\conpty.dll'}else{''}
 $p=Start-Process C:\v7\gui.exe -ArgumentList ('--shell powershell.exe --diag-output '+$trace+$extra) -PassThru
 try {
  Start-Sleep -Seconds 3
  $p.Refresh();$h=$p.MainWindowHandle
  if($h -eq 0){throw 'no GUI window'}
  [void][UI]::SetForegroundWindow($h)
  Start-Sleep -Milliseconds 300
  if([UI]::GetForegroundWindow() -ne $h){throw 'foreground activation failed; no input sent'}
  $ws.SendKeys('cd C:\Users\Sal{ENTER}');Start-Sleep -Seconds 1
  $ws.SendKeys('1..100{ENTER}');Start-Sleep -Seconds 2
  foreach($width in @(866,830,816)){
   [void][UI]::SetWindowPos($h,[IntPtr]::Zero,30,30,$width,580,4)
   Start-Sleep -Milliseconds 500
  }
  if([UI]::GetForegroundWindow() -ne $h){throw 'lost foreground; no input sent'}
  $ws.SendKeys('$Host.UI.RawUI.WindowSize{ENTER}');Start-Sleep -Seconds 1
  $ws.SendKeys('ls{ENTER}');Start-Sleep -Seconds 2
  $ws.SendKeys('^l');Start-Sleep -Seconds 1
  $ws.SendKeys('^l');Start-Sleep -Seconds 1
  $ws.SendKeys('echo GUI-DONE{ENTER}');Start-Sleep -Seconds 2
  Write-Output "$kind completed; trace=$trace"
 } finally {if(!$p.HasExited){Stop-Process -Id $p.Id}}
}
