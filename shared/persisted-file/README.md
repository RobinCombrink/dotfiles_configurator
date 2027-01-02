# persisted-file

How a tool reads, writes and locks a file it persists.

`read_if_present` and `read_bytes_if_present` return `Ok(None)` for a file that is not there and
the unchanged `io::Error` for every other failure — a permission refusal and text that is not
UTF-8 included — so a read that failed never presents as an empty one. A caller wanting an empty
value for a missing file writes `.unwrap_or_default()` on the `Option`, which only ever stands for
absence, and attaches the path to an error in its own error type. `present` answers the same of any
other question put to the file system, a `metadata` or a `canonicalize`. This crate is the one
place that matches `ErrorKind::NotFound` on a file read.

`write_atomically` writes a uniquely named temporary file beside the target, flushes it to disk,
and only then renames it over the target, so a reader sees the old document or the new one and
never part of either. The rename is `std::fs::rename` rather than `tempfile`'s `persist`: on
Windows `persist` replaces through `MoveFileExW`, which refused a write with `PermissionDenied`
within 200 writes raced by a reader holding the target open, where `std::fs::rename` completed
all 200 (2026-10-10).

`Lock` is a file lock as a typed state machine. `Lock::<Store>::beside(path)` names the lock file
`<path>.lock`; `hold` waits for it, and `try_hold` reports contention as `Tried::Contended`, whose
only move is to be waited for. A `Held<Store>` is spent by exactly one `update` — one read, one transform of
the text read, and at most one atomic replace — or one `remove`, so a lock is never held across
other work and never serves two updates. Taking the lock and writing atomically both create the
directory the file lies in.

The section half locks a stretch of work rather than a store. A crate declares each section as a
type implementing `Section`, whose `FILE` names its lock file, and `Lock::<S>::in_common_directory`
places that file in the common git directory child-answer's `git_common_directory` located, so
every worktree of one repository contends for the same lock. A contended section can also be
waited for with `wait_admitted`, which, once the OS lock is taken and before any record is
written, asks its caller whether to keep it: refused, it lets the lock go having recorded nothing,
so a waiter whose process is about to end never leaves a record of holding a lock it never used. A `Held<S>` guards its scope and
offers nothing but its release on drop: it updates no store, and a `Held<Store>` guards no section.
Crate privacy keeps a crate from naming another crate's sections; that no two sections share a
`FILE` is kept by hand.

A section is held or tried on behalf of a `Holder` — the worktree it works in, what it runs, and
its process (id and start) where the caller could read it. Once the OS lock is taken the holder is
written, with the moment it took the lock, to `<FILE>.holder` beside the lock file, never inside
it, because a Windows lock is mandatory over the whole locked file. `Held`'s drop removes the
record while the lock is still held, and a `Contended` section reads it as its `holder()`: a
`RecordedHolder::Recorded` holding, or `Unrecorded` where the record is missing, does not decode
or is of a generation this does not read. The OS lock alone is the mutual exclusion; the record
only explains it, so a record that could not be written is removed with whatever an earlier
holder left, and the lock stays held with its waiters reading `Unrecorded`. A record whose holder
died without releasing outlives it, and judging that is the reader's, through the recorded
process. A store lock records no holder.

`json_lines` reads and appends a JSON-lines file. `lines` streams it as `Line<T>` — a record, a
record found past leading NUL padding, or an unreadable line naming its number and cause — and
`read` collects it into `Read<T> { records, unreadable }`. Each line is decoded on its own, so a
line that is not UTF-8 or that its decoder rejects is one unreadable line rather than a failed
read; a line the decoder classifies as written by a version it does not read refuses the read.
An absent file is `None`. `append` is not synced, so a crash can tear the line being written; an
append to a file whose last byte is not a newline writes one first, so a torn line never absorbs
the record after it.

`decoded` decodes a JSON document strictly into the type that owns its shape, refusing as a
`Misfit` whose `field` names where the value does not fit, `.` for text after the value. It sits
here rather than above the machine manifest, so any crate that decodes a document reaches it
without a cycle. `read` is the one reader of a whole JSON document: it refuses as `Unread` —
`Absent`, `Unreadable` with its `io::Error`, or `Malformed` with its `Misfit` — and only the
malformed text, "{path} does not fit its schema at field `x`: …", is meant to reach a person
unchanged; a crate wrapping `Unread` spells absence and unreadability in its own reader's words.
`rendered_schema::<Configuration>()`, behind the `schema` feature, is the byte
form each crate's committed schema is compared against: pretty JSON ending in one newline. Only a
test renders a schema, so a crate enables `schema` through its `[dev-dependencies]` entry and its
binaries link no schemars on this crate's account.
