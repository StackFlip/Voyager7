//! The text Voyager7 writes when it creates the configuration file, adapted
//! from Ghostty's `src/config/config-template` (pin c7f68a7f, MIT, credited
//! in licenses/Ghostty-MIT.txt): every line is a comment, so the new file
//! sets nothing. Ghostty writes it at start-up when no configuration file
//! exists; Voyager7 does the same, and when Open configuration file or
//! Settings' Apply creates the file. An existing file is never overwritten.
extern crate alloc;
use alloc::string::String;

const HEAD: &str = "\
# This is the configuration file for Voyager7.
#
# This template file has been automatically created at the following
# path since Voyager7 couldn't find any existing config files on your system:
#
#   ";

const BODY: &str = "
#
# The template does not set any default options, since Voyager7 ships
# with sensible defaults for all options. Voyager7 reads Ghostty's
# configuration: Ghostty's option names, values and syntax all work here.
# Note that you should not paste the output of `voyager7 +show-config
# --default` into your config: some default options actually conflict with each other
# when explicitly set in a configuration file. Instead, only set the
# options you actually need.
#
# Run `voyager7 +show-config --default --docs` to view a list of
# all available config options and their default values.
#
# Additionally, each config option is also explained in detail
# on Ghostty's website, at https://ghostty.org/docs/config. Options that
# only Voyager7 has start with `v7-` and are explained in its documentation,
# at https://voyager7.stackflip.dev/configuration.html.
#
# Voyager7 can reload the configuration while running by using the menu
# options or the bound key (default: Control + Shift + comma). Control +
# comma opens the Settings window, which edits this file. Not all config
# options can be reloaded while running; some only apply to new windows and
# others may require a full restart to take effect.

# Config syntax crash course
# ==========================
# # The config file consists of simple key-value pairs,
# # separated by equals signs.
# font-family = Iosevka
# window-padding-x = 2
#
# # Spacing around the equals sign does not matter.
# # All of these are identical:
# key=value
# key= value
# key =value
# key = value
#
# # Any line beginning with a # is a comment. It's not possible to put
# # a comment after a config option, since it would be interpreted as a
# # part of the value. For example, this will have a value of \"#123abc\":
# background = #123abc
#
# # Empty values are used to reset config keys to default.
# key =
#
# # Some config options have unique syntaxes for their value,
# # which is explained in the docs for that config option.
# # Just for example:
# resize-overlay-duration = 4s 200ms
";

/// The template for a configuration file created at `path`, with the
/// platform's line endings (`\r\n` on Windows, so Notepad on Windows 7
/// shows the lines).
#[must_use]
pub fn text(path: &str, crlf: bool) -> String {
    let mut text = String::with_capacity(HEAD.len() + path.len() + BODY.len() + 64);
    text.push_str(HEAD);
    // A path is one comment line whatever it holds.
    for character in path.chars() {
        text.push(if character.is_control() {
            ' '
        } else {
            character
        });
    }
    text.push_str(BODY);
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    text
}
