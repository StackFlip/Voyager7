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
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string key);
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

# Panel rows are owner-drawn list box items with tab-separated fields (LB_GETTEXT is marshaled).
function Content {
 $list=[Native]::GetDlgItem($inspector,101);$count=[Native]::SendMessage($list,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$rows=@()
 for ($i=0;$i -lt $count;$i++) { $n=[Native]::SendMessage($list,0x018a,[IntPtr]$i,[IntPtr]::Zero).ToInt32();$s=New-Object Text.StringBuilder ($n+1);$null=[Native]::ReadText($list,0x0189,[IntPtr]$i,$s);$rows+=$s.ToString() }
 return ($rows -join "`n")
}
function Panel($index,$name) { $null=[Native]::SendMessage([Native]::GetDlgItem($inspector,100),0x0186,[IntPtr]$index,[IntPtr]::Zero);Start-Sleep -Seconds 2;Shot $name;Add-Content $report (Content) }
$p=$null;$h=[IntPtr]::Zero
try {
 [IO.File]::WriteAllBytes("$base\fixture.vt",[byte[]](27,91,63,50,48,48,52,104,27,91,51,56,59,50,59,50,53,53,59,48,59,48,109,82))
 [IO.File]::WriteAllBytes("$base\update.vt",[byte[]](27,91,50,74,27,91,72,27,91,63,50,48,48,52,104,27,91,51,56,59,50,59,50,53,53,59,48,59,48,109,82))
 $p=Start-Process "$base\voyager7.exe" -ArgumentList '--replay C:\v7\step6c\fixture.vt --diag-vt C:\v7\step6c\update.vt --diag-file C:\v7\step6c\diag --warp' -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 5;$p.Refresh();$h=$p.MainWindowHandle
 Check ($h -ne [IntPtr]::Zero) 'replay terminal opens'
 Chord 73 $true
 $inspector=[Native]::Settings($p.Id)
 Check ($inspector -ne [IntPtr]::Zero -and [Native]::IsWindowVisible($inspector)) 'Ctrl+Shift+I opens Inspector'
 Check (([Native]::GetMenuState([Native]::GetSystemMenu($h,$false),0x1030,0) -band 8) -ne 0) 'Inspector menu checked'
 Panel 0 'screen';Check ((Content).Contains("Bracketed paste`t?2004`tOn")) 'Screen mode from replay';Check ((Content).Contains("Size`t40 columns")) 'Screen grid in words'
 Panel 1 'backend';Check ((Content).Contains("ConPTY provider`tNone")) 'Replay backend none'
 # Inject diagnostic output with Inspector open (same cold fixture path as Part A).
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 $null=[Native]::PostMessage($h,0x0201,[IntPtr]1,[IntPtr](5+(5+[Native]::GetProp($h,"V7TabHeight").ToInt32())*65536));$null=[Native]::PostMessage($h,0x0202,[IntPtr]::Zero,[IntPtr](5+(5+[Native]::GetProp($h,"V7TabHeight").ToInt32())*65536));Start-Sleep -Seconds 1
 Panel 5 'cell';Check ((Content).Contains("Foreground`t#FF0000`tRGB #FF0000")) 'Cell RGB source and resolved red';Check ((Content).Contains("Codepoints`tU+0052")) 'Cell grapheme R';Check ((Content).Contains("Width`tNarrow, 1 column")) 'Cell width in words'
 [Native]::Focus($h);[Native]::keybd_event(88,45,0,[UIntPtr]::Zero);[Native]::keybd_event(88,45,2,[UIntPtr]::Zero);Start-Sleep -Seconds 2
 Panel 3 'keyboard';Check ((Content) -match "(?m)\tkey_x \(VK 58, scan 2D\)\t.*\tencoded preview \(no PTY\)\t78$") 'Keyboard exact encoded x preview';Check ((Content).Contains("`tinspector:toggle`tconsumed`t")) 'Opening shortcut matched action recorded'
 Panel 4 'io';Check ((Content).Contains("`tRX`tDECSET 2004 ")) 'I/O split decoder mode';Check ((Content).Contains('ESC[?2004h')) 'I/O raw sequence bytes';Check ((Content).Contains("`tSGR 38;2;255;0;0`t")) 'I/O decoded RGB'
 $prior=Content
 $null=[Native]::SendMessage([Native]::GetDlgItem($inspector,102),0x00f1,[IntPtr]1,[IntPtr]::Zero);Start-Sleep -Seconds 1
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check ((Content) -eq $prior) 'Pause prevents capture'
 $null=[Native]::SendMessage([Native]::GetDlgItem($inspector,102),0x00f1,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 $null=[Native]::SendMessage($inspector,0x0111,[IntPtr]103,[IntPtr]::Zero);Start-Sleep -Seconds 2;Check ((Content).Length -eq 0) 'Clear histories'
 Chord 73 $true;Check (![Native]::IsWindowVisible($inspector)) 'Ctrl+Shift+I hides Inspector'
 Check (([Native]::GetMenuState([Native]::GetSystemMenu($h,$false),0x1030,0) -band 8) -eq 0) 'Inspector menu unchecked'
 $null=[Native]::PostMessage($h,0x0112,[IntPtr]0x1030,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check ([Native]::Settings($p.Id) -eq $inspector) 'Menu reuses one owned Inspector'
 $null=[Native]::PostMessage($inspector,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check (![Native]::IsWindowVisible($inspector)) 'Close hides Inspector'
 $null=[Native]::PostMessage($h,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Check ($p.WaitForExit(30000)) 'Owner teardown exits'
 if ([Environment]::OSVersion.Version.Major -ge 10) {
  $p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell "cmd.exe /k echo InspectorLive" --warp' -PassThru
  $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 4;$p.Refresh();$h=$p.MainWindowHandle
  Chord 73 $true;$inspector=[Native]::Settings($p.Id)
  Panel 1 'backend-live';Check ((Content).Contains("ConPTY provider`tBundled")) 'Live actual bundled provider';Check ((Content).Contains("conpty.dll version`t")) 'Live DLL version';Check ((Content) -match "Process ID`t[1-9][0-9]*") 'Live child PID'
  [Native]::Focus($h);[Native]::keybd_event(88,45,0,[UIntPtr]::Zero);[Native]::keybd_event(88,45,2,[UIntPtr]::Zero);Start-Sleep -Seconds 2
  Panel 3 'keyboard-live';Check (((Content) -split "`n" | Where-Object { $_ -notmatch 'preview' -and $_ -match "\t[0-9A-F]{2}( [0-9A-F]{2})*$" }).Count -gt 0) 'Live PTY keyboard bytes captured'
  Panel 4 'io-live';Check ((Content).Contains("`tRX`t")) 'Live PTY receive captured'
  $null=[Native]::PostMessage($h,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Check ($p.WaitForExit(30000)) 'Live owner teardown exits'
 }
 Add-Content $report 'RESULT PASS'
} catch {Add-Content $report $_;Add-Content $report 'RESULT FAIL'} finally {if($p -ne $null -and !$p.HasExited){$p.Kill();$p.WaitForExit()};Set-Content "$base\done.txt" "DONE"}
