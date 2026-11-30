use std::{io, net::Ipv4Addr};

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let port = std::env::var("KOLA_PORT")
        .unwrap_or_else(|_| "0".into())
        .parse::<u16>()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let url = format!("http://{}", listener.local_addr()?);
    println!("Kola Demo: {url}");
    #[cfg(windows)]
    if !std::env::args().any(|arg| arg == "--no-open") {
        let _ = std::process::Command::new("explorer.exe").arg(&url).spawn();
    }
    axum::serve(listener, kola::app())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
