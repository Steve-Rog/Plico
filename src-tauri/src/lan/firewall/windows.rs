//! Reads and changes Windows Firewall rules through its COM API.
//!
//! A change runs inside Windows' own firewall object, elevated by the COM elevation moniker: Plico
//! itself is never elevated, so no second process and no command line exist to tamper with. Nothing
//! from the frontend reaches the elevated object, and it lives only for one action.

use windows::core::{w, ComInterface, BSTR, HRESULT};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, VARIANT_TRUE};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NetFwPolicy2, NetFwRule, NET_FW_ACTION_ALLOW,
    NET_FW_MODIFY_STATE, NET_FW_MODIFY_STATE_GP_OVERRIDE, NET_FW_MODIFY_STATE_INBOUND_BLOCKED,
    NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_IN,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoGetObject, BIND_OPTS, BIND_OPTS2, BIND_OPTS3, CLSCTX_INPROC_SERVER,
    CLSCTX_LOCAL_SERVER,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_DISPATCH, VT_UNKNOWN};

use super::rules::{self, Rule};
use super::{Access, FirewallError, Owner};
use crate::admin::without_verbatim_prefix;
use crate::core::com::ComScope;

const RULE_DESCRIPTION: &str =
    "Lets devices on the same network reach Plico. Only paired devices can exchange cards.";

impl From<windows::core::Error> for FirewallError {
    fn from(error: windows::core::Error) -> Self {
        if error.code() == HRESULT::from(ERROR_CANCELLED) {
            return Self::Declined;
        }
        Self::System(format!("0x{:08X}", error.code().0))
    }
}

/// Never prompts. A firewall that cannot be read counts as a missing rule, so nothing binds.
pub(super) fn check() -> Access {
    let _com = ComScope::enter();
    let access = current_program().and_then(|program| {
        let policy = local_policy()?;
        if !rules::allowed(&rules_of(&policy, &program)?, &program) {
            return Ok(Access::RuleMissing);
        }
        // SAFETY: a plain COM call on a live interface.
        Ok(with_rule(unsafe { policy.LocalPolicyModifyState() }?))
    });

    access.unwrap_or_else(|error| {
        log::warn!("LAN firewall check: {error}");
        Access::RuleMissing
    })
}

/// What the rule is worth, given whether local rules take effect on the active networks.
fn with_rule(state: NET_FW_MODIFY_STATE) -> Access {
    match state {
        NET_FW_MODIFY_STATE_GP_OVERRIDE => Access::Managed,
        NET_FW_MODIFY_STATE_INBOUND_BLOCKED => Access::InboundBlocked,
        _ => Access::Open,
    }
}

/// Removes the rules Plico's one replaces, then adds it. Prompts only when something must change.
/// A failure in between leaves no rule, so LAN stays off.
pub(super) fn allow(owner: Owner) -> Result<(), FirewallError> {
    let _com = ComScope::enter();
    allow_program(&current_program()?, owner)
}

/// Removes Plico's rule and every other that opens or blocks the whole program. Prompts only if one exists.
pub(super) fn remove(owner: Owner) -> Result<(), FirewallError> {
    let _com = ComScope::enter();
    let program = current_program()?;
    if !has_rules_to_remove(&program)? {
        return Ok(());
    }

    remove_rules(&elevated_rules(owner)?, &program)?;

    if has_rules_to_remove(&program)? {
        return Err(FirewallError::NotEffective);
    }
    Ok(())
}

fn allow_program(program: &str, owner: Owner) -> Result<(), FirewallError> {
    if rules::allowed(&rules_of(&local_policy()?, program)?, program) {
        return Ok(());
    }

    let elevated = elevated_rules(owner)?;
    remove_rules(&elevated, program)?;
    // SAFETY: a plain COM call on live interfaces.
    unsafe { elevated.Add(&new_rule(program)?) }?;

    if !rules::allowed(&rules_of(&local_policy()?, program)?, program) {
        return Err(FirewallError::NotEffective);
    }
    Ok(())
}

fn has_rules_to_remove(program: &str) -> Result<bool, FirewallError> {
    Ok(rules_of(&local_policy()?, program)?
        .iter()
        .any(|rule| rules::to_remove(rule, program)))
}

/// The running executable as the firewall stores it: full path, links resolved.
fn current_program() -> Result<String, FirewallError> {
    std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map(|path| without_verbatim_prefix(&path.to_string_lossy()))
        .map_err(|error| FirewallError::System(format!("program path: {:?}", error.kind())))
}

fn local_policy() -> Result<INetFwPolicy2, FirewallError> {
    // SAFETY: COM is joined by the caller; the object is released on drop.
    Ok(unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }?)
}

