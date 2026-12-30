//! Who may do what. The server and the devices ask here before every change.
//!
//! These answers are part of format 1 of the signed list of members, and of what
//! members sign in records: each device judges with them what was written long ago.
//! So an answer that was given once never changes. A new rule takes a new format
//! number, and what was written before keeps the old one. `stored/list.bin` in the
//! tests of `roster` holds every kind of change that is allowed.

use serde::{Deserialize, Serialize};

use crate::Id;

/// The order is part of the signed list of members: never change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Member,
    Manager,
}

/// A present member of a household, as far as permissions go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: Id,
    pub role: Role,
    /// Whether they have an account to sign in with.
    pub login: bool,
}

/// A change to a household, or a look at what only some may see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ChangeSettings,
    AddMember,
    /// An invitation for a new person, or for a member added by name.
    Invite {
        to: Option<Id>,
    },
    SeeInvitations,
    CancelInvitation,
    /// The name and colour.
    ChangeProfile {
        of: Id,
    },
    /// Away or back.
    SetAway {
        of: Id,
    },
    ChangeRole {
        of: Id,
        to: Role,
    },
    Remove {
        of: Id,
    },
    DeleteOwnAccount,
    /// New keys for oneself, such as after losing a device.
    RenewKeys,
}

/// Why an action is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAMember,
    NotAManager,
    UnknownMember,
    NoLogin,
    HasLogin,
    LastManager,
}

/// Whether `by` may do `action` in the household of `members`, which are its
/// present members.
///
/// It checks the caller, then their role, then the target, so that a refusal
/// tells nothing to someone who may not ask.
pub fn may(by: Id, action: &Action, members: &[Person]) -> Result<(), Refusal> {
    let find = |id: Id| members.iter().find(|member| member.id == id);
    let caller = find(by).ok_or(Refusal::NotAMember)?;
    if caller.role != Role::Manager && !open_to_members(by, *action) {
        return Err(Refusal::NotAManager);
    }
    let target = |id: Id| find(id).ok_or(Refusal::UnknownMember);

    match *action {
        Action::ChangeSettings
        | Action::AddMember
        | Action::Invite { to: None }
        | Action::SeeInvitations
        | Action::CancelInvitation => Ok(()),
        Action::Invite { to: Some(to) } => {
            if target(to)?.login {
                return Err(Refusal::HasLogin);
            }
            Ok(())
        }
        Action::ChangeProfile { of } => {
            // Someone who can sign in looks after their own name and colour.
            if target(of)?.login && of != by {
                return Err(Refusal::HasLogin);
            }
            Ok(())
        }
        Action::SetAway { of } => target(of).map(|_| ()),
        Action::ChangeRole { of, to } => {
            let member = target(of)?;
            if !member.login {
                return Err(Refusal::NoLogin);
            }
            if to != Role::Manager && is_last_manager(member, members) {
                return Err(Refusal::LastManager);
            }
            Ok(())
        }
        Action::Remove { of } => {
            if is_last_manager(target(of)?, members) {
                return Err(Refusal::LastManager);
            }
            Ok(())
        }
        Action::RenewKeys => {
            if !caller.login {
                return Err(Refusal::NoLogin);
            }
            Ok(())
        }
        Action::DeleteOwnAccount => {
            if !caller.login {
                return Err(Refusal::NoLogin);
            }
            // The only member leaves nobody behind who would need a manager.
            if members.len() > 1 && is_last_manager(caller, members) {
                return Err(Refusal::LastManager);
            }
            Ok(())
        }
    }
}

/// What a member who is not a manager may do: only what is about themself.
fn open_to_members(by: Id, action: Action) -> bool {
    match action {
        Action::ChangeProfile { of } | Action::SetAway { of } => of == by,
        Action::DeleteOwnAccount | Action::RenewKeys => true,
        _ => false,
    }
}

fn is_last_manager(member: &Person, members: &[Person]) -> bool {
    member.role == Role::Manager
        && !members
            .iter()
            .any(|other| other.id != member.id && other.role == Role::Manager)
}

#[cfg(test)]
mod tests {
    use super::*;

    use Action::*;
    use Refusal::*;

    fn id(n: u8) -> Id {
        Id::from_bytes([n; 16])
    }

    fn person(n: u8, role: Role, login: bool) -> Person {
        Person {
            id: id(n),
            role,
            login,
        }
    }

    /// Who acts in the tests.
    const ME: u8 = 1;
    /// Another member with a login.
    const SAM: u8 = 2;
    /// A member added by name, without a login.
    const KIM: u8 = 3;
    /// A manager, in the households where I am not one.
    const BOSS: u8 = 4;
    const NOBODY: u8 = 9;

    /// Sam, Kim and me. There is one manager: me, or else the boss.
    fn household(mine: Role) -> Vec<Person> {
        let mut members = vec![
            person(ME, mine, true),
            person(SAM, Role::Member, true),
            person(KIM, Role::Member, false),
        ];
        if mine == Role::Member {
            members.push(person(BOSS, Role::Manager, true));
        }
        members
    }

    const KINDS: usize = 11;

    /// Without `_`, so that a new action does not compile until it is here. Give
    /// it the next number, raise `KINDS`, and the tests ask for its rows. The
    /// compiler cannot check those two steps.
    fn kind(action: Action) -> usize {
        match action {
            ChangeSettings => 0,
            AddMember => 1,
            Invite { .. } => 2,
            SeeInvitations => 3,
            CancelInvitation => 4,
            ChangeProfile { .. } => 5,
            SetAway { .. } => 6,
            ChangeRole { .. } => 7,
            Remove { .. } => 8,
            DeleteOwnAccount => 9,
            RenewKeys => 10,
        }
    }

