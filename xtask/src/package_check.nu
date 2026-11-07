let base = 'C:\v7\package'
$env.PATH = ($env.PATH | prepend 'C:\v7\package\installed' | prepend 'C:\v7\package\git\usr\bin')
let resolution = (^v7-resolve | complete)
if $resolution.exit_code != 0 { error make {msg: 'resolver probe failed'} }
$resolution.stdout | save -f C:\v7\package\nu-resolution.txt
which voyager7 | to nuon | save -f C:\v7\package\nu-which.txt
^voyager7 +version out> C:\v7\package\nu-version.txt
if $env.LAST_EXIT_CODE != 0 { error make {msg: 'version failed'} }
^voyager7 +help out> C:\v7\package\nu-help.txt
if $env.LAST_EXIT_CODE != 0 { error make {msg: 'help failed'} }
let unsupported = (^voyager7 +list-themes | complete)
if $unsupported.exit_code != 1 { error make {msg: 'unsupported status failed'} }
^voyager7 +version | ^head -n 1 | save -f C:\v7\package\nu-pipe.txt
^timeout 10 voyager7 +boo out> C:\v7\package\nu-boo.txt
if $env.LAST_EXIT_CODE != 0 { error make {msg: 'finite boo failed'} }
^timeout 10 voyager7 +boo | ^head -n 1 | save -f C:\v7\package\nu-boo-head.txt
^voyager7 +version
if $env.LAST_EXIT_CODE != 0 { error make {msg: 'terminal version failed'} }
^voyager7 +help
if $env.LAST_EXIT_CODE != 0 { error make {msg: 'terminal help failed'} }
'PASS Nushell version/help/status/redirection/head/finite-boo' | save -f C:\v7\package\nu.log
