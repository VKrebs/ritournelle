//! The household as a device knows it, and what a change does to it. The server
//! never sees one: names, absences and the time zone are not for it to read.

use crate::{Action, Id, Person, Refusal, Role, may};

/// What people call a member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: Id,
    pub role: Role,
    /// Whether they have an account to sign in with.
    pub login: bool,
    pub away: bool,
    /// False once removed. They stay listed, for what they did.
    pub present: bool,
    /// Without one, people see "Former member".
    pub profile: Option<Profile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Household {
    /// Decides when a day starts for everyone, such as `Europe/Paris`.
    pub time_zone: String,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    TimeZone(String),
    Away {
        of: Id,
        away: bool,
    },
    Role {
        of: Id,
        to: Role,
    },
    Remove {
        of: Id,
        /// Whether to forget their name too.
        anonymise: bool,
    },
}

/// Why a change is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// The member may not make it.
    Refused(Refusal),
    /// The text cannot be the name of a time zone.
    BadTimeZone,
}

impl Household {
    /// Makes the change that `by` asks for, or leaves everything as it was.
    pub fn change(&mut self, by: Id, change: Change) -> Result<(), Rejected> {
        may(by, &action(&change), &self.present()).map_err(Rejected::Refused)?;
        match change {
            Change::TimeZone(name) => {
                if !can_name_a_time_zone(&name) {
                    return Err(Rejected::BadTimeZone);
                }
                self.time_zone = name;
            }
            Change::Away { of, away } => self.update(of, |member| member.away = away),
            Change::Role { of, to } => self.update(of, |member| member.role = to),
            Change::Remove { of, anonymise } => {
                self.update(of, |member| remove(member, anonymise));
            }
        }
        Ok(())
    }

    /// The members as far as permissions go: those removed count for nothing.
    fn present(&self) -> Vec<Person> {
        self.members
            .iter()
            .filter(|member| member.present)
            .map(|member| Person {
                id: member.id,
                role: member.role,
                login: member.login,
            })
            .collect()
    }

    fn update(&mut self, of: Id, apply: impl FnOnce(&mut Member)) {
        if let Some(member) = self.members.iter_mut().find(|member| member.id == of) {
            apply(member);
        }
    }
}

/// What has to be allowed for a change to be made.
fn action(change: &Change) -> Action {
    match *change {
        Change::TimeZone(_) => Action::ChangeTimeZone,
        Change::Away { of, .. } => Action::SetAway { of },
        Change::Role { of, to } => Action::ChangeRole { of, to },
        Change::Remove { of, .. } => Action::Remove { of },
    }
}

/// Takes away all that belongs to being here. What stays is for what they did.
fn remove(member: &mut Member, anonymise: bool) {
    member.present = false;
    member.role = Role::Member;
    member.login = false;
    member.away = false;
    if anonymise {
        member.profile = None;
    }
}

