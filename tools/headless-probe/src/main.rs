//! Headless Minecraft 1.8.9 (protocol 47) test probe (`tools/headless-probe`).
//!
//! Enforces section 12.3 of `docs/PLANO_TOCO_NATIVO.md`:
//! - Unauthenticated login is strictly restricted to local loopback (`127.0.0.1`, `::1`, `localhost`)
//! - Never included in `toco.exe`

use std::env;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use toco_net::{PlaySession, ServerAddress, SessionEvent, ping_server};
use toco_sim::{PlayerSim, TICK_DURATION_MS, TickInput};
use toco_world::{BlockState, WorldMap};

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
    eprintln!(
        "  cargo run -p headless-probe -- walk <127.0.0.1[:port]> [--duration <secs>] [--username <name>]"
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
            let (duration_secs, username) = parse_flags(&args[2..], 600);
            run_connect(target, &username, Duration::from_secs(duration_secs)).await
        }
        Some("walk") => {
            let Some(target) = args.get(1) else {
                print_usage();
                return ExitCode::FAILURE;
            };
            // Default 1800s (30 minutes) per Phase 3 criterion
            let (duration_secs, username) = parse_flags(&args[2..], 1800);
            run_walk(target, &username, Duration::from_secs(duration_secs)).await
        }
        _ => {
            print_usage();
            ExitCode::FAILURE
        }
    }
}

fn parse_flags(args: &[String], default_duration: u64) -> (u64, String) {
    let mut duration_secs = default_duration;
    let mut username = "TocoProbe".to_string();
    let mut idx = 0;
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
    (duration_secs, username)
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

/// Phase 3 continuous 20 TPS walking test against a local loopback 1.8.9 server.
/// Loads chunks into `WorldMap`, simulates movement with `toco-sim`, and flags unexpected rubberbands.
async fn run_walk(target: &str, username: &str, duration: Duration) -> ExitCode {
    if let Err(msg) = validate_loopback_only(target) {
        eprintln!("Error: {msg}");
        return ExitCode::FAILURE;
    }

    tracing::info!(%target, %username, secs = duration.as_secs(), "starting Phase 3 20 TPS walk probe");
    let mut session =
        match PlaySession::connect_and_enter(target, username, Duration::from_secs(10)).await {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Failed to join local 1.8.9 server: {err}");
                return ExitCode::FAILURE;
            }
        };

    let has_sky = session.info().dimension == 0;
    let entity_id = session.info().entity_id;
    let mut world = WorldMap::new();
    let mut sim: Option<PlayerSim> = None;
    let mut unexpected_corrections: u64 = 0;
    let mut distance_walked: f64 = 0.0;
    let mut walk_yaw: f32 = 0.0;
    let mut ticks_in_direction: u32 = 0;

    let deadline = Instant::now() + duration;
    let mut tick_interval = tokio::time::interval(Duration::from_millis(TICK_DURATION_MS));
    tick_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    while Instant::now() < deadline {
        tokio::select! {
            _ = tick_interval.tick() => {
                if let Some(player) = &mut sim {
                    // Gently alternate forward walking direction every 60 ticks (3 seconds)
                    // so the probe stays inside loaded flat spawn chunks without hitting walls/cliffs.
                    ticks_in_direction += 1;
                    if ticks_in_direction >= 60 {
                        walk_yaw = (walk_yaw + 180.0) % 360.0;
                        ticks_in_direction = 0;
                    }
                    let before_x = player.x;
                    let before_z = player.z;
                    let input = TickInput {
                        forward: world.chunk_count() > 0,
                        yaw: walk_yaw,
                        pitch: 0.0,
                        ..Default::default()
                    };
                    player.step_tick(&world, input);
                    let dx = player.x - before_x;
                    let dz = player.z - before_z;
                    distance_walked += (dx * dx + dz * dz).sqrt();

                    for pkt in player.build_tick_packets() {
                        if let Err(err) = session.send_packet(&pkt).await {
                            eprintln!("Failed to send movement packet: {err}");
                            return ExitCode::FAILURE;
                        }
                    }
                }
            }
            ev = session.poll_next(Duration::from_secs(30)) => {
                match ev {
                    Ok(SessionEvent::PositionConfirmed(pos)) => {
                        if let Some(player) = &mut sim {
                            let err = ((player.x - pos.x).powi(2)
                                + (player.y - pos.y).powi(2)
                                + (player.z - pos.z).powi(2))
                            .sqrt();
                            if err > 0.01 {
                                unexpected_corrections += 1;
                                tracing::warn!(
                                    err,
                                    count = unexpected_corrections,
                                    "server corrected player position"
                                );
                            }
                            player.apply_server_teleport(pos.x, pos.y, pos.z, pos.yaw, pos.pitch);
                        } else {
                            sim = Some(PlayerSim::spawn(entity_id, pos.x, pos.y, pos.z, pos.yaw, pos.pitch));
                            walk_yaw = pos.yaw;
                            tracing::info!(x = pos.x, y = pos.y, z = pos.z, "initial spawn received; starting 20 TPS walk");
                        }
                    }
                    Ok(SessionEvent::ChunkData {
                        chunk_x,
                        chunk_z,
                        ground_up_continuous,
                        primary_bit_mask,
                        data,
                    }) => {
                        let _ = world.apply_chunk_data(
                            chunk_x,
                            chunk_z,
                            ground_up_continuous,
                            primary_bit_mask,
                            has_sky,
                            &data,
                        );
                    }
                    Ok(SessionEvent::MapChunkBulk {
                        sky_light_sent,
                        columns,
                    }) => {
                        let _ = world.apply_map_chunk_bulk(sky_light_sent, &columns);
                    }
                    Ok(SessionEvent::BlockChange {
                        location,
                        block_state,
                    }) => {
                        world.set_block(
                            location.x,
                            location.y,
                            location.z,
                            BlockState(block_state as u16),
                        );
                    }
                    Ok(SessionEvent::MultiBlockChange {
                        chunk_x,
                        chunk_z,
                        records,
                    }) => {
                        world.apply_multi_block_change(chunk_x, chunk_z, &records);
                    }
                    Ok(SessionEvent::EntityVelocity {
                        entity_id: eid,
                        vx,
                        vy,
                        vz,
                    }) if eid == entity_id => {
                        if let Some(player) = &mut sim {
                            player.apply_velocity(vx, vy, vz);
                        }
                    }
                    Ok(SessionEvent::Disconnected(reason)) => {
                        eprintln!(
                            "Disconnected during walk probe: {}",
                            reason.to_plain_text()
                        );
                        return ExitCode::FAILURE;
                    }
                    Ok(_) => {}
                    Err(toco_net::NetError::Timeout) if Instant::now() >= deadline => break,
                    Err(err) => {
                        eprintln!("Walk probe network error: {err}");
                        return ExitCode::FAILURE;
                    }
                }
            }
        }
    }

    println!(
        "Walk probe finished {}s: chunks={}, distance={:.2}m, keep_alives={}, unexpected_corrections={}.",
        duration.as_secs(),
        world.chunk_count(),
        distance_walked,
        session.keep_alives_answered(),
        unexpected_corrections
    );
    if unexpected_corrections == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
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
