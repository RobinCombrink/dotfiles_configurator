# non-empty

`NonEmpty<T>`: a list holding at least one element, constructed only through `of` or
`from_vec`, so a value that needs one — a pass built from the stacks that passed, a refusal
built from the reasons it refuses — cannot be handed none. It lives in a crate of its own because
more than one crate in the workspace needs it, and a second copy would drift from the first.