/// Only the form is checked: which time zones exist changes over the years, and
/// every browser keeps its own list.
fn can_name_a_time_zone(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_+-".contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manager.
    const ALEX: u8 = 1;
    /// A member with a login.
    const SAM: u8 = 2;
    /// A member added by name, without a login.
    const KIM: u8 = 3;
    const NOBODY: u8 = 9;

    fn id(n: u8) -> Id {
        Id::from_bytes([n; 16])
    }

    fn member(n: u8, name: &str, role: Role, login: bool) -> Member {
        Member {
            id: id(n),
            role,
            login,
            away: false,
            present: true,
            profile: Some(Profile {
                name: name.to_owned(),
            }),
        }
    }

    fn household() -> Household {
        Household {
            time_zone: "Europe/Paris".to_owned(),
            members: vec![
                member(ALEX, "Alex", Role::Manager, true),
                member(SAM, "Sam", Role::Member, true),
                member(KIM, "Kim", Role::Member, false),
            ],
        }
    }

    fn found(household: &Household, n: u8) -> &Member {
        household
            .members
            .iter()
            .find(|member| member.id == id(n))
            .expect("the member is listed")
    }

    fn away(of: u8, away: bool) -> Change {
        Change::Away { of: id(of), away }
    }

    fn role(of: u8, to: Role) -> Change {
        Change::Role { of: id(of), to }
    }

    fn remove(of: u8, anonymise: bool) -> Change {
        Change::Remove {
            of: id(of),
            anonymise,
        }
    }

    fn time_zone(name: &str) -> Change {
        Change::TimeZone(name.to_owned())
    }

    fn made(household: &mut Household, by: u8, change: Change) {
        assert_eq!(household.change(id(by), change), Ok(()));
    }

    /// The change is rejected for this reason, and nothing at all has moved.
    fn rejected(household: &mut Household, by: u8, change: Change, why: Rejected) {
        let before = household.clone();
        let asked = format!("{change:?} by {by}");

        assert_eq!(household.change(id(by), change), Err(why), "{asked}");
        assert_eq!(*household, before, "{asked}");
    }

    fn refused(household: &mut Household, by: u8, change: Change, why: Refusal) {
        rejected(household, by, change, Rejected::Refused(why));
    }

    #[test]
    fn a_member_marks_themself_away_and_back() {
        let mut home = household();
        let mut expected = household();
        expected.members[1].away = true;

        // Asking twice changes nothing more.
        for _ in 0..2 {
            made(&mut home, SAM, away(SAM, true));
            assert_eq!(home, expected);
        }
        for _ in 0..2 {
            made(&mut home, SAM, away(SAM, false));
            assert_eq!(home, household());
        }
    }

    #[test]
    fn a_manager_marks_anyone_away() {
        for of in [ALEX, SAM, KIM] {
            let mut home = household();

            made(&mut home, ALEX, away(of, true));
            assert!(found(&home, of).away);

            made(&mut home, ALEX, away(of, false));
            assert_eq!(home, household());
        }
    }

    #[test]
    fn a_member_cannot_mark_another_away() {
        let mut home = household();

        for of in [ALEX, KIM] {
            refused(&mut home, SAM, away(of, true), Refusal::NotAManager);
        }
    }

    #[test]
    fn a_member_cannot_change_roles_or_remove() {
        let mut home = household();

        // Also on themself, where marking away would be open to them.
        for of in [ALEX, SAM, KIM] {
            let changes = [
                role(of, Role::Member),
                role(of, Role::Manager),
                remove(of, false),
                remove(of, true),
            ];
            for change in changes {
                refused(&mut home, SAM, change, Refusal::NotAManager);
            }
        }
    }

    #[test]
    fn a_member_without_a_login_cannot_be_made_manager() {
        let mut home = household();

        refused(&mut home, ALEX, role(KIM, Role::Manager), Refusal::NoLogin);
    }

    #[test]
    fn a_removed_member_stays_under_their_name() {
        let mut home = household();
        made(&mut home, ALEX, role(SAM, Role::Manager));
        made(&mut home, ALEX, away(SAM, true));

        made(&mut home, ALEX, remove(SAM, false));

        let mut expected = household();
        expected.members[1] = Member {
            login: false,
            present: false,
            ..member(SAM, "Sam", Role::Member, true)
        };
        assert_eq!(home, expected);
    }

    #[test]
    fn an_anonymised_member_leaves_no_name() {
        let mut home = household();

        made(&mut home, ALEX, remove(KIM, true));

        let kim = found(&home, KIM);
        assert!(!kim.present);
        assert_eq!(kim.profile, None);
        let everything = format!("{home:?}");
        assert!(!everything.contains("Kim"), "{everything}");
    }

    #[test]
    fn the_last_manager_cannot_be_removed_or_demoted() {
        let mut home = household();
        let changes = [
            role(ALEX, Role::Member),
            remove(ALEX, false),
            remove(ALEX, true),
        ];

        for change in changes {
            refused(&mut home, ALEX, change, Refusal::LastManager);
        }
    }

    #[test]
    fn a_second_manager_can_act_at_once() {
        let mut home = household();

        made(&mut home, ALEX, role(SAM, Role::Manager));
        made(&mut home, SAM, remove(ALEX, false));

        assert!(!found(&home, ALEX).present);
        assert_eq!(found(&home, SAM).role, Role::Manager);
        // The one removed no longer counts as a manager.
        refused(
            &mut home,
            SAM,
            role(SAM, Role::Member),
            Refusal::LastManager,
        );
    }

    #[test]
    fn a_removed_member_can_do_nothing_and_cannot_be_changed() {
        for anonymise in [false, true] {
            let mut home = household();
            made(&mut home, ALEX, remove(SAM, anonymise));

            for change in [away(SAM, true), time_zone("America/Montreal")] {
                refused(&mut home, SAM, change, Refusal::NotAMember);
            }
            for of in [SAM, NOBODY] {
                let changes = [
                    away(of, true),
                    role(of, Role::Manager),
                    remove(of, false),
                    remove(of, true),
                ];
                for change in changes {
                    refused(&mut home, ALEX, change, Refusal::UnknownMember);
                }
            }
        }
    }

    #[test]
    fn only_a_manager_changes_the_time_zone() {
        let mut home = household();

        refused(
            &mut home,
            SAM,
            time_zone("America/Montreal"),
            Refusal::NotAManager,
        );
        // Who may ask comes before what they ask.
        refused(&mut home, SAM, time_zone(""), Refusal::NotAManager);

        made(&mut home, ALEX, time_zone("America/Montreal"));
        let expected = Household {
            time_zone: "America/Montreal".to_owned(),
            ..household()
        };
        assert_eq!(home, expected);
    }

    #[test]
    fn a_time_zone_that_cannot_be_one_is_refused() {
        let mut home = household();
        let longest = "a".repeat(64);
        let too_long = "a".repeat(65);
        for other in ["", &too_long, "Europe/Montréal"] {
            rejected(&mut home, ALEX, time_zone(other), Rejected::BadTimeZone);
        }
        // Every ASCII character, one at a time.
        for character in (0..=127).map(char::from) {
            let change = time_zone(&format!("Europe{character}Paris"));
            if character.is_ascii_alphanumeric() || "/_+-".contains(character) {
                made(&mut home, ALEX, change);
            } else {
                rejected(&mut home, ALEX, change, Rejected::BadTimeZone);
            }
        }
        let names = [
            "UTC",
            "Etc/GMT+12",
            "Etc/GMT-3",
            "America/Argentina/Buenos_Aires",
            &longest,
        ];
        for name in names {
            made(&mut home, ALEX, time_zone(name));
            assert_eq!(home.time_zone, name);
        }
    }
}
