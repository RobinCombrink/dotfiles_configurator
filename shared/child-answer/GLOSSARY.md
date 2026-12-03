# Child processes

What a waited-for child process gave back, and the launch of a child nobody waits for.

## Language

**Child answer**:
What a child process gave back: the bytes it said and the status it exited with, or the
statement that it could not be asked at all. Query semantics at the process boundary, so
exiting non-zero is an answer and failing to start is not. Exists only where the parent waited
and captured; launching something nobody waits for is a different act and carries no answer, so
it is this crate's one detached launch rather than a variant of the term, and a polled child
handle and an interactive hand-over are outside the term altogether.
