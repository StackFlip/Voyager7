let limiter = 'C:\v7\package\git\usr\bin\timeout.exe'
$env.PATH = ($env.PATH | prepend 'C:\v7\package\installed' | prepend 'C:\v7\package\git\usr\bin')
let resolution = (^v7-resolve | complete)
if $resolution.exit_code != 0 { error make {msg: 'resolver probe failed'} }
$resolution.stdout | save -f C:\v7\package\nu-resolution.txt
which voyager7 | to nuon | save -f C:\v7\package\nu-which.txt
let version = (^voyager7 +version | complete)
if $version.exit_code != 0 { error make {msg: 'version status failed'} }
^voyager7 +version out> C:\v7\package\nu-version.txt
^voyager7 +help out> C:\v7\package\nu-help.txt
let unsupported = (^voyager7 +list-themes | complete)
if $unsupported.exit_code != 1 { error make {msg: 'unsupported status failed'} }
^voyager7 +version | ^head -n 1 | save -f C:\v7\package\nu-pipe.txt
^$limiter 10 voyager7 +boo out> C:\v7\package\nu-boo.txt
let short = (do -i { ^$limiter 10 voyager7 +boo | ^head -n 1 } | complete)
$short.stdout | save -f C:\v7\package\nu-boo-head.txt
^voyager7 +version
^voyager7 +help
'PASS Nushell version/help/status/redirection/head/finite-boo' | save -f C:\v7\package\nu.log
