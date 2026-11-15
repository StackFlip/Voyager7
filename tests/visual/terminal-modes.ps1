# Windows PowerShell 2.0+, ASCII source. Choose cursor, screen, or sync.
param([string]$Mode = 'cursor')
$esc = [string][char]27
function Send([string]$Text) { [Console]::Write($Text) }
function Pause-Demo { [void](Read-Host 'Press Enter') }
try {
    switch ($Mode) {
        'cursor' {
            [Console]::WriteLine('DECSCUSR: 1/2 block, 3/4 underline, 5/6 bar; odd blink, even steady.')
            for ($shape = 1; $shape -le 6; $shape++) {
                Send ($esc + '[' + $shape + ' qShape ' + $shape + ': ')
                Pause-Demo
            }
        }
        'screen' {
            [Console]::WriteLine('Main screen sentinel: this must return after the alternate screen.')
            Pause-Demo
            Send ($esc + '[?1049h' + $esc + '[2J' + $esc + '[HAlternate screen: at least 60 columns x 12 rows.')
            Send ($esc + '[2;1HFIXED TOP: must never scroll' + $esc + '[10;1HFIXED BOTTOM: must never scroll')
            Send ($esc + '[3;9r' + $esc + '[3;1H')
            for ($n = 1; $n -le 12; $n++) {
                Send (("Region row {0:00}`r`n" -f $n))
                Start-Sleep -Milliseconds 150
            }
            Send ($esc + '[r' + $esc + '[11;1HOnly rows 3-9 scrolled; top/bottom stayed fixed.')
            Pause-Demo
        }
        'sync' {
            [Console]::WriteLine('OPTIONAL ?2026 sync: on should hide clearing; unsupported looks like off.')
            Pause-Demo
            Send ($esc + '[?1049h' + $esc + '[2J' + $esc + '[H')
            foreach ($phase in @('off', 'on')) {
                for ($frame = 1; $frame -le 6; $frame++) {
                    if ($phase -eq 'on') { Send ($esc + '[?2026h') }
                    Send ($esc + '[Hsync=' + $phase + ' frame=' + $frame + ': clearing...' + $esc + '[K')
                    Start-Sleep -Milliseconds 50
                    Send ($esc + '[Hsync=' + $phase + ' frame=' + $frame + ': COMPLETE    ' + $esc + '[K')
                    if ($phase -eq 'on') { Send ($esc + '[?2026l') }
                    Start-Sleep -Milliseconds 150
                }
                Send ($esc + '[3;1HCompare visibility of intermediate frames.')
                Pause-Demo
            }
        }
        default { throw 'Mode must be cursor, screen, or sync.' }
    }
} finally {
    Send ($esc + '[?2026l' + $esc + '[r' + $esc + '[0m' + $esc + '[0 q' + $esc + '[?25h' + $esc + '[?1049l')
}
