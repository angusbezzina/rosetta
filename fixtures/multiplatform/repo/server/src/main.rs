// Static discovery input. The entry points share one executable.
#[derive(Subcommand)]
enum Command { Api, Outbox, Push }
fn main() {
    match command {
        Command::Api => api(),
        Command::Outbox => outbox::run(),
        Command::Push => push::run(),
    }
}
