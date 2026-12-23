//! Plain GET requests over Windows' own HTTP stack.

use std::time::Duration;

use anyhow::{Result, ensure};
use windows::{
    Foundation::Uri,
    Web::Http::{HttpClient, HttpStatusCode},
    core::{HSTRING, h},
};

use crate::platform::winrt::wait_with_progress;

const TIMEOUT: Duration = Duration::from_secs(10);

/// Blocks. The thread must have joined an apartment.
pub fn get(url: &str) -> Result<String> {
    let client = HttpClient::new()?;
    client
        .DefaultRequestHeaders()?
        .UserAgent()?
        .TryParseAdd(h!("taskbar-media-widget/0.1"))?;
    let uri = Uri::CreateUri(&HSTRING::from(url))?;
    let response = wait_with_progress(&client.GetAsync(&uri)?, TIMEOUT)?;
    let status = response.StatusCode()?;
    ensure!(
        status == HttpStatusCode::Ok,
        "{} answered {status:?}",
        uri.Host()?.to_string_lossy()
    );
    // Not `ReadAsStringAsync`, which guesses the encoding of a response that
    // doesn't declare one.
    let buffer = wait_with_progress(&response.Content()?.ReadAsBufferAsync()?, TIMEOUT)?;
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer)?;
    let mut bytes = vec![0; buffer.Length()? as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(String::from_utf8(bytes)?)
}

pub fn escape(text: &str) -> Result<String> {
    Ok(Uri::EscapeComponent(&HSTRING::from(text))?.to_string_lossy())
}
