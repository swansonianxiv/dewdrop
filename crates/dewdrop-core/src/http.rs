//! Shared transport for allowlisted downloads. Never expose signed URLs in errors.
use std::{sync::Arc, time::Duration};

use reqwest::{RequestBuilder, StatusCode, Url, redirect};
use tokio::io::{AsyncWrite, AsyncWriteExt};

use crate::{CoreError, Result};

pub(crate) enum Size {
    Exact(u64),
    AtMost(u64, CoreError),
}

#[derive(Clone)]
pub(crate) struct Client {
    inner: reqwest::Client,
    allows: Arc<dyn Fn(&Url) -> bool + Send + Sync>,
    transport: fn(reqwest::Error) -> CoreError,
}

impl Client {
    pub(crate) fn new(
        connect_secs: u64,
        read_secs: u64,
        redirects: usize,
        allows: impl Fn(&Url) -> bool + Send + Sync + 'static,
        transport: fn(reqwest::Error) -> CoreError,
    ) -> Result<Self> {
        let allows = Arc::new(allows);
        let redirect_allowed = allows.clone();
        let builder = reqwest::Client::builder()
            .user_agent(concat!("Dewdrop/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(connect_secs))
            .read_timeout(Duration::from_secs(read_secs))
            .referer(false)
            .redirect(redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() <= redirects && redirect_allowed(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }));
        // Tests only serve synthetic data on loopback.
        #[cfg(test)]
        let builder = builder.no_proxy();
        let inner = builder.build().map_err(|e| transport(e.without_url()))?;
        Ok(Self {
            inner,
            allows,
            transport,
        })
    }

    pub(crate) fn get(&self, url: &str) -> Result<RequestBuilder> {
        let url = Url::parse(url)
            .ok()
            .filter(|url| (self.allows)(url))
            .ok_or(CoreError::InvalidDownloadUrl)?;
        Ok(self.inner.get(url))
    }

    pub(crate) async fn download_to_vec(
        &self,
        request: RequestBuilder,
        size: Size,
    ) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.download(request, size, &mut bytes).await?;
        Ok(bytes)
    }

    pub(crate) async fn download_to_file(
        &self,
        request: RequestBuilder,
        size: Size,
        file: std::fs::File,
    ) -> Result<()> {
        self.download(request, size, &mut tokio::fs::File::from_std(file))
            .await
    }

    async fn download(
        &self,
        request: RequestBuilder,
        size: Size,
        dest: &mut (impl AsyncWrite + Unpin),
    ) -> Result<()> {
        let transport = |e: reqwest::Error| (self.transport)(e.without_url());
        let mut response = request
            .send()
            .await
            .map_err(transport)?
            .error_for_status()
            .map_err(transport)?;
        if response.status() != StatusCode::OK {
            return Err(CoreError::InvalidDownloadUrl);
        }
        let (limit, exact, size_error) = match size {
            Size::Exact(n) => (n, true, CoreError::DownloadSize(n)),
            Size::AtMost(n, error) => (n, false, error),
        };
        if response
            .content_length()
            .is_some_and(|n| n > limit || (exact && n != limit))
        {
            return Err(size_error);
        }
        let mut remaining = limit;
        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            let Some(left) = remaining.checked_sub(chunk.len() as u64) else {
                return Err(size_error);
            };
            remaining = left;
            dest.write_all(&chunk).await?;
        }
        if exact && remaining != 0 {
            return Err(size_error);
        }
        dest.flush().await?;
        Ok(())
    }
}
