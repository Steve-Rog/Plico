use serde::Serialize;
use tauri::State;

use crate::core::Result;
use crate::db::pinboard_rules::{self, PinboardRule, PinboardRuleInput};
use crate::db::DatabaseState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinboardRuleView {
    rule_match_key: String,
    #[serde(flatten)]
    rule: PinboardRule,
}

impl From<PinboardRule> for PinboardRuleView {
    fn from(rule: PinboardRule) -> Self {
        Self {
            rule_match_key: pinboard_rules::app_match_key(rule.platform, &rule.app_key),
            rule,
        }
    }
}

#[tauri::command]
pub async fn list_automatic_pinboard_rules(
    db: State<'_, DatabaseState>,
) -> Result<Vec<PinboardRuleView>> {
    let rules = pinboard_rules::list_rules(&db.pool().await).await?;
    Ok(rules.into_iter().map(PinboardRuleView::from).collect())
}

#[tauri::command]
pub async fn create_automatic_pinboard_rule(
    db: State<'_, DatabaseState>,
    input: PinboardRuleInput,
) -> Result<PinboardRuleView> {
    pinboard_rules::create_rule(&db.pool().await, input)
        .await
        .map(PinboardRuleView::from)
}

#[tauri::command]
pub async fn update_automatic_pinboard_rule(
    db: State<'_, DatabaseState>,
    id: String,
    input: PinboardRuleInput,
) -> Result<PinboardRuleView> {
    pinboard_rules::update_rule(&db.pool().await, &id, input)
        .await
        .map(PinboardRuleView::from)
}

#[tauri::command]
pub async fn delete_automatic_pinboard_rule(
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<()> {
    pinboard_rules::delete_rule(&db.pool().await, &id).await
}
