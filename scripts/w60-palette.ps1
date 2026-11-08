$ErrorActionPreference='Stop'
# W60: rounded Command Palette card (layered frame window on Win7-10, square on
# Classic/High Contrast). Also captures the current app menu for the W60 mockups.
$base='C:\v7\w60'
$classic=$false
# 'compare': only the typing sheet, for a like-for-like before/after count.
$mode='full'
$report="$base\acceptance.txt"
Set-Content $report 'W60 palette card'
function Report($text) {
 for($retry=0;$retry -lt 50;$retry++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}}
 throw 'report remains locked'
}
function Check($ok,$name) { if (!$ok) { throw "FAIL $name" }; Report "PASS $name" }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 public struct Rect { public int left,top,right,bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [StructLayout(LayoutKind.Sequential)] public struct GuiInfo { public int size; public uint flags; public IntPtr active,focus,capture,owner,move,caret; public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref GuiInfo info);
 public static GuiInfo Gui(IntPtr h){GuiInfo info=new GuiInfo();info.size=Marshal.SizeOf(typeof(GuiInfo));GetGUIThreadInfo(GetWindowThreadProcessId(h,IntPtr.Zero),ref info);return info;}
 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll",EntryPoint="GetWindowThreadProcessId")] static extern uint WindowProcess(IntPtr window,out uint id);
 public static IntPtr[] Tools(int process,string kind) {
  System.Collections.Generic.List<IntPtr> found=new System.Collections.Generic.List<IntPtr>();IntPtr after=IntPtr.Zero;
  for(int i=0;i<256;i++){after=FindWindowEx(IntPtr.Zero,after,kind,null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)found.Add(after);}return found.ToArray();
 }
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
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
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,uint cmd);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
 [DllImport("user32.dll",EntryPoint="GetWindowLongW")] public static extern int GetWindowLong(IntPtr h,int index);
 [DllImport("user32.dll",EntryPoint="GetClassLongPtrW")] public static extern IntPtr GetClassLongPtr(IntPtr h,int index);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action,uint param,out int value,uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr SetText(IntPtr h,uint m,IntPtr w,string s);
}
public class Frames {
 public static System.Drawing.Bitmap sheet;
 public static System.Threading.Thread thread;
 public static void Start(){sheet=new System.Drawing.Bitmap(4800,3600);thread=new System.Threading.Thread(Run);thread.Start();}
 static void Run(){using(System.Drawing.Graphics g=System.Drawing.Graphics.FromImage(sheet)){for(int i=0;i<36;i++){using(System.Drawing.Bitmap b=new System.Drawing.Bitmap(800,600)){Grab(b,60,60);g.DrawImageUnscaled(b,(i%6)*800,(i/6)*600);}System.Threading.Thread.Sleep(25);}}}
 public static void Save(string path){thread.Join();sheet.Save(path);sheet.Dispose();}
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr s,int sx,int sy,uint op);
 // SRCCOPY | CAPTUREBLT: a non-composited desktop (Win7 Basic/Classic) otherwise
 // leaves layered windows out of the capture.
 public static void Grab(System.Drawing.Bitmap b,int x,int y){using(System.Drawing.Graphics g=System.Drawing.Graphics.FromImage(b)){IntPtr d=g.GetHdc();IntPtr s=GetDC(IntPtr.Zero);BitBlt(d,0,0,b.Width,b.Height,s,x,y,0x40CC0020);ReleaseDC(IntPtr.Zero,s);g.ReleaseHdc(d);}}
}
'@ -ReferencedAssemblies System.Drawing,System.Windows.Forms
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

