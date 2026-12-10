use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::network::VelocityConfig;
use crate::properties::ServerProperties;

#[derive(Debug, Clone, Default)]
pub struct ResolvedPumpkinConfig {
    pub velocity: Option<VelocityConfig>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RootPumpkinToml {
    networking: RootNetworkingToml,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RootNetworkingToml {
    proxy: RootProxyToml,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RootProxyToml {
    enabled: Option<bool>,
    velocity: RootVelocityToml,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RootVelocityToml {
    enabled: bool,
    secret: String,
}

#[derive(Serialize)]
struct CompatPumpkinToml<'a> {
    seed: &'a str,
    default_difficulty: &'static str,
    op_permission_level: u8,
    allow_nether: bool,
    allow_end: bool,
    hardcore: bool,
    tps: f32,
    default_gamemode: &'static str,
    force_gamemode: bool,
    scrub_ips: bool,
    default_level_name: &'a str,
    white_list: bool,
    enforce_whitelist: bool,
    accepts_transfers: bool,
    allow_flight: bool,
    spawn_protection: i32,
    networking: CompatNetworkingToml,
}

#[derive(Serialize)]
struct CompatNetworkingToml {
    java: CompatJavaToml,
    proxy: CompatProxyToml,
}

#[derive(Serialize)]
struct CompatJavaToml {
    enabled: bool,
    address: String,
    encryption: bool,
    online_mode: bool,
    max_players: i32,
    view_distance: i32,
    simulation_distance: i32,
    motd: String,
    compression: CompatCompressionToml,
}

#[derive(Serialize)]
struct CompatCompressionToml {
    enabled: bool,
    threshold: i32,
}

#[derive(Serialize)]
struct CompatProxyToml {
    enabled: bool,
    velocity: CompatVelocityToml,
}

#[derive(Serialize)]
struct CompatVelocityToml {
    enabled: bool,
    secret: &'static str,
}

pub fn load_root_config(
    root_toml_path: &Path,
    properties: &ServerProperties,
) -> Result<ResolvedPumpkinConfig, String> {
    if !root_toml_path.exists() {
        return Ok(ResolvedPumpkinConfig { velocity: None });
    }
    let raw = fs::read_to_string(root_toml_path)
        .map_err(|err| format!("Failed to read {}: {err}", root_toml_path.display()))?;
    let parsed: RootPumpkinToml = toml::from_str(&raw)
        .map_err(|err| format!("Failed to parse {}: {err}", root_toml_path.display()))?;
    resolve_parsed(&parsed, properties)
}

fn resolve_parsed(
    parsed: &RootPumpkinToml,
    properties: &ServerProperties,
) -> Result<ResolvedPumpkinConfig, String> {
    let proxy = &parsed.networking.proxy;
    if !proxy.velocity.enabled {
        return Ok(ResolvedPumpkinConfig { velocity: None });
    }
    if proxy.enabled == Some(false) {
        return Err(
            "Conflicting configuration in pumpkin.toml: [networking.proxy] enabled = false while [networking.proxy.velocity] enabled = true"
                .to_owned(),
        );
    }
    if proxy.velocity.secret.trim().is_empty() {
        return Err(
            "Invalid pumpkin.toml: [networking.proxy.velocity] enabled = true requires a non-empty secret"
                .to_owned(),
        );
    }
    if properties.online_mode {
        return Err(
            "Invalid configuration: Velocity modern forwarding in pumpkin.toml requires online-mode=false in server.properties"
                .to_owned(),
        );
    }
    Ok(ResolvedPumpkinConfig {
        velocity: Some(VelocityConfig {
            secret: Arc::from(proxy.velocity.secret.as_str()),
        }),
    })
}

pub fn render_compat_toml(
    properties: &ServerProperties,
    effective_port: i32,
    velocity_enabled: bool,
) -> Result<String, String> {
    let address = format_bind_address(&properties.server_ip, effective_port);
    let doc = CompatPumpkinToml {
        seed: &properties.level_seed,
        default_difficulty: difficulty_name(properties.difficulty),
        op_permission_level: properties.op_permission_level,
        allow_nether: true,
        allow_end: true,
        hardcore: properties.hardcore,
        tps: 20.0,
        default_gamemode: gamemode_name(properties.game_mode),
        force_gamemode: properties.force_game_mode,
        scrub_ips: !properties.log_ips,
        default_level_name: &properties.level_name,
        white_list: properties.white_list,
        enforce_whitelist: properties.enforce_whitelist,
        accepts_transfers: properties.accepts_transfers,
        allow_flight: properties.allow_flight,
        spawn_protection: properties.spawn_protection,
        networking: CompatNetworkingToml {
            java: CompatJavaToml {
                enabled: true,
                address,
                encryption: properties.online_mode,
                online_mode: properties.online_mode,
                max_players: properties.max_players,
                view_distance: properties.view_distance,
                simulation_distance: properties.simulation_distance,
                motd: properties.motd.clone(),
                compression: CompatCompressionToml {
                    enabled: properties.network_compression_threshold >= 0,
                    threshold: properties.network_compression_threshold.max(0),
                },
            },
            proxy: CompatProxyToml {
                enabled: velocity_enabled,
                velocity: CompatVelocityToml {
                    enabled: velocity_enabled,
                    secret: "",
                },
            },
        },
    };
    let rendered = toml::to_string_pretty(&doc)
        .map_err(|err| format!("Failed to serialize compat pumpkin.toml: {err}"))?;
    Ok(format!(
        "# Auto-generated read-only compatibility view from server.properties.\n# Velocity forwarding secrets are redacted.\n{rendered}"
    ))
}

pub fn write_compat_toml(
    compat_dir: &Path,
    properties: &ServerProperties,
    effective_port: i32,
    velocity_enabled: bool,
) -> Result<PathBuf, String> {
    fs::create_dir_all(compat_dir)
        .map_err(|err| format!("Failed to create {}: {err}", compat_dir.display()))?;
    let path = compat_dir.join("pumpkin.toml");
    let content = render_compat_toml(properties, effective_port, velocity_enabled)?;
    fs::write(&path, content)
        .map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    Ok(path)
}

fn format_bind_address(server_ip: &str, port: i32) -> String {
    let trimmed = server_ip.trim();
    if trimmed.is_empty() {
        return format!("0.0.0.0:{port}");
    }
    if let Ok(IpAddr::V6(v6)) = trimmed.parse::<IpAddr>() {
        return format!("[{v6}]:{port}");
    }
    format!("{trimmed}:{port}")
}

fn difficulty_name(difficulty: u8) -> &'static str {
    match difficulty {
        0 => "peaceful",
        1 => "easy",
        2 => "normal",
        _ => "hard",
    }
}

fn gamemode_name(game_mode: u8) -> &'static str {
    match game_mode {
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "magma_pumpkin_cfg_{name}_{}_{}",
            std::process::id(),
            nanos
        ))
    }

    fn default_properties() -> ServerProperties {
        let config = Config::load().expect("builtin server.toml");
        ServerProperties::defaults(&config.properties).expect("default properties")
    }

    #[test]
    fn missing_root_pumpkin_toml_returns_disabled_and_never_creates_file() {
        let dir = temp_dir("missing");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let root_toml = dir.join("pumpkin.toml");
        let props = default_properties();

        let resolved = load_root_config(&root_toml, &props).expect("missing file allowed");
        assert!(resolved.velocity.is_none());
        assert!(!root_toml.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn proxy_and_velocity_conflict_matrix_enforces_fail_fast() {
        let dir = temp_dir("matrix");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let root_toml = dir.join("pumpkin.toml");
        let mut props = default_properties();

        // 1. proxy omitted / false + velocity false -> off
        fs::write(&root_toml, "[networking.proxy]\nenabled = false\n").expect("write toml");
        assert!(
            load_root_config(&root_toml, &props)
                .expect("disabled velocity")
                .velocity
                .is_none()
        );

        // 2. proxy true + velocity false -> off
        fs::write(
            &root_toml,
            "[networking.proxy]\nenabled = true\n[networking.proxy.velocity]\nenabled = false\n",
        )
        .expect("write toml");
        assert!(
            load_root_config(&root_toml, &props)
                .expect("proxy enabled without velocity")
                .velocity
                .is_none()
        );

        // 3. proxy false + velocity true -> fail-fast even with offline & valid secret
        props.online_mode = false;
        fs::write(
            &root_toml,
            "[networking.proxy]\nenabled = false\n[networking.proxy.velocity]\nenabled = true\nsecret = \"s3cr3t\"\n",
        )
        .expect("write toml");
        let err = load_root_config(&root_toml, &props).expect_err("contradictory proxy flags");
        assert!(err.contains("Conflicting configuration"));

        // 4. velocity true + empty secret -> fail-fast
        fs::write(
            &root_toml,
            "[networking.proxy]\nenabled = true\n[networking.proxy.velocity]\nenabled = true\nsecret = \"   \"\n",
        )
        .expect("write toml");
        let err = load_root_config(&root_toml, &props).expect_err("empty secret rejected");
        assert!(err.contains("non-empty secret"));

        // 5. velocity true + online-mode=true -> fail-fast
        props.online_mode = true;
        fs::write(
            &root_toml,
            "[networking.proxy.velocity]\nenabled = true\nsecret = \"s3cr3t\"\n",
        )
        .expect("write toml");
        let err = load_root_config(&root_toml, &props).expect_err("online-mode=true rejected");
        assert!(err.contains("online-mode=false"));

        // 6. velocity true (with extra unknown Pumpkin fields) + online-mode=false -> ON
        props.online_mode = false;
        fs::write(
            &root_toml,
            "default_difficulty = \"hard\"\n[plugins]\nhot_reload = false\n[networking.proxy.velocity]\nenabled = true\nsecret = \"top-secret-key\"\nextra_flag = 123\n",
        )
        .expect("write toml");
        let resolved = load_root_config(&root_toml, &props).expect("valid velocity config");
        let velocity = resolved.velocity.expect("velocity enabled");
        assert_eq!(velocity.secret.as_ref(), "top-secret-key");
        assert!(!format!("{velocity:?}").contains("top-secret-key"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compat_toml_mirrors_server_properties_and_redacts_secrets() {
        let dir = temp_dir("compat");
        let _ = fs::remove_dir_all(&dir);
        let mut props = default_properties();
        props.online_mode = false;
        props.server_ip = "127.0.0.1".to_owned();
        props.server_port = 25566;
        props.max_players = 42;
        props.white_list = true;
        props.rcon_password = "super-secret-rcon-password".to_owned();
        props.management.secret = "super-secret-management-token".to_owned();

        let compat_dir = dir.join("plugins").join(".compat");
        let written_path =
            write_compat_toml(&compat_dir, &props, 25566, true).expect("write compat");
        assert!(written_path.exists());
        assert!(!compat_dir.join("data").exists());

        let text = fs::read_to_string(&written_path).expect("read compat");
        assert!(!text.contains("super-secret-rcon-password"));
        assert!(!text.contains("super-secret-management-token"));

        let parsed: toml::Value = toml::from_str(&text).expect("valid generated toml");
        let networking = parsed.get("networking").expect("networking table");
        let java = networking.get("java").expect("networking.java table");
        assert_eq!(
            java.get("address").and_then(toml::Value::as_str),
            Some("127.0.0.1:25566")
        );
        assert_eq!(
            java.get("online_mode").and_then(toml::Value::as_bool),
            Some(false)
        );
        assert_eq!(
            java.get("max_players").and_then(toml::Value::as_integer),
            Some(42)
        );
        let velocity = networking
            .get("proxy")
            .and_then(|p| p.get("velocity"))
            .expect("networking.proxy.velocity table");
        assert_eq!(
            velocity.get("enabled").and_then(toml::Value::as_bool),
            Some(true)
        );
        assert_eq!(
            velocity.get("secret").and_then(toml::Value::as_str),
            Some("")
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
