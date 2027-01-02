use dotfiles_configurator::{
    arguments::Arguments,
    subcommand::{Surroundings, failed_with},
};

#[tokio::main]
async fn main() {
    let arguments =
        Arguments::parsed_from(std::env::args_os()).unwrap_or_else(|refusal| refusal.exit());

    let status = match Surroundings::of_this_process() {
        Ok(surroundings) => arguments.task.status(&surroundings).await,
        Err(error) => failed_with(&error),
    };
    std::process::exit(status)
}
