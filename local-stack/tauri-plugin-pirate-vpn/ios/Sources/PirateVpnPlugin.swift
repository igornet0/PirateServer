import Foundation
import NetworkExtension

@objc public class PirateVpnPlugin: NSObject {
    private static let providerBundleId = "com.pirate.vpn.PacketTunnel"

    @objc public func requestVpnPermission(_ invoke: Invoke) {
        NETunnelProviderManager.loadAllFromPreferences { managers, error in
            if let error = error {
                invoke.reject(error.localizedDescription)
                return
            }
            let manager = managers?.first ?? NETunnelProviderManager()
            let proto = NETunnelProviderProtocol()
            proto.providerBundleIdentifier = Self.providerBundleId
            proto.serverAddress = "PirateVPN"
            manager.protocolConfiguration = proto
            manager.localizedDescription = "PirateVPN"
            manager.isEnabled = true
            manager.saveToPreferences { saveError in
                if let saveError = saveError {
                    invoke.reject(saveError.localizedDescription)
                    return
                }
                invoke.resolve(["granted": true])
            }
        }
    }

    @objc public func startVpn(_ invoke: Invoke) {
        let boardId = invoke.getString("boardId") ?? ""
        NETunnelProviderManager.loadAllFromPreferences { managers, error in
            if let error = error {
                invoke.reject(error.localizedDescription)
                return
            }
            guard let manager = managers?.first else {
                invoke.reject("VPN profile not configured")
                return
            }
            let options: [String: NSObject] = ["boardId": boardId as NSString]
            do {
                try manager.connection.startVPNTunnel(options: options)
                invoke.resolve()
            } catch {
                invoke.reject(error.localizedDescription)
            }
        }
    }

    @objc public func stopVpn(_ invoke: Invoke) {
        NETunnelProviderManager.loadAllFromPreferences { managers, _ in
            managers?.first?.connection.stopVPNTunnel()
            invoke.resolve()
        }
    }
}
