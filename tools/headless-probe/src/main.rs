//! Headless Minecraft 1.8.9 (protocol 47) test probe (`tools/headless-probe`).
//!
//! Enforces section 12.3 of `docs/PLANO_TOCO_NATIVO.md`:
//! - Unauthenticated login is strictly restricted to local loopback (`127.0.0.1`, `::1`, `localhost`)
//! - Never included in `toco.exe`

use std::env;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use toco_net::{PlaySession, ServerAddress, SessionEvent, ping_server};

fn validate_loopback_only(raw_addr: &str) -> Result<ServerAddress, String> {
    let addr = ServerAddress::parse(raw_addr).map_err(|e| e.to_string())?;
    if !addr.is_loopback() {
        return Err(format!(
            "refused non-loopback address '{}': headless-probe login only allows 127.0.0.1 / localhost (section 12.3)",
            addr.host
        ));
    }
    Ok(addr)
}

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  cargo run -p headless-probe -- ping <host[:port]>");
    eprintln!(
        "  cargo run -p headless-probe -- connect <127.0.0.1[:port]> [--duration <secs>] [--username <name>]"
    );
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ping") => {
            let Some(target) = args.get(1) else {
                print_usage();
                return ExitCode::FAILURE;
            };
            run_ping(target).await
        }
        Some("connect") => {
            let Some(target) = args.get(1) else {
                print_usage();
                return ExitCode::FAILURE;
            };
            let mut duration_secs: u64 = 600; // 10 minutes default per Phase 2 criterion
            let mut username = "TocoProbe".to_string();
            let mut idx = 2;
            while idx < args.len() {
                match args[idx].as_str() {
                    "--duration" => {
                        if let Some(val) = args.get(idx + 1).and_then(|s| s.parse::<u64>().ok()) {
                            duration_secs = val;
                            idx += 2;
                            continue;
                        }
                    }
                    "--username" => {
                        if let Some(val) = args.get(idx + 1) {
                            username = val.clone();
                            idx += 2;
                            continue;
                        }
                    }
                    _ => {}
                }
                idx += 1;
            }
            run_connect(target, &username, Duration::from_secs(duration_secs)).await
        }
        _ => {
            print_usage();
            ExitCode::FAILURE
        }
    }
}

async fn run_ping(target: &str) -> ExitCode {
    match ping_server(target, Duration::from_secs(5)).await {
        Ok(report) => {
            println!("Server: {}:{}", report.resolved_host, report.resolved_port);
            println!(
                "Version: {} (protocol {})",
                report.status.version_name, report.status.protocol_version
            );
            println!(
                "Players: {}/{}",
                report.status.players_online, report.status.players_max
            );
            println!("MOTD: {}", report.status.description.to_plain_text());
            println!(
                "Favicon: {}",
                if report.status.favicon_data_uri.is_some() {
                    "present"
                } else {
                    "none"
                }
            );
            println!("Ping: {} ms", report.latency_ms);
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Ping failed: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn run_connect(target: &str, username: &str, duration: Duration) -> ExitCode {
    if let Err(msg) = validate_loopback_only(target) {
        eprintln!("Error: {msg}");
        return ExitCode::FAILURE;
    }

    tracing::info!(%target, %username, secs = duration.as_secs(), "connecting headless probe");
    let mut session =
        match PlaySession::connect_and_enter(target, username, Duration::from_secs(10)).await {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Failed to join local 1.8.9 server: {err}");
                return ExitCode::FAILURE;
            }
        };

    tracing::info!(
        entity_id = session.info().entity_id,
        gamemode = session.info().gamemode,
        dimension = session.info().dimension,
        compression = ?session.compression_threshold(),
        "joined local 1.8.9 server; staying connected"
    );

    let deadline = Instant::now() + duration;
    let mut packets_seen: u64 = 0;

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let step_timeout = remaining.min(Duration::from_secs(30));
        match session.poll_next(step_timeout).await {
            Ok(SessionEvent::KeepAliveAnswered { id }) => {
                packets_seen += 1;
                tracing::debug!(
                    id,
                    total = session.keep_alives_answered(),
                    "answered keep-alive"
                );
            }
            Ok(SessionEvent::PositionConfirmed(pos)) => {
                packets_seen += 1;
                tracing::info!(x = pos.x, y = pos.y, z = pos.z, "confirmed player position");
            }
            Ok(SessionEvent::Disconnected(reason)) => {
                eprintln!(
                    "Disconnected before target duration: {}",
                    reason.to_plain_text()
                );
                return ExitCode::FAILURE;
            }
            Ok(_) => {
                packets_seen += 1;
            }
            Err(toco_net::NetError::Timeout) if Instant::now() >= deadline => break,
            Err(err) => {
                eprintln!("Connection error: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    println!(
        "Headless probe stayed connected for {}s ({} packets, {} keep-alives answered).",
        duration.as_secs(),
        packets_seen,
        session.keep_alives_answered()
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_strict_loopback_restriction() {
        assert!(validate_loopback_only("127.0.0.1").is_ok());
        assert!(validate_loopback_only("127.0.0.1:25565").is_ok());
        assert!(validate_loopback_only("localhost:25570").is_ok());
        assert!(validate_loopback_only("play.hypixel.net").is_err());
        assert!(validate_loopback_only("192.168.1.50:25565").is_err());
    }
}
