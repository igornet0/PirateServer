//! Shared deploy client logic (CLI binary + desktop).

pub mod board;
pub mod connect_proxy;
pub mod dns_relay;
pub mod endpoint_resolve;
pub mod system_tunnel;
pub mod singbox_tunnel;
pub mod system_dns;
pub mod system_routes;
pub mod transport_security;
pub mod proxy_trace;
pub mod bypass;
pub mod bundle_inspect;
pub mod bypass_groups;
pub mod auth_vpn;
pub mod connection_pair;
pub mod bootstrap_apply;
pub mod catalog_transport;
pub mod config;
pub mod connection_manager;
pub mod default_rules;
pub mod grpc_transport;
pub mod host_cmd_vars;
pub mod quic;
pub mod local_uninstall;
pub mod metrics_collector;
pub mod ops;
pub mod p2p_guard;
pub mod routing;
pub mod routing_rules;
pub mod settings;
pub mod tls_profile;
pub mod udp_relay;
pub mod upload;
pub mod proxy_test;
pub mod http_ping;
pub mod project_control;
pub mod local_pipeline;
pub mod project_registry;
pub mod network_access;
pub mod ssl;
pub mod project_root;
pub mod preflight;
pub mod validate_remote;
pub mod check_deploy;

/// Stable API for the desktop shell: local HTTP CONNECT proxy (`board`) and settings.
pub mod internet_proxy {
    pub use crate::board::run_board;
    pub use crate::endpoint_resolve::{
        board_grpc_traffic_base, resolve_board_endpoint, resolve_board_endpoint_with_timeout,
        resolve_general_endpoint, traffic_base_from_endpoint,
    };
    pub use crate::system_tunnel::run_system_tunnel;
    pub use crate::singbox_tunnel::run_singbox_tunnel;
    pub use crate::proxy_trace::{
        compact_grpc_endpoint_for_log, trace_log, ProxyTraceBuffer, ProxyTraceEntry,
    };
    pub use crate::connection_manager::ConnectionManager;
    pub use crate::default_rules::{
        compile_default_rules, parse_rule_bundle_json, read_rule_bundle_file, serialize_rule_bundle_json,
        validate_default_rules_json, CompiledDefaultRules, DefaultRulesPaths, RuleBundleEdit,
    };
    pub use crate::routing_rules::{tunnel_decision, TunnelDecision};
    pub use crate::settings::{
        default_settings_path, global_settings, init_global_settings, load_settings_from_path,
        BoardConfig, GlobalSettings, SettingsFile, SettingsSnapshot,
    };
}

pub use bundle_inspect::{inspect_bundle_path, inspect_bundle_tar_gz, BundleProfile};
pub use ops::{
    build_chunks, build_chunks_with_manifest, build_server_stack_chunks, default_version,
    pack_directory, pack_release_sources, pack_release_sources_to_path, read_or_pack_bundle,
    validate_version as validate_version_label,
};
pub use upload::{
    deploy_directory, deploy_directory_with_progress, fetch_server_stack_info,
    pack_directory_for_deploy, set_artifact_upload_cancel, set_server_stack_upload_cancel,
    upload_artifact, upload_artifact_from_async_read, upload_artifact_with_manifest,
    upload_packed_tar_gz_grpc, upload_server_stack_artifact,
    upload_server_stack_artifact_with_progress, DeployProgressEvent, DeploySummary,
    PackedDeployArtifact,
};
pub use project_control::{init_project, scan_project, ScanReport};
pub use network_access::{
    apply_detected_services_to_manifest, detect_services, generate_proxy_config,
    resolve_proxy_route_upstream, validate_deploy, DeployValidationReport, DetectedService,
    NginxDeployStateView, ServiceDetectionReport,
};
pub use local_pipeline::{
    apply_generated_files, ensure_dockerfile, run_build, run_test, test_local_docker, StepResult,
};
pub use host_cmd_vars::{
    fetch_server_has_app_release, fetch_server_host_cmd_vars, host_cmd_vars_from_server_stack_info,
    resolve_deploy_cmd_vars_async, resolve_deploy_cmd_vars_for_pack,
    resolve_release_output_paths, resolve_release_output_paths_for_deploy, server_has_app_release,
};
pub use project_registry::{
    list_project_registry_entries, list_projects, record_deploy_for_project_root, register,
    register_from_pirate_toml_dir, remove as remove_project_registry, resolve_path,
    ProjectRegistryEntry,
};
pub use project_root::{require_project_root, require_project_root_at};
pub use preflight::{
    host_services_offline_summary, run_projects_preflight, HostServicesCompatSummary,
    PreflightItem, ProjectsPreflightReport,
};
pub use validate_remote::validate_deploy_remote;
pub use check_deploy::{
    print_check_deploy_report, resolve_release_version, run_check_deploy, CheckDeployOptions,
    CheckDeployReport,
};
