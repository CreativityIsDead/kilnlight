use kilnlight_mcp::root::Root;
use kilnlight_mcp::tools::Kilnlight;
use rmcp::ServiceExt;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str =
    "usage: kilnlight-mcp --root <dir>   (MCP over stdio; tools read and write only inside <dir>)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--help"] => return say(USAGE, 0),
        ["--version"] => return say(env!("CARGO_PKG_VERSION"), 0),
        ["--root", dir] => match Root::new(Path::new(dir)) {
            Ok(root) => root,
            Err(e) => {
                return say(
                    &format!("error {}: {}\nhint: {}", e.code, e.message, e.hint),
                    1,
                );
            }
        },
        _ => return say(USAGE, 2),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a current-thread runtime always builds");
    match runtime.block_on(serve(root)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => say(&format!("error E_TRANSPORT: {e}"), 1),
    }
}

async fn serve(root: Root) -> Result<(), Box<dyn std::error::Error>> {
    let server = Kilnlight::new(root).serve(rmcp::transport::stdio()).await?;
    server.waiting().await?;
    Ok(())
}

/// Everything human-readable goes to stderr; stdout carries only protocol messages.
fn say(text: &str, code: u8) -> ExitCode {
    eprintln!("{text}");
    ExitCode::from(code)
}
