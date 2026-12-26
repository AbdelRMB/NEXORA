//! Notifications of Windows: shown in the corner of the screen, then kept
//! in its notification centre while NEXORA runs. Always silent: the sound is
//! played apart, with the notifications shown inside NEXORA too.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use nexora_core::AppError;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::core::HSTRING;

/// Notifications whose click is still followed, at most.
const MAX_LIVE: usize = 20;

/// The notifications of an application.
#[derive(Debug)]
pub struct Toasts {
    /// `None`: Windows knows the package.
    app_id: Option<HSTRING>,
    /// Windows only reports the clicks of the notifications kept here.
    live: Mutex<VecDeque<ToastNotification>>,
}

#[allow(clippy::needless_pass_by_value, reason = "for map_err")]
fn failed(e: windows::core::Error) -> AppError {
    AppError::internal(format!("cannot show a notification of Windows: {e}"))
}

/// Text inside an XML element: characters XML refuses are dropped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' | '\t' => out.push(' '),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn xml(title: &str, body: &str) -> String {
    let body = if body.is_empty() {
        String::new()
    } else {
        format!("<text>{}</text>", escape(body))
    };
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text>{body}</binding></visual>\
         <audio silent=\"true\"/></toast>",
        escape(title)
    )
}

fn set_value(key: &HSTRING, name: &str, value: &str) -> Result<(), AppError> {
    let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = u32::try_from(data.len() * 2).map_err(AppError::internal)?;
    // SAFETY: `key` and the name are valid wide strings; `data` is a
    // null-terminated wide string of `bytes` bytes, alive for the call.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            &HSTRING::from(name),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            bytes,
        )
    };
    status.ok().map_err(failed)
}

impl Toasts {
    /// Tells Windows the name and the icon (a PNG file) shown with the
    /// notifications of `app_id`, for the current user.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the registry refuses.
    pub fn register(app_id: &str, name: &str, icon: &Path) -> Result<Self, AppError> {
        let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{app_id}"));
        set_value(&key, "DisplayName", name)?;
        set_value(&key, "IconUri", &icon.to_string_lossy())?;
        Ok(Self {
            app_id: Some(HSTRING::from(app_id)),
            live: Mutex::default(),
        })
    }

    /// The notifications of a copy installed as a package: Windows takes
    /// its name and its icon there.
    #[must_use]
    pub fn packaged() -> Self {
        Self {
            app_id: None,
            live: Mutex::default(),
        }
    }

    /// Shows a notification; `on_click` runs on a thread of Windows when it
    /// is clicked. Nothing shows when the user turned them off in Windows.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if Windows refuses it.
    pub fn show(
        &self,
        title: &str,
        body: &str,
        on_click: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), AppError> {
        let document = XmlDocument::new().map_err(failed)?;
        document
            .LoadXml(&HSTRING::from(xml(title, body)))
            .map_err(failed)?;
        let toast = ToastNotification::CreateToastNotification(&document).map_err(failed)?;
        toast
            .Activated(&TypedEventHandler::new(move |_, _| {
                on_click();
                Ok(())
            }))
            .map_err(failed)?;
        match &self.app_id {
            Some(id) => ToastNotificationManager::CreateToastNotifierWithId(id),
            None => ToastNotificationManager::CreateToastNotifier(),
        }
        .and_then(|notifier| notifier.Show(&toast))
        .map_err(failed)?;
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        if live.len() == MAX_LIVE {
            live.pop_front();
        }
        live.push_back(toast);
        Ok(())
    }

    /// Removes them from the notification centre of Windows: once NEXORA is
    /// closed, a click there would do nothing.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if Windows refuses.
    pub fn clear(&self) -> Result<(), AppError> {
        ToastNotificationManager::History()
            .and_then(|h| match &self.app_id {
                Some(id) => h.ClearWithId(id),
                None => h.Clear(),
            })
            .map_err(failed)
    }
}

/// Plays the sound of the notifications of Windows, without waiting.
pub fn beep() {
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
    // SAFETY: the call takes a flag and no pointer. A computer without
    // sound only answers an error.
    let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_cannot_break_the_xml() {
        let made = xml("a <b> & \"c\"\u{0}", "line\nnext");
        assert!(made.contains("<text>a &lt;b&gt; &amp; \"c\"</text><text>line next</text>"));
        assert_eq!(xml("t", "").matches("<text>").count(), 1);
        // Windows reads it.
        let document = XmlDocument::new().unwrap();
        document.LoadXml(&HSTRING::from(made)).unwrap();
    }

    /// Shows a real notification and removes it: run by hand
    /// (`cargo test -p nexora-platform -- --ignored toast`).
    #[test]
    #[ignore = "writes the registry of the current user and shows a notification"]
    fn a_notification_is_shown() {
        let toasts = Toasts::register("com.nexora.app.test", "NEXORA test", Path::new("")).unwrap();
        toasts.show("Title", "Body", || {}).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        toasts.clear().unwrap();
    }
}
