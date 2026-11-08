$ErrorActionPreference='Stop'
$base='C:\v7\w59'
$classic=$false
$report="$base\acceptance.txt"
Set-Content $report 'W59 repaint and palette'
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

 [DllImport("kernel32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetModuleHandle(string name);
 [DllImport("kernel32.dll",CharSet=CharSet.Ansi)] public static extern IntPtr GetProcAddress(IntPtr module,string name);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr RemoveProp(IntPtr h,string name);
 [StructLayout(LayoutKind.Sequential)] public struct MenuInfo { public int size; public uint flags; public IntPtr active,focus,capture,owner,move,caret; public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref MenuInfo info);
 public static MenuInfo Gui(IntPtr h){MenuInfo info=new MenuInfo();info.size=Marshal.SizeOf(typeof(MenuInfo));GetGUIThreadInfo(GetWindowThreadProcessId(h,IntPtr.Zero),ref info);return info;}

 [DllImport("user32.dll")] public static extern IntPtr GetMenu(IntPtr h);

 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }

 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
 public static IntPtr[] Windows(int process) { return Tools(process,"Voyager7Window"); }
 public static IntPtr[] Tools(int process,string kind) {
  System.Collections.Generic.List<IntPtr> found=new System.Collections.Generic.List<IntPtr>();IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,kind,null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)found.Add(after);}return found.ToArray();
 }

 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);

 [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access,bool inherit,int id);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
 [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr handle,out uint code);
 public static uint ExitCode(IntPtr handle) {uint code;return GetExitCodeProcess(handle,out code)?code:uint.MaxValue;}

 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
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
 [Native]::Focus($h);Start-Sleep -Milliseconds 300
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
function Key($vk,$mods) {
 if((Prop 'Height') -gt 0){for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}}
 [Native]::Focus($h)
 for($focusWait=0;$focusWait -lt 50;$focusWait++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20}
 if([Native]::GetForegroundWindow() -ne $h){throw 'keyboard target is not foreground'}
 Start-Sleep -Milliseconds 50
 foreach($m in $mods) {[Native]::InjectKey($m,$false)}
 Start-Sleep -Milliseconds 50
 [Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$true)
 [array]::Reverse($mods);foreach($m in $mods) {[Native]::InjectKey($m,$true)}
 Start-Sleep -Milliseconds 400
}
function Prop($name) { [Native]::GetProp($h,"V7Tab$name").ToInt64() }
function Active($id) { for($wait=0;$wait -lt 50;$wait++){if((Prop 'Active') -eq (($id-0x2000)/2+1)){return $true};Start-Sleep -Milliseconds 100};return $false }
function Button($id) {
 if((Prop 'Height') -eq 0) { return [IntPtr]::Zero }
 if($id -eq 0x3000 -or (($id-0x2000)/2) -lt (Prop 'Count')) {return $h};return [IntPtr]::Zero
}
function Click($id) {
 for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}
 $expected=Prop 'Count';if($id -eq 0x3000){$expected++}elseif(($id%2) -eq 1){$expected--}
 $point=New-Object Native+Point;$point.Y=16;$pitch=Prop 'Pitch'
 if($id -eq 0x3000){$point.X=(Prop 'Count')*$pitch+14}
 elseif(($id%2) -eq 1){$point.X=([int](($id-0x2001)/2)+1)*$pitch-19}
 else{$point.X=[int](($id-0x2000)/2)*$pitch+10}
 $null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y);Start-Sleep -Milliseconds 150
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 for($wait=0;$wait -lt 50;$wait++){if((Prop 'Count') -eq $expected){break};Start-Sleep -Milliseconds 100}
}
function Text($w) { $b=New-Object Text.StringBuilder 1024;$null=[Native]::GetWindowText($w,$b,1024);$b.ToString() }
function Content {
 $list=[Native]::GetDlgItem($inspector,101);$count=[Native]::SendMessage($list,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$rows=@()
 for ($i=0;$i -lt $count;$i++) { $n=[Native]::SendMessage($list,0x018a,[IntPtr]$i,[IntPtr]::Zero).ToInt32();$s=New-Object Text.StringBuilder ($n+1);$null=[Native]::ReadText($list,0x0189,[IntPtr]$i,$s);$rows+=$s.ToString() }
 return ($rows -join "`n")
}
function Capture { $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 500
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2;[IO.File]::ReadAllText("$base\diag.screen.txt") }

function RawKey($key) {[Native]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[Native]::InjectKey($key,$true);Start-Sleep -Milliseconds 300}
function Shot($name) {
 Start-Sleep -Milliseconds 300
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
function Command($index) {$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+$index),[IntPtr]::Zero);Start-Sleep -Milliseconds 600}
# W56: the palette has its own captionless class; About keeps Voyager7AppTool.
function Tool { $all=@([Native]::Tools($p.Id,'Voyager7Palette'))+@([Native]::Tools($p.Id,'Voyager7AppTool'));if($all.Length -gt 0){return $all[0]};return [IntPtr]::Zero }
function MenuLabel($index) {
 $popup=[Native]::FindWindow('#32768',$null)
 $menu=[Native]::SendMessage($popup,0x1e1,[IntPtr]::Zero,[IntPtr]::Zero)
 $text=New-Object Text.StringBuilder 256
 $null=[Native]::GetMenuString($menu,(0x4000+$index),$text,256,0)
 return $text.ToString()
}
function OpenMenu {Key 121 @(16);Check ((([Native]::Gui($h)).flags -band 4) -ne 0) 'keyboard app menu opens'}

