# v7-hook (incomplete)

This crate is a no_std foundation, **not a production hook DLL**. No application
crate depends on it. Do not enable VT suppression or declare injection successful
using this crate alone. The DLL interception layer and coverage acknowledgment
are not implemented.

The portable modules provide a bounded queue protocol, exact accepted-prefix LF
counting, UTF-16 to UTF-8 chunk conversion, explicit code-page metadata, and a
bounded session mode table. The mode table requires validated buffer identities
from the Windows adapter; it does not discover identities from raw handles.

On Windows, `transport::Endpoint::listen()` creates user-only named objects using
128 random bits. Keep the returned `SessionNames` with the agent and convey the
names and listener PID to each producer. `Endpoint::open()` connects a producer;
`send()` blocks on full capacity and observes listener process death. The agent
calls `receive(timeout_ms)` and consumes the returned owned record. `Timeout` is
a normal deadline expiration; an empty result can be a stale event wake. The
consumer must commit a notice to its own processing before requesting another.
The queue does not acknowledge downstream libghostty-vt application.

Sequences start at 1, matching the scraper's `notices::Notices` seam. Kind 1 is
UTF-8 VT, kind 2 is an LF activity hint, kind 3 is a grid dirty notice. The agent
must perform its explicit ownership handoff before applying VT. Buffer identity,
process ID, and API-call first/last chunk flags accompany each record. This
transport commits individual records; a future writer adapter must serialize
all chunks of an API call before claiming write-level ordering.

The Windows adapter uses a kernel mutex with abandonment handling. Record and
capacity event signals occur before publication under that mutex, so death
between publication and unlock does not strand a peer. No reservation survives
a dead writer. This has portable protocol tests, but still needs guest fault
injection to establish the whole Windows behavior.

`injector::load` requires a suspended main thread and leaves its suspension count
unchanged. WOW64 is skipped. A target-local return function warms up the loader,
then remote module snapshots and PE export reads resolve LoadLibraryW. Its only
x64 loading result is `AwaitingAcknowledgment`, **not success**. It does not
implement the required target initialization acknowledgment. On timeout it
retains remote storage because a live remote thread may still reference it.

Security helper functions are resolved from absolute system-library paths. The
source declares only kernel32 imports; there is no linked DLL artifact yet to
verify that assertion with the PE import checker. Security descriptors, named
objects and the loader are Windows code and have not been guest-tested.

Run portable tests with `nix develop -c cargo test -p v7-hook`. See
`docs/research/v7-hook-2026-11-11.md` for status, missing work, and validation results.
