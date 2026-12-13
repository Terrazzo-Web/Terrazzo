use ironrdp::connector::Credentials;
use ironrdp::connector::{self};
use ironrdp::pdu::gcc::ConnectionType;
use ironrdp::pdu::gcc::KeyboardType;
use ironrdp::pdu::rdp::capability_sets::MajorPlatformType;
use ironrdp::pdu::rdp::client_info::PerformanceFlags;
use ironrdp::pdu::rdp::client_info::TimezoneInfo;

use super::RdpConfig;

// TODO: Document public functions. Use intention-revealing name as 'build' is too generic.
// TODO: Justify where deprecated code is being used, there must be a really good reason to use deprecated stuff that will go out of support and break in future dependency upgrades
// TODO: this connector::Config does implement clone but it is too big to be cheaply clonable, wrap it in an Arc/Rc before cloning if we clone it a lot.
#[allow(deprecated)]
pub fn build(config: &RdpConfig) -> connector::Config {
    connector::Config {
        credentials: Credentials::UsernamePassword {
            username: config.username.clone(),
            password: config.password.clone(),
        },
        domain: None,
        enable_tls: true,
        enable_credssp: false,
        enable_standard_rdp_security: false,
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_layout: 0,
        keyboard_functional_keys_count: 12,
        connection_type: ConnectionType::Lan,
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        desktop_size: connector::DesktopSize {
            width: 1280,
            height: 720,
        },
        monitor_layout: None,
        bitmap: Some(connector::BitmapConfig {
            lossy_compression: false,
            color_depth: 32,
            codecs: Default::default(),
            drawing_orders: true,
        }),
        client_build: 0,
        client_name: "Terrazzo".to_owned(),
        client_dir: "C:\\Windows\\System32\\mstscax.dll".to_owned(),

        platform: MajorPlatformType::UNIX,
        enable_server_pointer: false, // Disable custom pointers (there is no user interaction anyway).
        request_data: None,
        autologon: !config.password.is_empty(),
        enable_audio_playback: false,
        enable_audio_capture: false,
        audio_playback_mode: None,
        compression_type: None,
        pointer_software_rendering: true,
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: false,
        rdp_version: ironrdp::pdu::gcc::RdpVersion::V5_PLUS,
        performance_flags: PerformanceFlags::default(),
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        hardware_id: None,
        license_cache: None,
        timezone_info: TimezoneInfo::default(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: ironrdp::pdu::rdp::capability_sets::RailSupportLevel::empty(),
    }
}
