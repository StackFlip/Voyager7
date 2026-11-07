# Run inside nix develop after building the Windows release binary.
# Every guest operation uses the VM lock; no desktop access.
set -eu
ziglib=$(zig env | sed -n 's/.*.lib_dir = "\(.*\)",/\1/p')
zig cc -isystem "$ziglib/libc/include/any-windows-any" -target x86_64-windows.win7-gnu -Os -nostdlib -Wl,--entry,mainCRTStartup -Wl,--subsystem,windows scripts/boo-console-check.c -lkernel32 -o build/boo-console-check.exe
for vm in win7 win10; do
 export WIN7VM_DOMAIN=$vm
 flock build/vm.lock python3 scripts/win7vm.py push target/x86_64-pc-windows-gnu/release/voyager7.exe 'C:\v7\boo-after.exe'
 flock build/vm.lock python3 scripts/win7vm.py push build/boo-console-check.exe 'C:\v7\boo-console-check.exe'
 flock build/vm.lock python3 scripts/win7vm.py exec 'C:\v7\boo-console-check.exe' --timeout 30
 echo "$vm: console cells, centered margins, resize, Esc/Ctrl+C/Break restoration passed"
done
export WIN7VM_DOMAIN=win10
flock build/vm.lock python3 scripts/win7vm.py exec 'C:\v7\boo-after.exe --conpty-smoke --boo-screen' --timeout 30
for provider in bundled system; do
 for cols in 120 110; do
  for suffix in .bin -before.txt -playing.txt -after.txt; do
   flock build/vm.lock python3 scripts/win7vm.py pull "C:\v7\boo-screen-$provider-$cols$suffix" "build/boo-screen-$provider-$cols$suffix"
  done
 done
done
python3 scripts/check-boo-screen.py
