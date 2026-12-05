/// Dynamic [CertificateConfig].
use std::sync::Arc;

use openssl::x509::X509;
use openssl::x509::store::X509Store;

use super::CertificateConfig;
use super::X509CertificateInfo;
use crate::dynamic_config::DynamicConfig;
use crate::security_configuration::trusted_store::TrustedStoreConfig;

/// Adaptor for [CertificateConfig] based on a certificate configured [dynamically](DynamicConfig).
pub struct DynamicCertificate<C>(Arc<DynamicConfig<C>>);

impl<C> From<Arc<DynamicConfig<C>>> for DynamicCertificate<C> {
    fn from(value: Arc<DynamicConfig<C>>) -> Self {
        Self(value)
    }
}

impl<C: CertificateConfig> CertificateConfig for DynamicCertificate<C> {
    type Error = C::Error;

    fn intermediates(&self) -> Result<Arc<Vec<X509>>, Self::Error> {
        self.0.with(|config| config.intermediates())
    }

    fn certificate(&self) -> Result<Arc<X509CertificateInfo>, Self::Error> {
        self.0.with(|config| config.certificate())
    }

    fn is_dynamic(&self) -> bool {
        true
    }
}

impl<C: TrustedStoreConfig> TrustedStoreConfig for DynamicCertificate<C> {
    type Error = C::Error;

    fn root_certificates(&self) -> Result<Arc<X509Store>, Self::Error> {
        self.0.with(|config| config.root_certificates())
    }
}

impl<C: Clone + std::fmt::Debug> std::fmt::Debug for DynamicCertificate<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("DynamicCertificate")
            .field(&self.0.get())
            .finish()
    }
}
