#!/usr/bin/env bash
# Dynamic 24-bit ramps; Bash + awk, including Git Bash. No terminal queries.
set -eu
width=${1:-$(tput cols 2>/dev/null || printf '80')}
case $width in ''|*[!0-9]*) printf 'Usage: bash truecolor.sh [width 2..1000]\n' >&2; exit 2;; esac
if [ "$width" -lt 2 ] || [ "$width" -gt 1000 ]; then exit 2; fi
trap 'printf "\033[0m"' EXIT
printf '24-bit ramps: gray, red, green, blue, HSV. Resize and rerun.\n'
awk -v w="$width" 'BEGIN {
  e=sprintf("%c",27)
  for (row=0; row<5; row++) {
    for (x=0; x<w; x++) {
      t=x/(w-1); r=0; g=0; b=0
      if(row==0) {r=t;g=t;b=t}
      if(row==1) r=t
      if(row==2) g=t
      if(row==3) b=t
      if(row==4) {
        h=t*6; s=int(h); f=h-s; if(s==6)s=0
        if(s==0){r=1;g=f} if(s==1){r=1-f;g=1}
        if(s==2){g=1;b=f} if(s==3){g=1-f;b=1}
        if(s==4){r=f;b=1} if(s==5){r=1;b=1-f}
      }
      printf "%s[48;2;%d;%d;%dm ",e,int(r*255+0.5),int(g*255+0.5),int(b*255+0.5)
    }
    printf "%s[0m\n",e
  }
}'
