$ErrorActionPreference='Stop'
$base='C:\v7\step6b'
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
  for(int i=0;i<128;i++) { after=FindWindowEx(IntPtr.Zero,after,"Voyager7Settings",null); if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after; }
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
 [DllImport("user32.dll")] public static extern IntPtr GetSystemMenu(IntPtr h,bool reset);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr h,uint id,StringBuilder s,int n,uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr FindString(IntPtr h,uint m,IntPtr w,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool SetWindowText(IntPtr h,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int count);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h,uint m,IntPtr n,StringBuilder text);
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
function Metrics {
 Remove-Item "$base\diag" -ErrorAction SilentlyContinue
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero)
 for ($i=0;$i -lt 100 -and !(Test-Path "$base\diag");$i++) { Start-Sleep -Milliseconds 100 }
 return [IO.File]::ReadAllBytes("$base\diag")
}
function Background {
 $pt=New-Object Native+Point; $pt.X=2;$pt.Y=2+[Native]::GetProp($h,"V7TabHeight").ToInt32();$null=[Native]::ClientToScreen($h,[ref]$pt)
 $bmp=New-Object Drawing.Bitmap 1,1;$g=[Drawing.Graphics]::FromImage($bmp);$g.CopyFromScreen($pt.X,$pt.Y,0,0,$bmp.Size)
 $c=$bmp.GetPixel(0,0);$g.Dispose();$bmp.Dispose();return ('{0:x2}{1:x2}{2:x2}' -f $c.R,$c.G,$c.B)
}

