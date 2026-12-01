# Screenshots

Images for the Introduction page of the documentation site. They are taken in a
Windows 10 and Windows 7 VMs with the real Windows themes. Use PNG, at most about 1200 px wide.

The gallery is in [introduction.md](../introduction.md). The Aero pair was taken in
VirtualBox (`VBoxManage controlvm win7 screenshotpng`, the guest screen at its own size).

| File | Shows |
| --- | --- |
| `win10-no-tabs.png` | Windows 10: cmd, one tab, `window-show-tab-bar = auto` (no tab bar). |
| `win10-tabs.png` | Windows 10: cmd, `window-show-tab-bar = always` (the default). |
| `win7-aero-no-tabs.png` | Windows 7, Aero theme: cmd, one tab, `window-show-tab-bar = auto` (no tab bar). |
| `win7-aero-tabs.png` | Windows 7, Aero theme: cmd, `window-show-tab-bar = always` (the default). |
| `win7-basic-no-tabs.png` | Windows 7, Windows 7 Basic theme: cmd, one tab, `window-show-tab-bar = auto` (no tab bar). |
| `win7-basic-tabs.png` | Windows 7, Windows 7 Basic theme: cmd, `window-show-tab-bar = always` (the default). |
| `win7-classic-no-tabs.png` | Windows 7, Windows Classic theme: cmd, one tab, `window-show-tab-bar = auto` (no tab bar). |
| `win7-classic-tabs.png` | Windows 7, Windows Classic theme: cmd, `window-show-tab-bar = always` (the default). |

Each is cropped to the window frame; Windows 7 Basic's rounded top corners are transparent.

## Pictures of Voyager7 in use

Windows 7 Basic, cropped the same way. The first six are under "In use" on the
Introduction page.

| File | Shows | Used on |
| --- | --- | --- |
| `demo-nushell.png` | Nushell's welcome and `ls` | Introduction |
| `demo-arabic.png` | Nushell `open UDHR_Arabic.txt`: Arabic, right to left | Introduction |
| `demo-splits.png` | Four tabs; the active one split three ways (nu, cmd, Windows PowerShell) | Introduction, [Splits](../splits.md) |
| `demo-kitty.png` | `demo.bat kitty-graphics` | Introduction, [Kitty graphics](../kitty-graphics.md) |
| `demo-truecolor.png` | `demo.bat truecolor` | Introduction |
| `demo-nostalgia.png` | conhost and Voyager7 (`v7-nostalgia = true`, ANAKRON 8x12) side by side | Introduction |
| `demo-themes.png` | `voyager7 +list-themes` previewing Unikitty | [Configuration](../configuration.md) |
| `demo-quick-terminal.png` | The quick terminal over the desktop (top of a 1600x900 screen, scaled to 1200 px) | [Quick terminal](../quick-terminal.md) |
| `demo-settings.png` | Settings, All settings | [Configuration](../configuration.md) |
| `demo-settings-profiles.png` | Settings, Profiles | [Shell profiles](../shell-profiles.md) |

The demos are `tests/visual/demo.bat`, `demo.ps1` and `demo.sh`.

## Link preview

`social-card.png` (1200x630) is the picture chat apps and social sites show for links to
the site (Open Graph tags in `theme/head.hbs`). It is the Aero tabs screenshot on a dark card.
