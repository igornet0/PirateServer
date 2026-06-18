//! Platform routing helpers for system tunnel mode.

use std::process::Command;

const TUN_IPV4: &str = "10.8.0.2";
const TUN_NETMASK: &str = "255.255.255.0";
const TUN_GATEWAY: &str = "10.8.0.1";

/// Saved routes restored on drop.
pub struct RouteGuard {
    ifname: String,
    applied: bool,
}

impl RouteGuard {
    pub fn ifname(&self) -> &str {
        &self.ifname
    }
}

impl Drop for RouteGuard {
    fn drop(&mut self) {
        if !self.applied {
            return;
        }
        let _ = remove_split_routes(&self.ifname);
    }
}

/// Apply split-default routes through the TUN interface (requires root/admin).
pub fn apply_split_routes(ifname: &str) -> Result<RouteGuard, Box<dyn std::error::Error>> {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        let _ = ifname;
        return Ok(RouteGuard {
            ifname: String::new(),
            applied: false,
        });
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let ifname = ifname.to_string();
        setup_interface(&ifname)?;
        add_split_routes(&ifname)?;
        Ok(RouteGuard {
            ifname,
            applied: true,
        })
    }
}

fn setup_interface(ifname: &str) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        run_ok("ifconfig", &[ifname, TUN_IPV4, TUN_GATEWAY, "netmask", TUN_NETMASK, "up"])?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        run_ok(
            "ip",
            &[
                "addr",
                "add",
                &format!("{TUN_IPV4}/{TUN_NETMASK}"),
                "dev",
                ifname,
            ],
        )?;
        run_ok("ip", &["link", "set", "dev", ifname, "up"])?;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        return Err("system tunnel routing on Windows is not implemented yet".into());
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux", target_os = "windows")))]
    {
        let _ = ifname;
        Err("system tunnel routing is not supported on this platform".into())
    }
}

fn add_split_routes(ifname: &str) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        run_ok("route", &["add", "-net", "0.0.0.0/1", "-interface", ifname])?;
        run_ok("route", &["add", "-net", "128.0.0.0/1", "-interface", ifname])?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        run_ok("ip", &["route", "add", "0.0.0.0/1", "dev", ifname])?;
        run_ok("ip", &["route", "add", "128.0.0.0/1", "dev", ifname])?;
        return Ok(());
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    {
        let _ = ifname;
        Ok(())
    }
}

fn remove_split_routes(ifname: &str) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let _ = run_ok("route", &["delete", "-net", "0.0.0.0/1", "-interface", ifname]);
        let _ = run_ok("route", &["delete", "-net", "128.0.0.0/1", "-interface", ifname]);
        let _ = run_ok("ifconfig", &[ifname, "down"]);
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        let _ = run_ok("ip", &["route", "del", "0.0.0.0/1", "dev", ifname]);
        let _ = run_ok("ip", &["route", "del", "128.0.0.0/1", "dev", ifname]);
        let _ = run_ok("ip", &["link", "set", "dev", ifname, "down"]);
        return Ok(());
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    {
        let _ = ifname;
        Ok(())
    }
}

fn run_ok(cmd: &str, args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(cmd).args(args).output()?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    Err(format!("{cmd} {:?} failed: {stdout} {stderr}", args).into())
}

/// TUN IPv4 address used by the system tunnel.
pub fn tun_client_ipv4() -> &'static str {
    TUN_IPV4
}

/// TUN gateway (server-side of the virtual link).
pub fn tun_gateway_ipv4() -> &'static str {
    TUN_GATEWAY
}
