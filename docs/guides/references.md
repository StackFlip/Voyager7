# Reference checkouts

Local clones used while designing Voyager7. Recorded 2026-11-05. Paths are on the
development machine; the remote is given so anyone can re-clone.

Two kinds of reference:

- **Dependency**: code Voyager7 links against.
- **Prior art**: code we read for design lessons only. Voyager7 does not fork these
  or copy code from them. The scraper and hook DLL are written from Microsoft's
  Console API documentation.

| Project | Local path | Remote | Kind | What we use it for |
|---|---|---|---|---|
| Ghostty | `~/repo/ghostty-org/ghostty` | https://github.com/ghostty-org/ghostty | Dependency (libghostty-vt, pinned as `vendor/ghostty` at `c7f68a7`) | VT engine. Also the model for test depth: about 3,500 terminal tests, sprite and glyph PNG comparisons, the esctest run, and the Terminal Inspector (Dear ImGui, available on GTK and macOS). |
| COSMIC Terminal | `~/repo/pop-os/cosmic-term` | https://github.com/pop-os/cosmic-term | Prior art, with local fixes | Carries 5 local commits (`750c1de`..`e9ca042`) that fix border, Powerline, and emoji rendering, with pixel tests. See [terminal-rendering.md](terminal-rendering.md). |
| cosmic-text | `~/repo/pop-os/cosmic-text` | https://github.com/pop-os/cosmic-text | Candidate dependency, with local fixes | Shaping (rustybuzz), rasterization (swash), font discovery (fontdb). Handles Arabic in a terminal grid. Carries 2 local commits (`790c900d`, `2c9d3bad`) for emoji presentation, fallback order, and system emoji preference. |
| Windows Terminal | `~/repo/microsoft/terminal` | https://github.com/microsoft/terminal | Prior art | `src/winconpty` and `src/host` for ConPTY and conhost behaviour. `src/renderer/atlas` (AtlasEngine) for the D3D11 feature-level fallback chain and WARP use. TAEF test layout. |
| ConEmu | `~/repo/ConEmu/ConEmu` | https://github.com/ConEmu/ConEmu | Prior art | ConEmuHk hook-DLL design and the pre-ConPTY console interception problems it ran into. |
| winpty | `~/repo/rprichard/winpty` | https://github.com/rprichard/winpty | Prior art | `src/agent` for a scraper's console-diff loop and its known failure modes. |
| rexnux | `~/repo/m-i-z-u-k-i/rexnux` | https://trylle.com/m-i-z-u-k-i/rexnux | Prior art | Used in renderer comparisons during the COSMIC fixes. |
| File Pilot | (closed-source binary, not checked out) | https://filepilot.tech | Prior art | Size and performance model for a native Windows 7 app. See [filepilot.md](filepilot.md). |

## Guidance when reading prior art

- Take the design lesson, write our own implementation, and cite the Microsoft
  documentation page that defines the behaviour.
- Note which upstream commit you read; these clones move.
- The COSMIC and cosmic-text local commits are not upstream. Treat them as worked
  examples of fixes and tests, not as code to vendor.
