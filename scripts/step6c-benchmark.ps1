$ErrorActionPreference='Stop'
$base='C:\v7\step6c'
$report="$base\acceptance.txt"
Set-Content $report 'Step 6 native tools acceptance'
function Check($ok,$name) { if (!$ok) { throw "FAIL $name" }; Add-Content $report "PASS $name" }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access,bool inherit,int id);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
 [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr handle,out uint code);
 public static uint ExitCode(IntPtr handle) {uint code;return GetExitCodeProcess(handle,out code)?code:uint.MaxValue;}

 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll",EntryPoint="GetWindowThreadProcessId")] static extern uint WindowProcess(IntPtr window,out uint id);
 public static IntPtr Settings(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++) { after=FindWindowEx(IntPtr.Zero,after,"Voyager7Inspector",null); if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after; }
  return IntPtr.Zero;
 }

 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr id);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
 public static void Focus(IntPtr h) {
  uint current=GetCurrentThreadId(), target=GetWindowThreadProcessId(h,IntPtr.Zero), fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=current && AttachThreadInput(current,fg,true);
  bool b=target!=current && target!=fg && AttachThreadInput(current,target,true);
  SetForegroundWindow(h);SetFocus(h);
  if(b) AttachThreadInput(current,target,false);if(a) AttachThreadInput(current,fg,false);
 }

 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref Point p);
 public struct Point { public int X,Y; }
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr h,uint id,uint flags);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetSystemMenu(IntPtr h,bool reset);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr h,uint id,StringBuilder s,int n,uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr FindString(IntPtr h,uint m,IntPtr w,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool SetWindowText(IntPtr h,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h,uint m,IntPtr n,StringBuilder text);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int count);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Shot($name) {
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height
 $g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size)
 $b.Save("$base\$name.png",[Drawing.Imaging.ImageFormat]::Png)
 $g.Dispose();$b.Dispose()
}
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
function Label($id) { $s=New-Object Text.StringBuilder 256; $null=[Native]::GetMenuString([Native]::GetSystemMenu($h,$false),$id,$s,256,0); return $s.ToString() }
function Chord($vk,$shift) {
 [Native]::Focus($h);Start-Sleep -Milliseconds 200
 [Native]::keybd_event(162,29,0,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,0,[UIntPtr]::Zero) }
 [Native]::keybd_event($vk,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100
 [Native]::keybd_event($vk,0,2,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,2,[UIntPtr]::Zero) }
 [Native]::keybd_event(162,29,2,[UIntPtr]::Zero);Start-Sleep -Seconds 3
}


$p=$null
try {
 [IO.File]::WriteAllBytes("$base\fixture.vt",[byte[]](27,91,72,82))
 [IO.File]::WriteAllBytes("$base\update.vt",[byte[]](27,91,50,74,27,91,72,82))
 $rows=@()
 foreach($exe in @('before.exe','voyager7.exe','before.exe','voyager7.exe')) {
  $p=Start-Process "$base\$exe" -ArgumentList '--replay C:\v7\step6c\fixture.vt --diag-file C:\v7\step6c\bench-diag --diag-vt C:\v7\step6c\update.vt --warp' -PassThru
  $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 2;$p.Refresh();$h=$p.MainWindowHandle
  for($i=0;$i -lt 25;$i++) {
   $null=[Native]::PostMessage($h,0x8004,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 30
   $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 100
   Remove-Item "$base\bench-diag" -ErrorAction SilentlyContinue
   $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero)
   for($n=0;$n -lt 100 -and !(Test-Path "$base\bench-diag");$n++){Start-Sleep -Milliseconds 10}
   $b=$null
   for($retry=0;$retry -lt 100;$retry++) {
    try {$candidate=[IO.File]::ReadAllBytes("$base\bench-diag");if($candidate.Length -ge 192){$b=$candidate;break}} catch [IO.IOException] {}
    Start-Sleep -Milliseconds 20
   }
   if($b -eq $null){throw 'Diagnostic snapshot did not complete'}
   $start=[BitConverter]::ToUInt64($b,12*8);$finish=[BitConverter]::ToUInt64($b,19*8)
   if($i -ge 5 -and $finish -gt $start){$rows+=New-Object PSObject -Property @{exe=$exe;sample=$i;dispatch_build_us=(($finish-$start)*1000000.0/[Diagnostics.Stopwatch]::Frequency)}}
  }
  $null=[Native]::PostMessage($h,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);$null=$p.WaitForExit(30000)
 }
 $rows|Export-Csv -NoTypeInformation "$base\benchmark.csv"
 Add-Content $report 'RESULT PASS'
} catch {Add-Content $report $_;Add-Content $report 'RESULT FAIL'} finally {if($p -ne $null -and !$p.HasExited){$p.Kill();$p.WaitForExit()};Set-Content "$base\done.txt" "DONE"}