function Click($id) { $null=[Native]::SendMessage($settings,0x0111,[IntPtr]$id,[IntPtr]::Zero);Start-Sleep -Seconds 2 }
function SelectKey($key) {
 $null=[Native]::FindString([Native]::GetDlgItem($settings,100),0x000c,[IntPtr]::Zero,$key)
 $list=[Native]::GetDlgItem($settings,101)
 $expectedCount=1;if ($key -eq 'background') {$expectedCount=2}
 Check ([Native]::SendMessage($list,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq $expectedCount) ("filter matches "+$key)
 $null=[Native]::SendMessage($list,0x0186,[IntPtr]::Zero,[IntPtr]::Zero)
 $null=[Native]::SendMessage($settings,0x0111,[IntPtr](101+65536),$list)
}
# Feed the native edit control character input, so it emits its own EN_CHANGE
# notifications (WM_SETTEXT does not emit them for multiline Win32 edits).
function EditValue($key,$value) {
 SelectKey $key
 $edit=[Native]::GetDlgItem($settings,103)
 $null=[Native]::SendMessage($edit,0x00b1,[IntPtr]::Zero,[IntPtr](-1))
 foreach ($character in $value.ToCharArray()) { $null=[Native]::SendMessage($edit,0x0102,[IntPtr]([int][char]$character),[IntPtr]::Zero) }
}

function Contents { return [IO.File]::ReadAllText("$base\config") }
function Row($index) { $list=[Native]::GetDlgItem($settings,101);$n=[Native]::SendMessage($list,0x018a,[IntPtr]$index,[IntPtr]::Zero).ToInt32();$s=New-Object Text.StringBuilder ($n+1);$null=[Native]::ReadText($list,0x0189,[IntPtr]$index,$s);return $s.ToString() }
function Visible($id) { return [Native]::IsWindowVisible([Native]::GetDlgItem($settings,$id)) }
$p=$null;$processHandle=[IntPtr]::Zero;$editors=@();$env:EDITOR='notepad.exe'
try {
 $original="# preserve owner comment`r`nbackground=#282c34`r`nfont-size=12`r`nmouse-reporting=true`r`n# end`r`n"
 [IO.File]::WriteAllText("$base\config",$original)
 $p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell "cmd.exe /k echo V7SETTINGS" --config C:\v7\step6b\config --diag-file C:\v7\step6b\diag --diag-capture --warp' -PassThru
 $processHandle=[Native]::OpenProcess(0x1000,$false,$p.Id);Check ($processHandle -ne [IntPtr]::Zero) 'retain process handle for native exit status'
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 5;$p.Refresh();$h=$p.MainWindowHandle
 Check ($h -ne [IntPtr]::Zero) 'terminal opens'
 Chord 188 $false
 $settings=[Native]::Settings($p.Id)
 Check ($settings -ne [IntPtr]::Zero) 'Ctrl+comma opens Settings'
 $first=$settings
 Chord 188 $false
 $settings=[Native]::Settings($p.Id)
 Check ($settings -eq $first) 'second invocation reuses Settings'
 Check ([Native]::GetForegroundWindow() -eq $settings) 'second invocation activates Settings'
 Check (![Native]::IsWindowEnabled([Native]::GetDlgItem($settings,1))) 'Apply disabled without staged edits'
 SelectKey 'background'
 Check ((Row 0) -eq "background`t#282c34`tconfig") 'list shows key, value and short source label'
 Check ((Visible 103) -and !(Visible 117) -and (Visible 109)) 'scalar color key uses one-line editor and swatch'
 SelectKey 'font-family'
 Check ((Visible 117) -and !(Visible 103) -and !(Visible 104)) 'repeatable key uses entries editor'
 SelectKey 'mouse-reporting'
 Check ((Visible 104) -and !(Visible 103) -and !(Visible 117)) 'enumerated key uses drop-down list'
 SelectKey 'background';$null=[Native]::FindString([Native]::GetDlgItem($settings,100),0x000c,[IntPtr]::Zero,'');Shot 'settings-color'
 $null=[Native]::PostMessage($settings,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 $null=[Native]::PostMessage($h,0x0112,[IntPtr](4096),[IntPtr]::Zero);Start-Sleep -Seconds 2
 $settings=[Native]::Settings($p.Id)
 Check ($settings -ne [IntPtr]::Zero) 'system menu opens Settings'
 $before=Metrics
 EditValue 'background' '#123456'
 Check ([Native]::IsWindowEnabled([Native]::GetDlgItem($settings,1))) 'Apply enabled by a staged edit'
 EditValue 'font-size' '18'
 SelectKey 'mouse-reporting'
 $combo=[Native]::GetDlgItem($settings,104)
 $null=[Native]::SendMessage($combo,0x014e,[IntPtr]1,[IntPtr]::Zero)
 $null=[Native]::SendMessage($settings,0x0111,[IntPtr](104+65536),$combo)
 Check ((Contents) -eq $original) 'edits remain staged'
 Click 1
 $expected="# preserve owner comment`r`nbackground = #123456`r`nfont-size = 18`r`nmouse-reporting = false`r`n# end`r`n"
 if ((Contents) -ne $expected) { Add-Content $report ('ACTUAL '+(Contents));$errorText=New-Object Text.StringBuilder 4096;$null=[Native]::GetWindowText([Native]::GetDlgItem($settings,105),$errorText,4096);Add-Content $report $errorText.ToString() }
 Check ((Contents) -eq $expected) 'Apply writes exactly edited lines and preserves comments and CRLF'
 $null=[Native]::ShowWindow($settings,0);[Native]::Focus($h);Start-Sleep -Seconds 1
 Check ((Background) -eq '123456') 'Apply live background pixels'
 $after=Metrics
 Check ([BitConverter]::ToUInt64($after,80) -lt [BitConverter]::ToUInt64($before,80)) 'Apply live font geometry'
 $null=[Native]::ShowWindow($settings,5);[Native]::Focus($settings)
 EditValue 'font-size' 'invalid';Click 1
 Check ((Contents) -eq $expected) 'invalid value does not write'
 $errorText=New-Object Text.StringBuilder 4096; $null=[Native]::GetWindowText([Native]::GetDlgItem($settings,105),$errorText,4096);Check ($errorText.ToString().Contains('font-size: invalid value "invalid". Expected a size in points')) 'inline validation error'
 Check ((Visible 105) -and !(Visible 113)) 'validation error replaces the hint'
 Shot 'settings-error'
 EditValue 'font-size' '18'
 SelectKey 'background';Click 106;Click 1
 Check (!(Contents).Contains('background')) 'Reset removes line'
 [IO.File]::WriteAllText("$base\config",(Contents)+"# external`r`n")
 $external=Contents
 EditValue 'font-size' '20';Click 1
 Check ((Contents) -eq $external) 'external edit is not clobbered'
 $errorText=New-Object Text.StringBuilder 4096;$null=[Native]::GetWindowText([Native]::GetDlgItem($settings,105),$errorText,4096);Check ($errorText.ToString().Contains('changed on disk')) 'external change reported inline'
 # Return staged value to its original to clear dirty state, then reload.
 EditValue 'font-size' '18';Click 107
 EditValue 'font-size' '22';$null=[Native]::PostMessage([Native]::GetDlgItem($settings,103),0x0100,[IntPtr]13,[IntPtr]::Zero);Start-Sleep -Seconds 3
 Check ((Contents).Contains('font-size = 22')) 'Reload refreshes snapshot and Enter applies in editor'
 $old=@(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object {$_.Id})
 Click 108
 $editors=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$old -notcontains $_.Id})
 Check ($editors.Count -eq 1) 'Open configuration file launches editor'
 foreach ($e in $editors) {$null=$e.CloseMainWindow();$null=$e.WaitForExit(10000)}
 EditValue 'font-size' '33'
 $null=[Native]::PostMessage([Native]::GetDlgItem($settings,103),0x0100,[IntPtr]27,[IntPtr]::Zero);Start-Sleep -Seconds 2
 $prompt=[Native]::FindWindow('#32770','Voyager7 Settings')
 Check ($prompt -ne [IntPtr]::Zero) 'Escape asks before discarding edits'
 $null=[Native]::SendMessage([Native]::GetDlgItem($prompt,7),0x00f5,[IntPtr]::Zero,[IntPtr]::Zero)
 Check ([Native]::Settings($p.Id) -eq $settings) 'cancel discard retains Settings'
 EditValue 'font-size' '22'
 # A nested modal loop may destroy its owned Settings HWND. Its model must
 # survive the callback until the terminal closes normally.
 EditValue 'font-size' '33'
 $null=[Native]::PostMessage($settings,0x0111,[IntPtr]107,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check ([Native]::FindWindow('#32770','Settings') -ne [IntPtr]::Zero) 'Reload asks before discarding pending edits'
 $null=[Native]::PostMessage($h,0x0010,[IntPtr]::Zero,[IntPtr]::Zero)
 Check ($p.WaitForExit(30000)) 'terminal closes while owned discard prompt is open'
 Add-Content $report ('Owned modal teardown exit code '+[Native]::ExitCode($processHandle))
 Check ([Native]::ExitCode($processHandle) -eq 0) 'owned modal teardown exits without a callback lifetime failure'
 Add-Content $report 'RESULT PASS'
} catch { Add-Content $report $_;Add-Content $report 'RESULT FAIL' } finally {
 if ($processHandle -ne [IntPtr]::Zero) {$null=[Native]::CloseHandle($processHandle)}
 if ($settings -ne [IntPtr]::Zero) { $null=[Native]::PostMessage($settings,0x0010,[IntPtr]::Zero,[IntPtr]::Zero) }
 foreach ($e in $editors) { if (!$e.HasExited) { $e.Kill() } }
 if ($p -ne $null) { if (!$p.HasExited) { $p.Kill();$p.WaitForExit() } }
}