    type Answer = Result<(), Refusal>;

    /// Each action, with the answer to a member and to a manager.
    fn table() -> Vec<(Action, Answer, Answer)> {
        let (me, sam, kim, nobody) = (id(ME), id(SAM), id(KIM), id(NOBODY));
        let ok = Ok(());
        let no = Err(NotAManager);
        let unknown = Err(UnknownMember);
        let role = |of, to| ChangeRole { of, to };

        vec![
            (ChangeSettings, no, ok),
            (AddMember, no, ok),
            (Invite { to: None }, no, ok),
            (Invite { to: Some(me) }, no, Err(HasLogin)),
            (Invite { to: Some(sam) }, no, Err(HasLogin)),
            (Invite { to: Some(kim) }, no, ok),
            (Invite { to: Some(nobody) }, no, unknown),
            (SeeInvitations, no, ok),
            (CancelInvitation, no, ok),
            (ChangeProfile { of: me }, ok, ok),
            (ChangeProfile { of: sam }, no, Err(HasLogin)),
            (ChangeProfile { of: kim }, no, ok),
            (ChangeProfile { of: nobody }, no, unknown),
            (SetAway { of: me }, ok, ok),
            (SetAway { of: sam }, no, ok),
            (SetAway { of: kim }, no, ok),
            (SetAway { of: nobody }, no, unknown),
            (role(me, Role::Member), no, Err(LastManager)),
            (role(me, Role::Manager), no, ok),
            (role(sam, Role::Member), no, ok),
            (role(sam, Role::Manager), no, ok),
            (role(kim, Role::Member), no, Err(NoLogin)),
            (role(kim, Role::Manager), no, Err(NoLogin)),
            (role(nobody, Role::Member), no, unknown),
            (role(nobody, Role::Manager), no, unknown),
            (Remove { of: me }, no, Err(LastManager)),
            (Remove { of: sam }, no, ok),
            (Remove { of: kim }, no, ok),
            (Remove { of: nobody }, no, unknown),
            (DeleteOwnAccount, ok, Err(LastManager)),
            (RenewKeys, ok, ok),
        ]
    }

    /// Every action, on everybody it can be about.
    fn every_action() -> impl Iterator<Item = Action> {
        table().into_iter().map(|(action, _, _)| action)
    }

    #[test]
    fn every_action_gets_the_answer_of_the_table() {
        for (action, to_member, to_manager) in table() {
            for (mine, expected) in [(Role::Member, to_member), (Role::Manager, to_manager)] {
                let answer = may(id(ME), &action, &household(mine));

                assert_eq!(answer, expected, "{action:?} by a {mine:?}");
            }
        }
    }

    #[test]
    fn the_table_has_every_action() {
        let mut found = [false; KINDS];
        for action in every_action() {
            found[kind(action)] = true;
        }

        assert_eq!(found, [true; KINDS]);
    }

    #[test]
    fn the_last_manager_keeps_the_role_and_stays() {
        let members = [
            person(ME, Role::Manager, true),
            person(SAM, Role::Member, true),
            person(KIM, Role::Member, true),
        ];
        let actions = [
            ChangeRole {
                of: id(ME),
                to: Role::Member,
            },
            Remove { of: id(ME) },
            DeleteOwnAccount,
        ];

        for action in actions {
            assert_eq!(
                may(id(ME), &action, &members),
                Err(LastManager),
                "{action:?}"
            );
        }
    }

    #[test]
    fn with_two_managers_either_can_go() {
        let members = [
            person(ME, Role::Manager, true),
            person(BOSS, Role::Manager, true),
            person(SAM, Role::Member, true),
        ];

        for (by, of) in [(ME, ME), (ME, BOSS), (BOSS, BOSS), (BOSS, ME)] {
            let actions = [
                ChangeRole {
                    of: id(of),
                    to: Role::Member,
                },
                Remove { of: id(of) },
                DeleteOwnAccount,
            ];
            for action in actions {
                assert_eq!(may(id(by), &action, &members), Ok(()), "{action:?} by {by}");
            }
        }
    }

    #[test]
    fn the_only_manager_does_not_leave_one_other_member_behind() {
        let members = [
            person(ME, Role::Manager, true),
            person(SAM, Role::Member, true),
        ];

        assert_eq!(may(id(ME), &DeleteOwnAccount, &members), Err(LastManager));
    }

    #[test]
    fn the_only_member_may_delete_their_account() {
        let members = [person(ME, Role::Manager, true)];

        assert_eq!(may(id(ME), &DeleteOwnAccount, &members), Ok(()));
    }

    #[test]
    fn a_member_without_a_login_has_no_account_to_delete_and_no_keys_to_renew() {
        for action in [DeleteOwnAccount, RenewKeys] {
            let answer = may(id(KIM), &action, &household(Role::Member));

            assert_eq!(answer, Err(NoLogin), "{action:?}");
        }
    }

    #[test]
    fn someone_who_is_not_a_member_may_do_nothing() {
        for action in every_action() {
            let answer = may(id(NOBODY), &action, &household(Role::Manager));

            assert_eq!(answer, Err(NotAMember), "{action:?}");
        }
    }

    #[test]
    fn a_member_learns_nothing_about_an_unknown_identifier() {
        for of in [id(SAM), id(NOBODY)] {
            let actions = [
                Remove { of },
                ChangeRole {
                    of,
                    to: Role::Manager,
                },
                Invite { to: Some(of) },
            ];
            for action in actions {
                let answer = may(id(ME), &action, &household(Role::Member));

                assert_eq!(answer, Err(NotAManager), "{action:?}");
            }
        }
    }
}
