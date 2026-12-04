use serde::Serialize;
use tokio::sync::watch;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateCheck {
    Checking {
        current_version: String,
    },
    Current {
        current_version: String,
        latest_version: String,
    },
    UpdateAvailable {
        current_version: String,
        latest_version: String,
        install_command: String,
        message: String,
    },
    Unavailable {
        current_version: String,
        message: String,
    },
}

impl UpdateCheck {
    pub fn message(&self) -> String {
        match self {
            Self::Checking { current_version } => {
                format!("The update check for sift-cli {current_version} is not complete.")
            }
            Self::Current {
                current_version,
                latest_version,
            } => format!("sift-cli {current_version} is current; latest is {latest_version}."),
            Self::UpdateAvailable { message, .. } | Self::Unavailable { message, .. } => {
                message.clone()
            }
        }
    }

    pub(crate) fn is_checking(&self) -> bool {
        matches!(self, Self::Checking { .. })
    }

    pub(crate) fn update_message(&self) -> Option<&str> {
        match self {
            Self::UpdateAvailable { message, .. } => Some(message),
            _ => None,
        }
    }
}

pub type UpdateCheckReceiver = watch::Receiver<UpdateCheck>;
