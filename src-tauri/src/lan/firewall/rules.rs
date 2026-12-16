//! Decides which firewall rules are Plico's, which ones block it and which ones to remove.

/// Also how an older rule of ours is recognized, so it must not change between versions.
pub(super) const RULE_NAME: &str = "Plico LAN sharing";
pub(super) const LOCAL_SUBNET: &str = "LocalSubnet";
/// Starts the unique name a rule gets just before its removal, so one left behind by a failed
/// removal is still recognized.
pub(super) const REMOVAL_PREFIX: &str = "Plico removal ";

pub(super) const TCP: i32 = 6;
const ANY_PROTOCOL: i32 = 256;
const DOMAIN_PRIVATE_PUBLIC: i32 = 0b111;

/// A plain copy of the firewall rule fields that matter here.
#[derive(Clone, Debug)]
pub(super) struct Rule {
    pub(super) name: String,
    pub(super) program: String,
    pub(super) inbound: bool,
    pub(super) allow: bool,
    pub(super) enabled: bool,
    pub(super) profiles: i32,
    pub(super) protocol: i32,
    pub(super) local_ports: String,
    pub(super) remote_ports: String,
    pub(super) local_addresses: String,
    pub(super) remote_addresses: String,
    pub(super) interface_types: String,
}

impl Rule {
    /// The full path decides, so another program or another Plico install never matches.
    fn is_inbound_for(&self, program: &str) -> bool {
        self.inbound && same_program(&self.program, program)
    }

    /// The rule Plico adds: TCP from the local subnet, on every network and interface.
    fn is_ours(&self) -> bool {
        self.enabled
            && self.allow
            && self.protocol == TCP
            && self.profiles & DOMAIN_PRIVATE_PUBLIC == DOMAIN_PRIVATE_PUBLIC
            && self.remote_addresses.eq_ignore_ascii_case(LOCAL_SUBNET)
            && is_any(&self.local_ports)
            && is_any(&self.remote_ports)
            && is_any(&self.local_addresses)
            && is_any_interface(&self.interface_types)
    }

    /// What the Windows prompt creates, allowed or not: the whole program and any address.
    fn is_wide(&self) -> bool {
        is_any(&self.local_ports) && is_any(&self.remote_addresses)
    }

    /// Keeps the local subnet out on at least one network. A block on one address, port or on UDP
    /// does not: it is the user's choice and LAN works around it.
    fn blocks_lan(&self) -> bool {
        !self.allow
            && [TCP, ANY_PROTOCOL].contains(&self.protocol)
            && is_any(&self.local_ports)
            && is_any(&self.remote_ports)
            && is_any(&self.local_addresses)
            && (is_any(&self.remote_addresses)
                || self
                    .remote_addresses
                    .split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case(LOCAL_SUBNET)))
    }

    fn has_our_name(&self) -> bool {
        self.name == RULE_NAME || self.name.starts_with(REMOVAL_PREFIX)
    }
}

