param([switch]$InspectorOnly)
$ErrorActionPreference='Stop'
$base='C:\v7\fixes'
$report="$base\report.txt"
Set-Content $report 'Step 6 fixes screenshots'
function Note($text) { Add-Content $report $text }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string key);
 [DllImport("uxtheme.dll")] public static extern bool IsAppThemed();
 [DllImport("uxtheme.dll")] public static extern IntPtr GetWindowTheme(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out Rect r);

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
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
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
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 public struct Rect { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent,IntPtr after,string c,string t);
 public static IntPtr Owned(string cls,int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++) { after=FindWindowExW(IntPtr.Zero,after,cls,null); if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after; }
  return IntPtr.Zero;
 }
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h,uint m,IntPtr n,StringBuilder text);
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
# Capture a window's screen rectangle (plus a margin) from the real desktop.
function Shot($name,$window,$margin) {
 $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($window,[ref]$r)
 $screen=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $x=[Math]::Max(0,$r.Left-$margin);$y=[Math]::Max(0,$r.Top-$margin)
 $w=[Math]::Min($screen.Width,$r.Right+$margin)-$x;$h=[Math]::Min($screen.Height,$r.Bottom+$margin)-$y
 $b=New-Object Drawing.Bitmap $w,$h;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($x,$y,0,0,(New-Object Drawing.Size $w,$h))
 $b.Save("$base\$name.png",[Drawing.Imaging.ImageFormat]::Png);$g.Dispose();$b.Dispose();Note "SHOT $name"
}
function Chord($window,$vk,$shift) {
 [Native]::Focus($window);Start-Sleep -Milliseconds 300
 [Native]::keybd_event(162,29,0,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,0,[UIntPtr]::Zero) }
 [Native]::keybd_event($vk,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100
 [Native]::keybd_event($vk,0,2,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,2,[UIntPtr]::Zero) }
 [Native]::keybd_event(162,29,2,[UIntPtr]::Zero);Start-Sleep -Seconds 3
}
# Each key is a virtual key and its scan code.
function Keys($window,$keys) { [Native]::Focus($window);Start-Sleep -Milliseconds 300; foreach ($k in $keys) { [Native]::keybd_event($k[0],$k[1],0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::keybd_event($k[0],$k[1],2,[UIntPtr]::Zero);Start-Sleep -Milliseconds 120 } }
function SelectKey($settings,$key) {
 $null=[Native]::FindString([Native]::GetDlgItem($settings,100),0x000c,[IntPtr]::Zero,$key)
 $list=[Native]::GetDlgItem($settings,101)
 $null=[Native]::SendMessage($list,0x0186,[IntPtr]::Zero,[IntPtr]::Zero)
 $null=[Native]::SendMessage($settings,0x0111,[IntPtr](101+65536),$list)
 $null=[Native]::FindString([Native]::GetDlgItem($settings,100),0x000c,[IntPtr]::Zero,'');Start-Sleep -Milliseconds 700
}

function Assert($ok,$text) { if(-not $ok){throw $text};Note "PASS $text" }
function Fit($parent,$id) {
 $p=New-Object Native+Rect;$c=New-Object Native+Rect;$null=[Native]::GetWindowRect($parent,[ref]$p);$null=[Native]::GetWindowRect([Native]::GetDlgItem($parent,$id),[ref]$c)
 Assert ($c.Left -ge $p.Left -and $c.Top -ge $p.Top -and $c.Right -le $p.Right -and $c.Bottom -le $p.Bottom) "control $id contained"
 return ($c.Right-$c.Left)
}
function ResizeCheck($window,$ids) {
 $null=[Native]::ShowWindow($window,9);$null=[Native]::SetWindowPos($window,[IntPtr]::Zero,10,10,850,560,0x14);Start-Sleep -Seconds 1
 $before=Fit $window $ids[0]
 $null=[Native]::ShowWindow($window,3);Start-Sleep -Seconds 2
 $after=Fit $window $ids[0]
 Note "resize width $before -> $after";Assert ($after -gt $before) 'resizing grows content'
 foreach($id in $ids) { $null=Fit $window $id }
}
function Launch($arguments) {
 $p=Start-Process "$base\voyager7.exe" -ArgumentList $arguments -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 5;$p.Refresh();return $p
}
$live=[int](Get-WmiObject Win32_OperatingSystem).BuildNumber -ge 17763
$processes=@()
try {
 $esc=[char]27
 $fixture="$esc[?2004h$esc[1;34mVoyager7$esc[0m fixes fixture`r`n$esc[38;2;255;95;95mRGB red$esc[0m  $esc[32mpalette green$esc[0m  $esc[4mplain underline$esc[0m`r`nC:\Users\Sal>"
 [IO.File]::WriteAllText("$base\fixture.vt",$fixture+[char]27+'[>4;2m')
 [IO.File]::WriteAllText("$base\update.vt","$esc[?1049h$esc[2J$esc[H$esc]0;Inspector demo$esc\$esc[38;2;255;95;95mR$esc[0m")
 [IO.File]::WriteAllText("$base\config","# Voyager7 fixes screenshots`r`nbackground = #282c34`r`nfont-size = 12`r`n")
 if (-not $InspectorOnly) {
 # 1. Configuration notice over the terminal.
 if ($live) { $p=Launch '--shell "cmd.exe /k echo Voyager7 configuration notice" --config C:\v7\fixes\config --warp' } else { $p=Launch '--replay C:\v7\fixes\fixture.vt --config C:\v7\fixes\config --warp' }
 $processes+=$p;$h=$p.MainWindowHandle
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,60,60,760,460,0x14)
 [IO.File]::WriteAllText("$base\config","# Voyager7 fixes screenshots`r`nbackground = #282c34`r`nfont-size = huge`r`ncursor-color = not-a-color`r`n")
 Chord $h 188 $true
 $notice=[Native]::Owned('Voyager7ConfigNotice',$p.Id)
 Note ("notice found: "+($notice -ne [IntPtr]::Zero)+"; terminal foreground: "+([Native]::GetForegroundWindow() -eq $h))
 Shot 'notice' $h 12
 $null=[Native]::PostMessage($notice,0x0010,[IntPtr]::Zero,[IntPtr]::Zero)
 [IO.File]::WriteAllText("$base\config","# Voyager7 fixes screenshots`r`nbackground = #282c34`r`nfont-size = 12`r`n")
 Chord $h 188 $true
 if($live) {
  [Windows.Forms.Clipboard]::SetText("echo paste protection probe`r`n")
  Chord $h 86 $true
  $prompt=[Native]::FindWindow('#32770','Voyager7 paste confirmation')
  Assert ($prompt -ne [IntPtr]::Zero) 'paste confirmation displayed'
  Assert ([Native]::GetWindowTheme([Native]::GetDlgItem($prompt,7)) -ne [IntPtr]::Zero) 'paste confirmation themed'
  Shot 'paste-confirmation' $prompt 0
  $null=[Native]::PostMessage($prompt,0x0111,[IntPtr]7,[IntPtr]::Zero);Start-Sleep -Seconds 1
 }
 # 2. Settings: scalar color, repeatable list, inline validation error.
 Chord $h 188 $false
 $settings=[Native]::Owned('Voyager7Settings',$p.Id);Note ("settings found: "+($settings -ne [IntPtr]::Zero))
 $null=[Native]::SetWindowPos($settings,[IntPtr]::Zero,40,30,0,0,0x15)
 ResizeCheck $settings @(101,100,1,2,107,108)
 Assert ([Native]::GetWindowTheme([Native]::GetDlgItem($settings,1)) -ne [IntPtr]::Zero) 'Settings button theme'
 SelectKey $settings 'background';ResizeCheck $settings @(103,102,106,1,2);Shot 'settings-maximized' $settings 0;[Native]::Focus([Native]::GetDlgItem($settings,101));Start-Sleep -Milliseconds 500;Shot 'settings-color' $settings 8
 SelectKey $settings 'background'
 $colorEdit=[Native]::GetDlgItem($settings,103)
 $null=[Native]::SendMessage($colorEdit,0x00b1,[IntPtr]::Zero,[IntPtr](-1))
 foreach($c in '282C34'.ToCharArray()){ $null=[Native]::SendMessage($colorEdit,0x0102,[IntPtr]([int]$c),[IntPtr]::Zero) }
 Assert (-not [Native]::IsWindowEnabled([Native]::GetDlgItem($settings,1))) 'equivalent color spelling stays clean'
 SelectKey $settings 'mouse-reporting';Assert ([Native]::GetWindowTheme([Native]::GetDlgItem($settings,104)) -ne [IntPtr]::Zero) 'Settings combo theme'
 SelectKey $settings 'palette';ResizeCheck $settings @(117,106);[Native]::Focus([Native]::GetDlgItem($settings,101));Start-Sleep -Milliseconds 500;Shot 'settings-palette' $settings 8
 SelectKey $settings 'keybind';[Native]::Focus([Native]::GetDlgItem($settings,101));Start-Sleep -Milliseconds 500;Shot 'settings-keybind' $settings 8
 SelectKey $settings 'font-size'
 $edit=[Native]::GetDlgItem($settings,103);$null=[Native]::SendMessage($edit,0x00b1,[IntPtr]::Zero,[IntPtr](-1))
 foreach ($c in 'huge'.ToCharArray()) { $null=[Native]::SendMessage($edit,0x0102,[IntPtr]([int]$c),[IntPtr]::Zero) }
 $null=[Native]::SendMessage($settings,0x0111,[IntPtr]1,[IntPtr]::Zero);Start-Sleep -Seconds 1
 [Native]::Focus($edit);Start-Sleep -Milliseconds 500;Shot 'settings-error' $settings 8
 # Return the value so closing does not prompt.
 $null=[Native]::SendMessage($edit,0x00b1,[IntPtr]::Zero,[IntPtr](-1));foreach ($c in '12'.ToCharArray()) { $null=[Native]::SendMessage($edit,0x0102,[IntPtr]([int]$c),[IntPtr]::Zero) }
 Assert (-not [Native]::IsWindowEnabled([Native]::GetDlgItem($settings,1))) 'reverting original disables Apply'
 Shot 'themed-buttons' ([Native]::GetDlgItem($settings,2)) 6
 $null=[Native]::PostMessage($settings,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 $null=$p.CloseMainWindow();$null=$p.WaitForExit(15000)
 }
 # 3. Inspector over a replay with RGB and palette colors.
 $p=Launch '--replay C:\v7\fixes\fixture.vt --diag-vt C:\v7\fixes\update.vt --diag-file C:\v7\fixes\diag --warp';$processes+=$p;$h=$p.MainWindowHandle
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,20,20,560,300,0x14)
 Chord $h 73 $true
 $inspector=[Native]::Owned('Voyager7Inspector',$p.Id);Note ("inspector found: "+($inspector -ne [IntPtr]::Zero))
 $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,40,40,0,0,0x15)
 $nav=[Native]::GetDlgItem($inspector,100)
 function Panel($index,$name) { $null=[Native]::SendMessage($nav,0x0186,[IntPtr]$index,[IntPtr]::Zero);$null=[Native]::SendMessage($inspector,0x0111,[IntPtr](100+65536),$nav);Start-Sleep -Seconds 2;[Native]::Focus($inspector);[Native]::Focus($nav);Start-Sleep -Milliseconds 400;Shot $name $inspector 8 }
 ResizeCheck $inspector @(101,100,110,111)
 Panel 0 'inspector-screen'
 $order=@();for($i=0;$i -lt 7;$i++){$t=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($nav,0x0189,[IntPtr]$i,$t);$order+=$t.ToString()}
 Assert (($order -join '|') -eq 'Screen|Backend|Modes|Keyboard|Terminal I/O|Cells|Surface Info') 'W44 exact panel order'
 Shot 'inspector-nav' $inspector 8
 # Real list-box keyboard navigation still follows the new order.
 $null=[Native]::PostMessage($nav,0x0100,[IntPtr]40,[IntPtr]::Zero);Start-Sleep -Milliseconds 500
 Assert ([Native]::SendMessage($nav,0x0188,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 1) 'W44 keyboard navigation'
 Panel 0 'inspector-screen'
 $content=[Native]::GetDlgItem($inspector,101)
 $count=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
 $rows=@();for($i=0;$i -lt $count;$i++){$t=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($content,0x0189,[IntPtr]$i,$t);$rows+=$t.ToString()}
 $all=$rows -join "`n";Note $all
 Assert ($all.Contains("Xterm modify keys`tMode 2")) 'W44 modifyOtherKeys mode 2'
 foreach($field in @('Memory size','VM pages','Unique styles','Grapheme entries','Capacity columns','Capacity rows','Capacity unique styles','Capacity grapheme bytes','Size columns','Size rows','Screen page memory limit')) {
  Assert ($all -match ([regex]::Escape($field)+"`t[0-9]+")) ("W44 real "+$field)
 }
 Assert ($all -match "Viewport location`t(active|top|pin)") 'W44 viewport location'
 foreach($section in @('Keyboard','Active Page')) {
  $index=[Array]::IndexOf($rows,$section)
  $null=[Native]::SendMessage($content,0x0197,[IntPtr]$index,[IntPtr]::Zero);Start-Sleep -Milliseconds 500
  Shot ('inspector-screen-'+($section -replace ' ','-').ToLower()) $inspector 8
 }
 Panel 2 'inspector-modes'
 $content=[Native]::GetDlgItem($inspector,101);$count=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$found=$false
 for($i=0;$i -lt $count;$i++){ $text=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($content,0x0189,[IntPtr]$i,$text);if($text.ToString() -match '\?2004\s+On'){$found=$true} }
 Assert $found 'Modes reports ?2004 On'
 Panel 6 'inspector-surface'
 $rows=@();$count=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
 for($i=0;$i -lt $count;$i++){$t=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($content,0x0189,[IntPtr]$i,$t);$rows+=$t.ToString()}
 Assert (($rows -join "`n").Contains("Buttons`tNo buttons pressed")) 'W44 human button wording'
 Note ($rows -join "`n")
 # Expose the terminal beside Inspector and move the actual desktop cursor.
 $null=[Native]::ShowWindow($inspector,9)
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,10,30,490,520,0x14)
 $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,510,20,740,650,0x14)
 [Native]::Focus($inspector);Start-Sleep -Seconds 2
 function PointerAt($window,$x,$y) { $point=New-Object Native+Point;$point.X=$x;$point.Y=$y;if($window -eq $h){$point.Y += [Native]::GetProp($h,"V7TabHeight").ToInt32()};$null=[Native]::ClientToScreen($window,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y);Start-Sleep -Milliseconds 700 }
 function Counter($index) { return [Native]::SendMessage($inspector,0x8044,[IntPtr]$index,[IntPtr]::Zero).ToInt64() }
 function RowText($index) { $t=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($content,0x0189,[IntPtr]$index,$t);return $t.ToString() }
 $hoverGrid=($rows | ForEach-Object -Begin {$i=0} -Process {if($_.StartsWith("Hover grid`t")){$i};$i++})
 $hoverPoint=($rows | ForEach-Object -Begin {$i=0} -Process {if($_.StartsWith("Hover point`t")){$i};$i++})
 # Keep a non-hover row selected to prove refresh does not lose selection.
 $null=[Native]::SendMessage($content,0x0186,[IntPtr]1,[IntPtr]::Zero)
 PointerAt $h 3 3
 Assert ((RowText $hoverPoint).Contains('3, 3 px')) 'W44 hover from terminal client mouse move'
 $edits=Counter 0;$rects=Counter 1;$draws=Counter 3
 PointerAt $h 4 4
 $editDelta=(Counter 0)-$edits;$rectDelta=(Counter 1)-$rects;$drawDelta=(Counter 3)-$draws;$mask=Counter 2
 Note "Hover refresh row edits=$editDelta invalidated rects=$rectDelta drawn rows=$drawDelta mask=$mask"
 Assert ($editDelta -ge 1 -and $editDelta -le 2) 'W44 only hover values updated'
 Assert ($rectDelta -ge 1 -and $rectDelta -le 2) 'W44 only hover rectangles invalidated'
 Assert ($drawDelta -ge 1 -and $drawDelta -le 2) 'W44 only changed rows painted without full-panel refresh'
 $allowed=([long][Math]::Pow(2,$hoverGrid)) -bor ([long][Math]::Pow(2,$hoverPoint))
 Assert (($mask -band (-bnot $allowed)) -eq 0) 'W44 damage mask contains only hover rows'
 Assert ([Native]::SendMessage($content,0x0188,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 1) 'W44 row selection survives value refresh'
 Shot 'inspector-hover-terminal' $inspector 8
 PointerAt $inspector 20 40
 Assert ((RowText $hoverPoint).Contains('Not over terminal')) 'W44 terminal leave clears hover'
 $edits=Counter 0;$rects=Counter 1;$draws=Counter 3
 PointerAt $inspector 30 50
 Assert ((Counter 0) -eq $edits -and (Counter 1) -eq $rects -and (Counter 3) -eq $draws) 'W44 Inspector mouse movement causes no Surface refresh or repaint'
 Shot 'inspector-hover-left' $inspector 8
 $null=[Native]::ShowWindow($inspector,3);Start-Sleep -Seconds 1
 Panel 6 'inspector-surface'
 $text=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($content,0x0189,[IntPtr]1,$text)
 $client=New-Object Native+Rect;$null=[Native]::GetClientRect($h,[ref]$client)
 Assert ($text.ToString() -match ('Screen size\s+'+[string]$client.Right+'.+'+[string]($client.Bottom-[Native]::GetProp($h,'V7TabHeight').ToInt32())+' px')) 'Surface dimensions match terminal client'
 Panel 0 'inspector-screen'
 $null=[Native]::PostMessage($h,0x0201,[IntPtr]1,[IntPtr](5+(28+[Native]::GetProp($h,'V7TabHeight').ToInt32())*65536));$null=[Native]::PostMessage($h,0x0202,[IntPtr]::Zero,[IntPtr](5+(28+[Native]::GetProp($h,'V7TabHeight').ToInt32())*65536));Start-Sleep -Seconds 1
 Panel 5 'inspector-cell'
 Panel 6 'inspector-surface'
 Keys $h @(@(88,0x2d),@(89,0x15))
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Panel 3 'inspector-keyboard'
 $before=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$edits=Counter 0
 $null=[Native]::SendMessage($content,0x0186,[IntPtr]::Zero,[IntPtr]::Zero)
 $top=[Native]::SendMessage($content,0x018e,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
 Keys $h @(@(90,0x2c),@(87,0x11));Start-Sleep -Seconds 1
 $added=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()-$before
 Assert ($added -gt 0 -and ((Counter 0)-$edits) -eq $added) 'W44 Keyboard appends only new rows'
 Assert ([Native]::SendMessage($content,0x0188,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 0) 'W44 Keyboard selection preserved'
 Assert ([Native]::SendMessage($content,0x018e,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq $top) 'W44 Keyboard scroll preserved'
 Assert ([Native]::GetWindowTheme([Native]::GetDlgItem($inspector,102)) -ne [IntPtr]::Zero) 'Inspector checkbox theme'
 Panel 4 'inspector-io'
 $before=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$edits=Counter 0
 $null=[Native]::SendMessage($content,0x0186,[IntPtr]::Zero,[IntPtr]::Zero)
 $top=[Native]::SendMessage($content,0x018e,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 $added=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()-$before
 Assert ($added -gt 0 -and ((Counter 0)-$edits) -le ($added+1)) 'W44 Terminal I/O appends incremental rows'
 Assert ([Native]::SendMessage($content,0x0188,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 0) 'W44 Terminal I/O selection preserved'
 Assert ([Native]::SendMessage($content,0x018e,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq $top) 'W44 Terminal I/O scroll preserved'
 Panel 1 'inspector-backend'
 $null=$p.CloseMainWindow();$null=$p.WaitForExit(15000)
 if ($live) {
  $p=Launch '--shell "cmd.exe /k echo Voyager7 Inspector live session" --warp';$processes+=$p;$h=$p.MainWindowHandle
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,20,20,560,300,0x14)
  Chord $h 73 $true
  $inspector=[Native]::Owned('Voyager7Inspector',$p.Id);$nav=[Native]::GetDlgItem($inspector,100)
  $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,40,40,0,0,0x15)
  Keys $h @(@(68,0x20),@(73,0x17),@(82,0x13),@(13,0x1c))
  Start-Sleep -Seconds 2
  Panel 3 'inspector-keyboard-live'
  Panel 4 'inspector-io-live'
  Panel 1 'inspector-backend-live'
  $null=$p.CloseMainWindow();$null=$p.WaitForExit(15000)
 }
 Note 'RESULT DONE'
} catch { Note $_;Note 'RESULT FAIL' } finally {
 foreach ($q in $processes) { if (!$q.HasExited) { $q.Kill();$null=$q.WaitForExit(5000) } }
 Set-Content "$base\done.txt" 'DONE'
}
