//! The user actions that change the firewall rule, and how their failures reach the frontend.

use tauri::AppHandle;

use super::{LanChange, LanService, Lifecycle};
use crate::core::{AppError, Result};
use crate::i18n::commands::Key;
use crate::lan::firewall::{FirewallError, Owner};

type ChangeRule = fn(Owner) -> std::result::Result<(), FirewallError>;
/// Refuses a change that could not be useful, before any prompt.
type Ready = fn(&Lifecycle) -> Result<()>;

impl LanService {
    /// Adds Plico's firewall rule, then turns LAN on. Asks for administrator approval when the
    /// rule is missing; a declined prompt changes nothing.
    pub(crate) async fn allow_firewall(&self, owner: Owner, app: AppHandle) -> Result<()> {
        let ready: Ready = |lifecycle| {
            lifecycle
                .blocking_problem()
                .map_or(Ok(()), |problem| Err(problem.into()))
        };
        let rule = self.0.discovery.firewall.allow;

        self.change_rule_then(rule, owner, ready, LanChange::Enabled(true), app)
            .await
    }

    /// Removes the firewall rule, then turns LAN off and forgets every paired device. A declined
    /// prompt changes nothing.
    pub(crate) async fn reset_with_firewall(&self, owner: Owner, app: AppHandle) -> Result<()> {
        let ready: Ready = |lifecycle| lifecycle.authorization().map(drop);
        let rule = self.0.discovery.firewall.remove;

        self.change_rule_then(rule, owner, ready, LanChange::Reset { turn_off: true }, app)
            .await
    }

    /// Owns both steps to completion even if the invoke awaiting them is dropped, so an accepted
    /// prompt always has its effect on LAN.
    async fn change_rule_then(
        &self,
        rule: ChangeRule,
        owner: Owner,
        ready: Ready,
        then: LanChange,
        app: AppHandle,
    ) -> Result<()> {
        let service = self.clone();
        tokio::spawn(async move {
            service.change_rule(rule, owner, ready).await?;
            service.change(then, app).await
        })
        .await
        .map_err(anyhow::Error::from)?
    }

    /// Runs one firewall change at a time. The prompt can stay open for minutes, so it never holds
    /// the lifecycle lock: status, edits and exit go on meanwhile.
    async fn change_rule(&self, rule: ChangeRule, owner: Owner, ready: Ready) -> Result<()> {
        let _one_at_a_time = self.0.firewall_change.lock().await;
        self.initialized().await;
        {
            let lifecycle = self.0.lifecycle.lock().await;
            if lifecycle.closing {
                return Err(AppError::user(Key::LanShuttingDown));
            }
            ready(&lifecycle)?;
        }

        tokio::task::spawn_blocking(move || rule(owner))
            .await
            .map_err(anyhow::Error::from)?
            .map_err(AppError::from)
    }
}

impl From<FirewallError> for AppError {
    fn from(error: FirewallError) -> Self {
        if matches!(error, FirewallError::Declined) {
            return AppError::Lan {
                code: "firewallDeclined",
                message: crate::i18n::text(Key::LanFirewallDeclined).to_owned(),
            };
        }

        log::warn!("LAN firewall change: {error}");
        AppError::user(Key::LanFirewallChangeFailed)
    }
}

#[cfg(test)]
mod tests;