/// Full paths, compared as Windows does: without case.
pub(super) fn same_program(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

/// Whether the rules let the local subnet reach `program`. A block rule wins over any allow rule.
pub(super) fn allowed(rules: &[Rule], program: &str) -> bool {
    let own = || {
        rules
            .iter()
            .filter(|rule| rule.enabled && rule.is_inbound_for(program))
    };

    own().any(Rule::is_ours) && !own().any(Rule::blocks_lan)
}

/// Whether `rule` must go when Plico's rule is added again or removed: ours, what the Windows prompt
/// created, and whatever keeps the local subnet out. Other narrow rules written by hand stay.
pub(super) fn to_remove(rule: &Rule, program: &str) -> bool {
    rule.is_inbound_for(program) && (rule.has_our_name() || rule.is_wide() || rule.blocks_lan())
}

fn is_any(value: &str) -> bool {
    value.is_empty() || value == "*"
}

fn is_any_interface(value: &str) -> bool {
    value.is_empty() || value.eq_ignore_ascii_case("All")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = r"C:\Apps\Plico\Plico.exe";

    fn ours() -> Rule {
        Rule {
            name: RULE_NAME.to_owned(),
            program: PROGRAM.to_owned(),
            inbound: true,
            allow: true,
            enabled: true,
            profiles: i32::MAX,
            protocol: TCP,
            local_ports: "*".to_owned(),
            remote_ports: "*".to_owned(),
            local_addresses: "*".to_owned(),
            remote_addresses: LOCAL_SUBNET.to_owned(),
            interface_types: "All".to_owned(),
        }
    }

    /// One of the two rules Windows adds when its own prompt is answered.
    fn prompt_made(allow: bool, protocol: i32) -> Rule {
        Rule {
            name: "plico.exe".to_owned(),
            program: PROGRAM.to_lowercase(),
            allow,
            profiles: 0b100,
            protocol,
            remote_addresses: "*".to_owned(),
            ..ours()
        }
    }

    #[test]
    fn the_uninstaller_deletes_the_rule_by_the_same_name() {
        let hooks = include_str!("../../../windows/hooks.nsh");
        assert!(hooks.contains(&format!("delete rule name=\"{RULE_NAME}\"")));
    }

    #[test]
    fn our_rule_allows_the_program_in_any_path_case() {
        assert!(allowed(&[ours()], PROGRAM));
        assert!(allowed(&[ours()], &PROGRAM.to_uppercase()));
        assert!(!allowed(&[], PROGRAM));
        assert!(!allowed(&[ours()], r"C:\Other\Plico.exe"));
    }

    #[test]
    fn a_narrower_or_wider_rule_is_not_ours() {
        let changes: [fn(&mut Rule); 10] = [
            |rule| rule.enabled = false,
            |rule| rule.inbound = false,
            |rule| rule.profiles = 0b011,
            |rule| rule.protocol = 17,
            |rule| rule.remote_addresses = "*".to_owned(),
            |rule| rule.remote_addresses = "192.0.2.1".to_owned(),
            |rule| rule.local_ports = "4680".to_owned(),
            |rule| rule.remote_ports = "4680".to_owned(),
            |rule| rule.local_addresses = "192.0.2.1".to_owned(),
            |rule| rule.interface_types = "Lan".to_owned(),
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut rule = ours();
            change(&mut rule);
            assert!(!allowed(&[rule], PROGRAM), "change {index}");
        }
    }

    #[test]
    fn an_enabled_block_rule_wins_over_ours() {
        let block = prompt_made(false, TCP);
        assert!(!allowed(&[ours(), block.clone()], PROGRAM));

        let subnet_on_any_protocol = Rule {
            protocol: ANY_PROTOCOL,
            remote_addresses: "192.0.2.1,LocalSubnet".to_owned(),
            ..block.clone()
        };
        assert!(!allowed(&[ours(), subnet_on_any_protocol.clone()], PROGRAM));
        assert!(to_remove(&subnet_on_any_protocol, PROGRAM));

        let disabled = Rule {
            enabled: false,
            ..block.clone()
        };
        assert!(allowed(&[ours(), disabled], PROGRAM));

        let other_program = Rule {
            program: r"C:\Other\Plico.exe".to_owned(),
            ..block
        };
        assert!(allowed(&[ours(), other_program], PROGRAM));
    }

    #[test]
    fn a_narrow_block_written_by_hand_stays_and_does_not_stop_lan() {
        let changes: [fn(&mut Rule); 3] = [
            |rule| rule.remote_addresses = "192.0.2.1".to_owned(),
            |rule| rule.local_ports = "4680".to_owned(),
            |rule| {
                rule.protocol = 17;
                rule.remote_addresses = LOCAL_SUBNET.to_owned();
            },
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut rule = prompt_made(false, TCP);
            change(&mut rule);
            assert!(allowed(&[ours(), rule.clone()], PROGRAM), "change {index}");
            assert!(!to_remove(&rule, PROGRAM), "change {index}");
        }
    }

    #[test]
    fn removal_takes_prompt_rules_and_older_ones_of_ours() {
        for allow in [true, false] {
            for protocol in [TCP, 17] {
                assert!(to_remove(&prompt_made(allow, protocol), PROGRAM));
            }
        }
        let older = Rule {
            profiles: 0b010,
            ..ours()
        };
        assert!(to_remove(&older, PROGRAM));
        assert!(to_remove(&ours(), PROGRAM));
        let left_by_a_failed_removal = Rule {
            name: format!("{REMOVAL_PREFIX}1"),
            ..ours()
        };
        assert!(to_remove(&left_by_a_failed_removal, PROGRAM));
    }

    #[test]
    fn removal_leaves_narrow_rules_and_other_programs() {
        let by_hand = Rule {
            name: "My rule".to_owned(),
            remote_addresses: "192.0.2.1".to_owned(),
            ..ours()
        };
        assert!(!to_remove(&by_hand, PROGRAM));

        let same_name = Rule {
            program: r"C:\Other\Plico.exe".to_owned(),
            ..ours()
        };
        assert!(!to_remove(&same_name, PROGRAM));

        let outbound = Rule {
            inbound: false,
            ..prompt_made(false, TCP)
        };
        assert!(!to_remove(&outbound, PROGRAM));
    }
}