function Shot($name) {
 Start-Sleep -Milliseconds 400
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;[Frames]::Grab($b,$r.X,$r.Y);$b.Save("$base\$name.png");$b.Dispose()
}
function Key($vk,$mods) {
 [Native]::Focus($h)
 for($wait=0;$wait -lt 50;$wait++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20}
 if([Native]::GetForegroundWindow() -ne $h){throw 'keyboard target is not foreground'}
 Start-Sleep -Milliseconds 50
 foreach($m in $mods) {[Native]::InjectKey($m,$false)}
 [Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 40;[Native]::InjectKey($vk,$true)
 [array]::Reverse($mods);foreach($m in $mods) {[Native]::InjectKey($m,$true)}
 Start-Sleep -Milliseconds 400
}
function RawKey($vk) {[Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 40;[Native]::InjectKey($vk,$true);Start-Sleep -Milliseconds 250}
function Palette { $all=@([Native]::Tools($p.Id,'Voyager7Palette'));if($all.Length -gt 0){return $all[0]};return [IntPtr]::Zero }
function Cards { return @([Native]::Tools($p.Id,'Voyager7PaletteFrame')) }
function RectText($r) { "$($r.left),$($r.top),$($r.right),$($r.bottom)" }
# The card encloses the palette by the same amount on every side.
function Grow($palette,$frame) {
 $a=New-Object Native+Rect;$b=New-Object Native+Rect
 $null=[Native]::GetWindowRect($palette,[ref]$a);$null=[Native]::GetWindowRect($frame,[ref]$b)
 $g=$a.left-$b.left
 if(($a.top-$b.top) -ne $g -or ($b.right-$a.right) -ne $g -or ($b.bottom-$a.bottom) -ne $g){return -1}
 return $g
}
function OpenPalette {
 Key 80 @(17,16)
 for($wait=0;$wait -lt 40;$wait++){if((Palette) -ne [IntPtr]::Zero){break};Start-Sleep -Milliseconds 50}
 $tool=Palette;Check ($tool -ne [IntPtr]::Zero) 'palette opens';return $tool
}
function ClosePalette($tool) {
 $null=[Native]::PostMessage($tool,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 500
 Check (![Native]::IsWindow($tool)) 'palette closed'
 Check (@(Cards).Length -eq 0) 'no card left after close'
}

function Run($theme,$config,$sequences) {
 [IO.File]::WriteAllText("$base\config", "window-show-tab-bar=always`ncursor-style-blink=false`n$config")
 $script:p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W60 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 2
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Tools($p.Id,'Voyager7Window')).Length -gt 0){break};Start-Sleep -Milliseconds 100}
 $script:h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,60,60,800,600,0);[Native]::Focus($h);Start-Sleep -Seconds 1
 Shot "closed-$theme"
 # The current app menu, for the W60 menu mockups (not in compare mode, so
 # nothing else is on screen when its open sequences start).
 if($mode -ne 'compare'){Key 121 @(16);Shot "menu-$theme";RawKey 27;Start-Sleep -Milliseconds 300;[Native]::Focus($h)}
 $shadow=0;$null=[Native]::SystemParametersInfo(0x1024,0,[ref]$shadow,0);Report "INFO $theme SPI_GETDROPSHADOW=$shadow"
 if($mode -eq 'compare'){
  for($run=0;$run -lt 3;$run++){
   [Native]::Focus($h);Start-Sleep -Seconds 1
   [Frames]::Start();$tool=OpenPalette;[Frames]::Save("$base\compare-open-$run.png")
   ClosePalette $tool
  }
  [Native]::Focus($h);Start-Sleep -Seconds 1
  $tool=OpenPalette;$edit=[Native]::GetDlgItem($tool,10)
  for($run=0;$run -lt 3;$run++){
   [Frames]::Start()
   foreach($q in @('t','ta','tab','tabs','tab','ta','t','','zzzz','','n','ne','new','new t','new','')){$null=[Native]::SetText($edit,0xc,[IntPtr]::Zero,$q);Start-Sleep -Milliseconds 60}
   [Frames]::Save("$base\compare-$run.png")
  }
  ClosePalette $tool
  $null=$p.CloseMainWindow();Start-Sleep -Milliseconds 500;if(!$p.HasExited){$p.Kill()};$script:p=$null
  return
 }
 if($sequences){[Frames]::Start()}
 $tool=OpenPalette
 if($sequences){[Frames]::Save("$base\open-$theme.png")}
 $edit=[Native]::GetDlgItem($tool,10);$list=[Native]::GetDlgItem($tool,11)
 $cards=@(Cards);$style=[Native]::GetClassLongPtr($tool,-26).ToInt64()
 Check ([Native]::GetForegroundWindow() -eq $tool) "$theme palette is the foreground window"
 Check (([Native]::Gui($tool)).focus -eq $edit) "$theme search EDIT has keyboard focus"
 if($classic){
  Check ($cards.Length -eq 0) "$theme Classic keeps the square palette (no card)"
  Check (($style -band 0x20000) -ne 0) "$theme Classic keeps CS_DROPSHADOW"
 } else {
  Check ($cards.Length -eq 1) "$theme one card window"
  $card=$cards[0]
  $ex=[Native]::GetWindowLong($card,-20)
  Check ((($ex -band 0x80000) -ne 0) -and (($ex -band 0x20) -ne 0) -and (($ex -band 0x08000000) -ne 0)) "$theme card is layered, transparent, no-activate"
  Check (![Native]::IsWindowEnabled($card)) "$theme card is disabled (no input)"
  Check ([Native]::IsWindowVisible($card)) "$theme card visible"
  Check ([Native]::GetWindow($card,4) -eq $h) "$theme card owned by the terminal window"
  Check ([Native]::GetWindow($tool,2) -eq $card) "$theme card directly below the palette in z-order"
  Check (($style -band 0x20000) -eq 0) "$theme no square CS_DROPSHADOW behind the card"
  $g=Grow $tool $card;Report "INFO $theme card grows the palette by $g px per side"
  Check ($g -eq $(if($shadow -ne 0){13}else{3})) "$theme card geometry at 96 DPI"
 }
 Shot "palette-$theme"
 [IO.File]::WriteAllText("$base\hold-$theme.txt","hold");Start-Sleep -Seconds 6
 # Tab and Shift+Tab move between the native controls; the card never takes focus.
 RawKey 9;Check (([Native]::Gui($tool)).focus -eq $list) "$theme Tab focuses the LISTBOX"
 [Native]::InjectKey(16,$false);RawKey 9;[Native]::InjectKey(16,$true);Start-Sleep -Milliseconds 200
 Check (([Native]::Gui($tool)).focus -eq $edit) "$theme Shift+Tab returns to the EDIT"
 if($sequences){[Frames]::Start()}
 $bad=0
 foreach($s in @('t','ta','tab','tabs','tab','ta','t','','zzzz','','n','ne','new','new t','new','')){
  $null=[Native]::SetText($edit,0xc,[IntPtr]::Zero,$s)
  if(!$classic){$g=Grow $tool $card;if($g -ne $(if($shadow -ne 0){13}else{3})){$bad++;Report "MISMATCH '$s' grow=$g"}}
  Start-Sleep -Milliseconds 60
 }
 if($sequences){[Frames]::Save("$base\type-$theme.png")}
 if(!$classic){Check ($bad -eq 0) "$theme card in step through 16 filter resizes"}
 $null=[Native]::SetText($edit,0xc,[IntPtr]::Zero,'tab');Shot "palette-tab-$theme"
 $null=[Native]::SetText($edit,0xc,[IntPtr]::Zero,'');Start-Sleep -Milliseconds 200
 if($sequences){[Frames]::Start()}
 for($i=0;$i -lt 24;$i++){$null=[Native]::PostMessage($list,0x100,[IntPtr]40,[IntPtr]::Zero);Start-Sleep -Milliseconds 30}
 if($sequences){[Frames]::Save("$base\scroll-$theme.png")}
 if(!$classic){Check ((Grow $tool $card) -ge 0) "$theme card in step after scrolling"}
 ClosePalette $tool
 # Reopen and close a few times: nothing leaks, focus returns to the terminal.
 for($i=0;$i -lt 3;$i++){[Native]::Focus($h);$tool=OpenPalette;RawKey 27;Start-Sleep -Milliseconds 400;Check (@(Cards).Length -eq 0) "$theme Esc $i leaves no card"}
 Check ([Native]::GetForegroundWindow() -eq $h) "$theme terminal is foreground after Esc"
 if(!$classic){
  # A click on the card's rim falls through: the terminal activates and the
  # palette closes, as a click beside it always did.
  [Native]::Focus($h);$tool=OpenPalette;$card=@(Cards)[0]
  $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($card,[ref]$r)
  $g=Grow $tool $card
  $null=[Native]::SetCursorPos($r.left+$g-2,[int](($r.top+$r.bottom)/2));Start-Sleep -Milliseconds 150
  [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 600
  Check ([Native]::GetForegroundWindow() -eq $h) "$theme rim click activates the terminal, not the card"
  Check ((Palette) -eq [IntPtr]::Zero) "$theme rim click closes the palette"
  Check (@(Cards).Length -eq 0) "$theme rim click leaves no card"
  $null=[Native]::SetCursorPos(1000,700)
 }
 $null=$p.CloseMainWindow();Start-Sleep -Milliseconds 500;if(!$p.HasExited){$p.Kill()}
 $script:p=$null
}

$p=$null
try {
 if($classic){Start-Process 'C:\Windows\Resources\Ease of Access Themes\classic.theme';Start-Sleep -Seconds 8}
 $os=[Environment]::OSVersion.Version
 if($classic){Run 'classic' '' $true}
 elseif($os.Major -eq 6){Run 'basic' '' $true}
 else{Run 'dark' '' $true;Run 'light' "background = #fafafa`nforeground = #383a42`n" $false}
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_";throw} finally {if($p -and !$p.HasExited){$null=$p.CloseMainWindow();Start-Sleep -Milliseconds 300;if(!$p.HasExited){$p.Kill()}}
if($classic){Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8;$panel=[Native]::FindWindowEx([IntPtr]::Zero,[IntPtr]::Zero,'CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}}
}
