# Builds

Which revision a file holds and which a process is executing.

## Language

**Installed build**:
The revision of a binary the machine holds at the moment it is asked. A property of the file
rather than of anything executing it, and it moves whenever something installs over that name.

**Running build**:
The revision a live process is executing, fixed at the instant it was launched and unchanged
for its whole life. For a binary that runs and exits these coincide with the installed build,
which is why one name served both until a process outlived an install of its own image. They
are separate terms because their divergence is a state, not an error: a file may be replaced
under a process that goes on executing what was there before.

**Terminating event**:
An occurrence in the system whose happening ends a process. A binary whose lifetime is bounded
by one can only ever hold an image for as long as that event is outstanding; a binary with none
can hold its image without limit, so its running build drifts from the installed build as a
function of elapsed time rather than of anything anyone did.
