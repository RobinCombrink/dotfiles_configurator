use {
    dotfiles_configurator::{
        arguments::Arguments,
        subcommand::{Surroundings, failed_with},
    },
    log::{LevelFilter, trace},
    std::io::Write,
};

#[tokio::main]
async fn main() {
    let arguments =
        Arguments::parsed_from(std::env::args_os()).unwrap_or_else(|refusal| refusal.exit());

    match arguments.debug {
        true => setup_logging(LevelFilter::Info),
        false => setup_logging(LevelFilter::Error),
    }
    trace!("Logging setup successful");

    let status = match Surroundings::of_this_process() {
        Ok(surroundings) => arguments.task.status(&surroundings).await,
        Err(error) => failed_with(&error),
    };
    std::process::exit(status)
}

fn setup_logging(level_filter: LevelFilter) {
    env_logger::builder()
        .filter_level(level_filter)
        .parse_default_env()
        .format(|buffer, record| {
            writeln!(
                buffer,
                "{}:{} {} [{}] - {}",
                record.file().unwrap_or("unknown"),
                record.line().unwrap_or(0),
                chrono::Local::now().format("%H:%M:%S"),
                record.level(),
                record.args()
            )
        })
        .init();
}
