/// Dynamic [CertificateConfig].
use std::sync::Arc;

use openssl::x509::X509;
use openssl::x509::store::X509Store;
use tokio::sync::watch;

use super::CertificateConfig;
use super::X509CertificateInfo;
use crate::security_configuration::trusted_store::TrustedStoreConfig;

/// Adaptor for [CertificateConfig] based on a certificate configured [dynamically](DynamicConfig).
#[derive(Clone)]
pub struct DynamicCertificate<C>(watch::Receiver<C>);

impl<C> From<watch::Receiver<C>> for DynamicCertificate<C> {
    fn from(value: watch::Receiver<C>) -> Self {
        Self(value)
    }
}

impl<C: CertificateConfig> CertificateConfig for DynamicCertificate<C> {
    type Error = C::Error;

    fn intermediates(&self) -> Result<Arc<Vec<X509>>, Self::Error> {
        self.0.borrow().intermediates()
    }

    fn certificate(&self) -> Result<Arc<X509CertificateInfo>, Self::Error> {
        self.0.borrow().certificate()
    }

    fn is_dynamic(&self) -> bool {
        true
    }
}

impl<C: TrustedStoreConfig> TrustedStoreConfig for DynamicCertificate<C> {
    type Error = C::Error;

    fn root_certificates(&self) -> Result<Arc<X509Store>, Self::Error> {
        self.0.borrow().root_certificates()
    }
}

impl<C: std::fmt::Debug> std::fmt::Debug for DynamicCertificate<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("DynamicCertificate")
            .field(&self.0.borrow())
            .finish()
    }
}
