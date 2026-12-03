use std::ffi::OsStr;

/// Whether the arguments after a test binary's own name begin with a libtest test filter.
///
/// `cargo test -p <package> <test>` hands `<test>` to every test binary of the package, a
/// `harness = false` one included, ahead of any option. A cucumber-rs runner takes no positional
/// argument, so it refuses one and the whole run exits 2.
///
/// ```
/// use libtest_filter::Filter;
///
/// assert_eq!(Filter::read(["a_listing_answer_leaves_out_the_cursor"]), Filter::Named);
/// assert_eq!(Filter::read(["--fail-fast"]), Filter::Absent);
/// assert_eq!(Filter::read(Vec::<String>::new()), Filter::Absent);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Named,
    Absent,
}

impl Filter {
    pub fn read<I, A>(arguments: I) -> Filter
    where
        I: IntoIterator<Item = A>,
        A: AsRef<OsStr>,
    {
        match arguments.into_iter().next() {
            Some(first) if !first.as_ref().as_encoded_bytes().starts_with(b"-") => Filter::Named,
            Some(_) | None => Filter::Absent,
        }
    }
}

/// Ends the process with success, running nothing, when this run was handed a libtest test
/// filter, as libtest does when no test of its own matches one.
///
/// ```no_run
/// libtest_filter::exit_when_named();
/// ```
pub fn exit_when_named() {
    if Filter::read(std::env::args_os().skip(1)) == Filter::Named {
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests;
