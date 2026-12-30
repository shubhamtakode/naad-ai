use async_trait::async_trait;
use naad_core::NaadConfig;
use tokio::process::Command;
use tracing::info;

#[async_trait]
pub trait Notifier: Send + Sync {
    fn id(&self) -> &'static str;
    async fn notify(&self, title: &str, body: &str) -> anyhow::Result<()>;
}

pub struct LogNotifier;

#[async_trait]
impl Notifier for LogNotifier {
    fn id(&self) -> &'static str {
        "log"
    }

    async fn notify(&self, title: &str, body: &str) -> anyhow::Result<()> {
        info!(title, body, "notification");
        Ok(())
    }
}

pub struct DesktopNotifier;

#[async_trait]
impl Notifier for DesktopNotifier {
    fn id(&self) -> &'static str {
        "desktop"
    }

    async fn notify(&self, title: &str, body: &str) -> anyhow::Result<()> {
        #[cfg(target_os = "linux")]
        {
            let status = Command::new("notify-send")
                .arg(title)
                .arg(body)
                .status()
                .await;
            if status.is_ok() && status.unwrap().success() {
                return Ok(());
            }
        }
        #[cfg(target_os = "windows")]
        {
            let script = format!(
                "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 $template = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
                 $xml = [xml]$template.GetXml(); $xml.toast.visual.binding.text[0].AppendChild($xml.CreateTextNode('{}')) | Out-Null; \
                 $xml.toast.visual.binding.text[1].AppendChild($xml.CreateTextNode('{}')) | Out-Null; \
                 $toast = [Windows.UI.Notifications.ToastNotification]::new($template); \
                 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Naad').Show($toast);",
                title.replace('\'', "''"),
                body.replace('\'', "''")
            );
            let _ = Command::new("powershell")
                .args(["-NoProfile", "-Command", &script])
                .status()
                .await;
            return Ok(());
        }
        LogNotifier.notify(title, body).await
    }
}

pub fn build_notifier(cfg: &NaadConfig) -> Box<dyn Notifier> {
    match cfg.providers.notifier.as_str() {
        "log" => Box::new(LogNotifier),
        _ => Box::new(DesktopNotifier),
    }
}