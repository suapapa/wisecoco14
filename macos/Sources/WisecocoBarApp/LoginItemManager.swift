import AppKit
import Darwin
import Foundation
import ServiceManagement

enum LoginItemState: String, Sendable, Equatable {
    case enabled
    case notRegistered = "not_registered"
    case requiresApproval = "requires_approval"
    case unavailable
}

enum LoginItemError: LocalizedError, Sendable {
    case notBundled

    var errorDescription: String? {
        switch self {
        case .notBundled:
            return "WisecocoBar.app 번들로 실행할 때만 로그인 시 자동 실행을 설정할 수 있습니다."
        }
    }
}

enum LoginItemManager {
    private static let loginItemsSettingsURL =
        URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension")

    static var isSupported: Bool {
        Bundle.main.bundleURL.pathExtension == "app"
    }

    static func currentState() -> LoginItemState {
        guard isSupported else { return .unavailable }
        switch SMAppService.mainApp.status {
        case .enabled:
            return .enabled
        case .notRegistered:
            return .notRegistered
        case .requiresApproval:
            return .requiresApproval
        case .notFound:
            return .notRegistered
        @unknown default:
            return .notRegistered
        }
    }

    static func setEnabled(_ enabled: Bool) throws -> LoginItemState {
        guard isSupported else { throw LoginItemError.notBundled }
        let service = SMAppService.mainApp
        if enabled {
            if service.status == .enabled {
                return .enabled
            }
            do {
                try service.register()
            } catch {
                if service.status == .requiresApproval {
                    return .requiresApproval
                }
                throw error
            }
            return currentState()
        } else {
            if service.status == .notRegistered {
                return .notRegistered
            }
            do {
                try service.unregister()
            } catch {
                if service.status == .notRegistered {
                    return .notRegistered
                }
                throw error
            }
            return currentState()
        }
    }

    @MainActor
    static func openSystemSettings() {
        SMAppService.openSystemSettingsLoginItems()
    }

    static func handleCLI(arguments: [String]) -> Int32? {
        guard arguments.first == "--login-item" else { return nil }
        let subcommand = arguments.dropFirst().first ?? "status"
        switch subcommand {
        case "status":
            print(currentState().rawValue)
            fflush(stdout)
            return 0
        case "enable":
            do {
                let state = try setEnabled(true)
                print(state.rawValue)
                fflush(stdout)
                return 0
            } catch {
                fputs("\(error.localizedDescription)\n", stderr)
                fflush(stderr)
                return 1
            }
        case "disable":
            do {
                let state = try setEnabled(false)
                print(state.rawValue)
                fflush(stdout)
                return 0
            } catch {
                fputs("\(error.localizedDescription)\n", stderr)
                fflush(stderr)
                return 1
            }
        case "open-settings":
            if let url = loginItemsSettingsURL {
                NSWorkspace.shared.open(url)
            }
            return 0
        default:
            fputs("Usage: WisecocoBar --login-item <status|enable|disable|open-settings>\n", stderr)
            fflush(stderr)
            return 2
        }
    }
}