Add-Type -ReferencedAssemblies System.Drawing,System.Windows.Forms @'
public class Frames {
 public static System.Drawing.Bitmap sheet;
 public static System.Threading.Thread thread;
 public static void Start(){sheet=new System.Drawing.Bitmap(4800,3600);thread=new System.Threading.Thread(Run);thread.Start();}
 static void Run(){using(System.Drawing.Graphics g=System.Drawing.Graphics.FromImage(sheet)){for(int i=0;i<36;i++){using(System.Drawing.Bitmap b=new System.Drawing.Bitmap(800,600)){using(System.Drawing.Graphics d=System.Drawing.Graphics.FromImage(b)){d.CopyFromScreen(60,60,0,0,new System.Drawing.Size(800,600));}g.DrawImageUnscaled(b,(i%6)*800,(i/6)*600);}System.Threading.Thread.Sleep(25);}}}
 public static void Save(string path){thread.Join();sheet.Save(path);sheet.Dispose();}
 [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool RedrawWindow(System.IntPtr h,System.IntPtr r,System.IntPtr region,uint flags);
 [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr GetDC(System.IntPtr h);
 [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern int ReleaseDC(System.IntPtr h,System.IntPtr dc);
 public static int Magenta(){int count=0;using(System.Drawing.Bitmap b=new System.Drawing.Bitmap(800,600)){using(System.Drawing.Graphics g=System.Drawing.Graphics.FromImage(b)){g.CopyFromScreen(60,60,0,0,new System.Drawing.Size(800,600));}for(int y=0;y<600;y++)for(int x=0;x<800;x++){System.Drawing.Color c=b.GetPixel(x,y);if(c.R>240 && c.B>240 && c.G<20)count++;}}return count;}
 public static void Damage(System.IntPtr h){System.IntPtr dc=GetDC(h);using(System.Drawing.Graphics g=System.Drawing.Graphics.FromHdc(dc)){g.FillRectangle(System.Drawing.Brushes.Magenta,20,5,300,22);}ReleaseDC(h,dc);RedrawWindow(h,System.IntPtr.Zero,System.IntPtr.Zero,0x101);}
}
'@
function Screen($name) {
 $b=New-Object Drawing.Bitmap 800,600;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen(60,60,0,0,(New-Object Drawing.Size 800,600));$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
$p=$null
try {
 if($classic){Start-Process 'C:\Windows\Resources\Ease of Access Themes\classic.theme';Start-Sleep -Seconds 8}
 [IO.File]::WriteAllText("$base\config", "window-show-tab-bar=always`ncursor-style-blink=false`n")
 foreach($export in @('CreatePseudoConsole','ClearPseudoConsole','ConptyClearPseudoConsole')){Report "EXPORT kernel32 $export=$([Native]::GetProcAddress([Native]::GetModuleHandle('kernel32.dll'),$export))"}
 [IO.File]::WriteAllText("$base\marker.vt", "W59_SESSION_SURVIVES")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W59 --config $base\config --warp --diag-file $base\diag --diag-vt $base\marker.vt --gpu-loss-on-diagnostic --diag-capture" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 2
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Windows($p.Id)).Length -gt 0){break};Start-Sleep -Milliseconds 100}
 $h=([Native]::Windows($p.Id))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,60,60,800,600,0);[Native]::Focus($h);Start-Sleep -Seconds 1
 [Frames]::Start();Key 80 @(17,16);[Frames]::Save("$base\open.png")
 $tool=Tool;$edit=[Native]::GetDlgItem($tool,10);$list=[Native]::GetDlgItem($tool,11)
 [Frames]::Start()
 foreach($s in @('t','ta','tab','tabs','tab','ta','t','')){$null=[Native]::FindString($edit,0xc,[IntPtr]::Zero,$s);Start-Sleep -Milliseconds 60}
 [Frames]::Save("$base\type.png")
 [Frames]::Start()
 for($i=0;$i -lt 24;$i++){$null=[Native]::PostMessage($list,0x100,[IntPtr]40,[IntPtr]::Zero);Start-Sleep -Milliseconds 30}
 [Frames]::Save("$base\scroll.png")
 $null=[Native]::PostMessage($tool,0x10,[IntPtr]::Zero,[IntPtr]::Zero);[Native]::Focus($h);Start-Sleep -Seconds 1
 $null=[Native]::PostMessage($h,0x111,[IntPtr]0x400c,[IntPtr]::Zero);Start-Sleep -Milliseconds 600
 $inspector=[Native]::Settings($p.Id)
 Check ($inspector -ne [IntPtr]::Zero) 'Inspector for native drag'
 $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,200,180,560,400,0)
 $null=[Native]::SetCursorPos(300,190);Start-Sleep -Milliseconds 300
 [Frames]::Start();[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 for($i=0;$i -lt 10;$i++){$null=[Native]::SetCursorPos((300+$i*30),(190+$i*12));Start-Sleep -Milliseconds 60}
 [Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);[Frames]::Save("$base\drag.png")
 $null=[Native]::PostMessage($inspector,0x10,[IntPtr]::Zero,[IntPtr]::Zero);[Native]::Focus($h);Start-Sleep -Milliseconds 500
 Screen 'clean';[Frames]::Damage($h);Start-Sleep -Milliseconds 500;Screen 'synchronous-paint';$stale=[Frames]::Magenta();Report "REPAINT stale-magenta=$stale"
 # An actual independent opaque window repeatedly uncovers the strip and Surface.
 $cover=New-Object Windows.Forms.Form;$cover.Text='W59 cover';$cover.Size=New-Object Drawing.Size 350,400;$cover.Show()
 for($i=0;$i -lt 8;$i++){$cover.Location=New-Object Drawing.Point (80+$i*50),75;Start-Sleep -Milliseconds 60}
 $cover.Close();$cover.Dispose();[Native]::Focus($h);Start-Sleep -Seconds 1;Screen 'uncovered'
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,-350,60,800,600,0);Start-Sleep -Milliseconds 400
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,60,60,800,600,0);Start-Sleep -Seconds 1;Screen 'offscreen-return'
 Key 80 @(17,16);$tool=Tool;$edit=[Native]::GetDlgItem($tool,10);$list=[Native]::GetDlgItem($tool,11)
 foreach($query in @('zzzz-no-match','new tab','NEW TAB','')) {
  $null=[Native]::FindString($edit,0xc,[IntPtr]::Zero,$query)
  $count=[Native]::SendMessage($list,0x18b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
  if($query -eq 'zzzz-no-match'){Check ($count -eq 0) 'empty filter'}elseif($query -ne ''){Check ($count -eq 1) 'single filter'}else{Check ($count -gt 10) 'restored full list'}
 }
 $null=[Native]::PostMessage($tool,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 100
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 500
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 $p.Refresh();Check (!$p.HasExited) 'alive after injected device loss'
 $gpu=[IO.File]::ReadAllText("$base\diag.gpu.txt");Report $gpu
 Check ($gpu.Contains('D3D loss') -and $gpu.Contains('D3D recreate')) 'GPU loss exercised and recreated'
 Check ([IO.File]::ReadAllText("$base\diag.screen.txt").Contains('W59_SESSION_SURVIVES')) 'VT state survives device loss'
 Screen 'recovered'
 Check ($stale -eq 0) 'synchronous strip paint restores damaged pixels'
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_";throw} finally {if($p -and !$p.HasExited){$null=$p.CloseMainWindow();Start-Sleep -Milliseconds 300;if(!$p.HasExited){$p.Kill()}}
if($classic){Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8;$panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}}
}