/// The rule list of Windows' firewall object running elevated. Raises the administrator prompt.
fn elevated_rules(owner: Owner) -> Result<INetFwRules, FirewallError> {
    let options = BIND_OPTS3 {
        Base: BIND_OPTS2 {
            Base: BIND_OPTS {
                cbStruct: std::mem::size_of::<BIND_OPTS3>() as u32,
                ..Default::default()
            },
            dwClassContext: CLSCTX_LOCAL_SERVER.0,
            ..Default::default()
        },
        hwnd: HWND(owner.unwrap_or_default()),
    };
    // The class id is `NetFwPolicy2` (checked by a test).
    let moniker = w!("Elevation:Administrator!new:{E2B3C97F-6AE1-41AC-817A-F6F92166D7DD}");

    // SAFETY: `BIND_OPTS3` starts with `BIND_OPTS` and `cbStruct` gives its real size, as COM
    // requires. `options` outlives the call.
    unsafe {
        let policy: INetFwPolicy2 = CoGetObject(
            moniker,
            Some(std::ptr::from_ref(&options).cast::<BIND_OPTS>()),
        )?;
        Ok(policy.Rules()?)
    }
}

fn new_rule(program: &str) -> Result<INetFwRule, FirewallError> {
    // SAFETY: plain COM calls on a live interface. The protocol comes before anything that
    // depends on it; ports, local addresses and interfaces keep their "any" default.
    unsafe {
        let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
        rule.SetName(&BSTR::from(rules::RULE_NAME))?;
        rule.SetDescription(&BSTR::from(RULE_DESCRIPTION))?;
        rule.SetApplicationName(&BSTR::from(program))?;
        rule.SetProtocol(rules::TCP)?;
        rule.SetDirection(NET_FW_RULE_DIR_IN)?;
        rule.SetAction(NET_FW_ACTION_ALLOW)?;
        rule.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
        rule.SetRemoteAddresses(&BSTR::from(rules::LOCAL_SUBNET))?;
        rule.SetEnabled(VARIANT_TRUE)?;
        Ok(rule)
    }
}

/// COM removes by name and different programs share names, so each rule first gets a unique one.
fn remove_rules(list: &INetFwRules, program: &str) -> Result<(), FirewallError> {
    for (object, rule) in read(list, program)? {
        if !rules::to_remove(&rule, program) {
            continue;
        }
        let unique = BSTR::from(format!("{}{}", rules::REMOVAL_PREFIX, uuid::Uuid::new_v4()));
        // SAFETY: plain COM calls on live interfaces.
        unsafe {
            object.SetName(&unique)?;
            list.Remove(&unique)?;
        }
    }
    Ok(())
}

fn rules_of(policy: &INetFwPolicy2, program: &str) -> Result<Vec<Rule>, FirewallError> {
    // SAFETY: a plain COM call on a live interface.
    let list = unsafe { policy.Rules() }?;
    Ok(read(&list, program)?
        .into_iter()
        .map(|(_, rule)| rule)
        .collect())
}

/// The rules that name `program`, with their objects. Other programs' rules are read no further
/// than their path, and one without a readable path is not ours.
fn read(list: &INetFwRules, program: &str) -> Result<Vec<(INetFwRule, Rule)>, FirewallError> {
    let mut found = Vec::new();
    // SAFETY: plain COM calls on live interfaces.
    let items: IEnumVARIANT = unsafe { list._NewEnum() }?.cast()?;

    while let Some(object) = next_rule(&items)? {
        // SAFETY: as above.
        let path = unsafe { object.ApplicationName() }.unwrap_or_default();
        if rules::same_program(&path.to_string(), program) {
            let rule = copy(&object)?;
            found.push((object, rule));
        }
    }
    Ok(found)
}

fn next_rule(items: &IEnumVARIANT) -> Result<Option<INetFwRule>, FirewallError> {
    let mut slot = [VARIANT::default()];
    let mut fetched = 0;
    // SAFETY: one writable VARIANT is passed and cleared once, after its interface was
    // referenced by `cast`. The union is read only as the type `vt` declares.
    unsafe {
        items.Next(&mut slot, &mut fetched).ok()?;
        if fetched == 0 {
            return Ok(None);
        }
        let value = &slot[0].Anonymous.Anonymous;
        let rule = match value.vt {
            VT_DISPATCH => value.Anonymous.pdispVal.as_ref().map(|item| item.cast()),
            VT_UNKNOWN => value.Anonymous.punkVal.as_ref().map(|item| item.cast()),
            _ => None,
        };
        VariantClear(&mut slot[0])?;
        match rule {
            Some(rule) => Ok(Some(rule?)),
            None => Err(FirewallError::System("unexpected rule type".to_owned())),
        }
    }
}

fn copy(rule: &INetFwRule) -> Result<Rule, FirewallError> {
    // SAFETY: plain COM calls on a live interface.
    unsafe {
        Ok(Rule {
            name: rule.Name()?.to_string(),
            program: rule.ApplicationName()?.to_string(),
            inbound: rule.Direction()? == NET_FW_RULE_DIR_IN,
            allow: rule.Action()? == NET_FW_ACTION_ALLOW,
            enabled: rule.Enabled()?.as_bool(),
            profiles: rule.Profiles()?,
            protocol: rule.Protocol()?,
            local_ports: rule.LocalPorts()?.to_string(),
            remote_ports: rule.RemotePorts()?.to_string(),
            local_addresses: rule.LocalAddresses()?.to_string(),
            remote_addresses: rule.RemoteAddresses()?.to_string(),
            interface_types: rule.InterfaceTypes()?.to_string(),
        })
    }
}

#[cfg(test)]
mod tests;
