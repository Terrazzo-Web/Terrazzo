use ironrdp::connector::AudioPlaybackMode;
use ironrdp::connector::BitmapConfig;
use ironrdp::connector::Config as ConnectorConfig;
use ironrdp::connector::Credentials;
use ironrdp::connector::DesktopSize;
use ironrdp::pdu::gcc::ConnectionType;
use ironrdp::pdu::gcc::KeyboardType;
use ironrdp::pdu::rdp::capability_sets::MajorPlatformType;
use ironrdp::pdu::rdp::client_info::CompressionType;
use ironrdp::pdu::rdp::client_info::PerformanceFlags;
use ironrdp::pdu::rdp::client_info::TimezoneInfo;

use super::RdpConfig;

/// Builds the TLS-only XRDP configuration, moved once into the connector without cloning.
///
/// IronRDP has no Default/builder for this Config. Its struct literal still requires the
/// deprecated audio boolean; the replacement audio_playback_mode explicitly disables audio.
#[expect(
    deprecated,
    reason = "IronRDP Config literals must initialize the legacy audio field"
)]
pub fn create_connector_config(config: &RdpConfig, password: String) -> ConnectorConfig {
    let autologon = !password.is_empty();
    ConnectorConfig {
        credentials: Credentials::UsernamePassword {
            username: config.username.clone(),
            password,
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
        desktop_size: DesktopSize {
            width: 1280,
            height: 720,
        },
        monitor_layout: None,
        bitmap: Some(BitmapConfig {
            lossy_compression: false,
            color_depth: 32,
            codecs: Default::default(),
            drawing_orders: true,
        }),
        client_build: 0,
        client_name: "Terrazzo".to_owned(),
        client_dir: "C:\\Windows\\System32\\mstscax.dll".to_owned(),

        platform: MajorPlatformType::UNIX,
        enable_server_pointer: false, // Use the browser cursor until custom cursors are supported.
        request_data: None,
        autologon,
        enable_audio_playback: false,
        enable_audio_capture: false,
        audio_playback_mode: Some(AudioPlaybackMode::Disabled),
        // Advertise lossless bulk compression, including older MPPC/NCRUSH algorithms.
        compression_type: Some(CompressionType::Rdp61),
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
