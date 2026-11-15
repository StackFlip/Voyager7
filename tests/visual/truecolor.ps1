# Windows PowerShell 2.0+, ASCII source; [char]27 works on Win7.
param([int]$Width = 0)
$esc = [string][char]27
if ($Width -eq 0) {
    try { $Width = $Host.UI.RawUI.WindowSize.Width } catch { $Width = 80 }
}
if ($Width -lt 2 -or $Width -gt 1000) { throw 'Width must be 2..1000.' }
try {
    [Console]::WriteLine('24-bit ramps: gray, red, green, blue, HSV. Resize and rerun.')
    for ($row = 0; $row -lt 5; $row++) {
        $line = New-Object System.Text.StringBuilder
        for ($x = 0; $x -lt $Width; $x++) {
            $t = $x / [double]($Width - 1)
            $r = 0.0; $g = 0.0; $b = 0.0
            if ($row -eq 0) { $r = $t; $g = $t; $b = $t }
            if ($row -eq 1) { $r = $t }
            if ($row -eq 2) { $g = $t }
            if ($row -eq 3) { $b = $t }
            if ($row -eq 4) {
                $h = $t * 6; $s = [int][Math]::Floor($h); $f = $h - $s
                if ($s -eq 6) { $s = 0 }
                switch ($s) {
                    0 { $r = 1; $g = $f }
                    1 { $r = 1-$f; $g = 1 }
                    2 { $g = 1; $b = $f }
                    3 { $g = 1-$f; $b = 1 }
                    4 { $r = $f; $b = 1 }
                    5 { $r = 1; $b = 1-$f }
                }
            }
            $ri = [int][Math]::Floor($r*255+0.5)
            $gi = [int][Math]::Floor($g*255+0.5)
            $bi = [int][Math]::Floor($b*255+0.5)
            [void]$line.Append(("{0}[48;2;{1};{2};{3}m " -f $esc,$ri,$gi,$bi))
        }
        [Console]::WriteLine($line.ToString() + $esc + '[0m')
    }
} finally { [Console]::Write($esc + '[0m') }
