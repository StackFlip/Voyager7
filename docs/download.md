# Download and install

Voyager7 runs on 64-bit Windows 7 SP1 and later (including Windows 10 and Windows 11).

<div class="v7-download">
<div class="v7-actions">
<a class="v7-btn v7-btn-primary" href="https://github.com/StackFlip/Voyager7/releases/latest/download/Voyager7-Setup.exe">
<svg class="v7-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M8 1.5a.75.75 0 0 1 .75.75v6.69l2.22-2.22a.75.75 0 1 1 1.06 1.06l-3.5 3.5a.75.75 0 0 1-1.06 0l-3.5-3.5a.75.75 0 1 1 1.06-1.06l2.22 2.22V2.25A.75.75 0 0 1 8 1.5ZM2.75 13a.75.75 0 0 0 0 1.5h10.5a.75.75 0 0 0 0-1.5H2.75Z"/></svg>
Download Voyager7-Setup.exe
</a>
<a class="v7-btn v7-btn-secondary" href="https://github.com/StackFlip/Voyager7/releases/latest">All release files</a>
</div>
<p class="v7-download-meta">64-bit Windows installer (about 16 MB). Installs for your account by default, with no administrator rights needed.</p>
</div>

## How to install

1. Click **Download Voyager7-Setup.exe** above.
2. Open the downloaded file. Because releases are not code-signed yet, Windows SmartScreen may show a warning. Click **More info**, then **Run anyway**.
3. Follow the installer prompts, then open **Voyager7** from the Start menu.

By default, the installer puts Voyager7 in your user folder (`%LOCALAPPDATA%\Programs\Voyager7`), adds a Start menu shortcut and a right-click **Open in Voyager7** folder menu entry, and includes the bundled fonts and prompt icons. You can also switch to an all-users install inside the installer if you prefer.

## Updating and uninstalling

- **Update:** download and run the new **Voyager7-Setup.exe**. Your settings and previous installer choices are kept.
- **Uninstall:** remove Voyager7 from **Apps & Features** (Windows 10/11) or **Programs and Features** (Windows 7). Your settings stay on disk unless you tick the option to remove them.

## Other downloads

If you prefer not to use the installer, open the [latest GitHub release](https://github.com/StackFlip/Voyager7/releases/latest) to download:

- **Portable ZIP (`voyager7-<version>-win64.zip`):** unzip anywhere and run `voyager7.exe`. Nothing is registered system-wide.
- **Bare executable (`voyager7-<version>-win64-standalone-min.exe`):** a single file under 5 MB, without bundled fonts or the bundled Windows 10 console host.
- **Checksums (`SHA256SUMS`):** SHA-256 hashes for verifying your download.

## First steps

Once Voyager7 is open:

- Press `Ctrl+,` to open **Settings** (pick a theme, font, or default shell).
- Press `Ctrl+Shift+P` to open the **Command Palette** and search actions or shortcuts.
- See [Configuration and CLI](configuration.md) to edit your config file directly.

Need silent-install flags, sidecar font details, `+version --full`, or instructions for building packages? See [Installer flags and packaging](install.md).
