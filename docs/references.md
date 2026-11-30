# References and prior art

Primary source for the Windows 7 Backends (the Scraper and the Hook):

- [Microsoft Docs: Console reference](https://learn.microsoft.com/en-us/windows/console/console-reference)
  covers the console functions, structures, and the `CONSOLE_SCREEN_BUFFER_INFOEX` and
  `INPUT_RECORD` semantics.
- [Microsoft Docs: Pseudoconsoles](https://learn.microsoft.com/en-us/windows/console/pseudoconsoles)
  for the ConPTY backend.

Prior art. We read these for design lessons only. Voyager7 does not fork them or copy code from
them.

- [microsoft/terminal](https://github.com/microsoft/terminal): `src/winconpty`, `src/host`, and
  `dep/Console`
- [winpty](https://github.com/rprichard/winpty): `src/agent`
- [ConEmuHk](https://conemu.github.io/en/ConEmuHk.html)
- [Ghostty on Windows discussion](https://github.com/ghostty-org/ghostty/discussions/2563)
- [Paneflow's libghostty-vt integration on Windows](https://paneflow.dev/blog/libghostty-windows)

For the local checkouts used on the development machine, see
[Reference checkouts](guides/references.md). For configuration, Voyager7 options and CLI actions,
see [configuration.md](configuration.md).
