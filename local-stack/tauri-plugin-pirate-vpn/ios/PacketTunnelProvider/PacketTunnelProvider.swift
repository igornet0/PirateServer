import NetworkExtension
import os.log

class PacketTunnelProvider: NEPacketTunnelProvider {
    private let log = OSLog(subsystem: "com.pirate.vpn", category: "PacketTunnel")

    override func startTunnel(options: [String : NSObject]?, completionHandler: @escaping (Error?) -> Void) {
        let boardId = (options?["boardId"] as? String) ?? ""
        let settings = NEPacketTunnelNetworkSettings(tunnelRemoteAddress: "127.0.0.1")
        settings.mtu = 1400
        let ipv4 = NEIPv4Settings(addresses: ["172.19.0.1"], subnetMasks: ["255.255.255.252"])
        ipv4.includedRoutes = [NEIPv4Route.default()]
        settings.ipv4Settings = ipv4
        settings.dnsSettings = NEDNSSettings(servers: ["127.0.0.1"])
        setTunnelNetworkSettings(settings) { error in
            if let error = error {
                completionHandler(error)
                return
            }
            var errbuf = [CChar](repeating: 0, count: 2048)
            let rc = pirate_mobile_start_tunnel(boardId, -1)
            if rc != 0 {
                pirate_mobile_last_error(&errbuf, errbuf.count)
                let msg = String(cString: errbuf)
                completionHandler(NSError(domain: "PirateVPN", code: 1, userInfo: [NSLocalizedDescriptionKey: msg]))
                return
            }
            os_log("PirateVPN tunnel started", log: self.log, type: .info)
            completionHandler(nil)
        }
    }

    override func stopTunnel(with reason: NEProviderStopReason, completionHandler: @escaping () -> Void) {
        _ = pirate_mobile_stop_tunnel()
        completionHandler()
    }
}

@_silgen_name("pirate_mobile_start_tunnel")
func pirate_mobile_start_tunnel(_ boardId: UnsafePointer<CChar>?, _ tunFd: Int32) -> Int32

@_silgen_name("pirate_mobile_stop_tunnel")
func pirate_mobile_stop_tunnel() -> Int32

@_silgen_name("pirate_mobile_last_error")
func pirate_mobile_last_error(_ out: UnsafeMutablePointer<CChar>?, _ outLen: Int) -> Int32
