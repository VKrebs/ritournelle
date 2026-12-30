//! The household as a device shows it, put together from the list of members and
//! the sealed records. The server never sees one: names, absences and the time
//! zone are not for it to read.

use std::iter;

use rand_core::CryptoRng;

use crate::keys::{HouseholdKey, KeyRing, MemberSecret};
use crate::record::{Given, Part, Profile, Reading, Said, SealedRecord, Settings, Slot, Unread};
use crate::roster::Roster;
use crate::{Action, Id, Refusal, Role, may};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: Id,
    /// A former member has the role of a plain one.
    pub role: Role,
    /// Whether they have an account to sign in with.
    pub login: bool,
    pub away: bool,
    /// False once removed. They stay listed, for what they did.
    pub present: bool,
    /// Without one, people see "Former member", or no name.
    pub profile: Option<Profile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Household {
    /// Decides when a day starts for everyone, such as `Europe/Paris`.
    pub time_zone: Option<String>,
    /// Everyone who was ever here, in the order of the list.
    pub members: Vec<Member>,
    /// The records of which something was left out, or everything, or that nobody
    /// answers for, and why. Also those that should be there and are not.
    pub ignored: Vec<(Slot, Unread)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    TimeZone(String),
    Away { of: Id, away: bool },
    Profile { of: Id, profile: Profile },
}

/// Why a change is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// The member may not make it.
    Refused(Refusal),
    /// The text cannot be the name of a time zone.
    BadTimeZone,
    /// The text cannot be what people call a member.
    BadName,
    /// The secret or the household key is not the present one of the list.
    WrongKeys,
    /// Something in the present record cannot be taken over, and the caller did not
    /// say that it may be lost.
    Unread(Unread),
    /// No record can follow the present one: it is another one's, or has the last
    /// version there is.
    NoneAfter,
}

/// What stands where a record is written.
#[derive(Clone, Copy, Debug)]
pub enum Present<'a> {
    /// There is none. If the device ever saw one there, the person is asked first:
    /// see `Unread::Missing`.
    None,
    /// Everything in it is kept, or nothing is written. A part that is worth
    /// nothing is no loss if the change takes its place.
    Keep(&'a SealedRecord),
    /// Whatever cannot be taken over is lost, for good. Only for someone who was
    /// told so and wants it.
    Replace(&'a SealedRecord),
}

impl Household {
    /// Puts together what the list and the records say. What is not allowed, or
    /// does not open, is left out and hides nothing else. What is missing is told.
    pub fn open(roster: &Roster, keys: &KeyRing, records: &[SealedRecord], given: Given) -> Self {
        let mut household = Self {
            time_zone: None,
            members: members(roster),
            ignored: Vec::new(),
        };
        let mut seen = Vec::new();
        for record in records {
            let slot = record.slot;
            let fault = if seen.contains(&slot) {
                Some(Unread::Broken)
            } else {
                household.take(record, roster, keys, given)
            };
            seen.push(slot);
            // One reason for each record.
            let listed = household
                .ignored
                .iter()
                .any(|(ignored, _)| *ignored == slot);
            if let Some(why) = fault
                && !listed
            {
                household.ignored.push((slot, why));
            }
        }
        let members = roster.people().into_iter();
        let members = members.map(|person| Slot::Member(person.id));
        for slot in iter::once(Slot::Household).chain(members) {
            if !seen.contains(&slot) {
                household.ignored.push((slot, Unread::Missing));
            }
        }
        household
    }

    /// The record that makes this change, for the caller to send. What it does not
    /// touch in the present record stays as it is, signed by who wrote it. The list,
    /// the keys and the present record are those that the device has just fetched,
    /// together.
    pub fn write(
        roster: &Roster,
        keys: &KeyRing,
        present: Present<'_>,
        by: Id,
        secret: &MemberSecret,
        change: Change,
        rng: &mut impl CryptoRng,
    ) -> Result<SealedRecord, Rejected> {
        may(by, &action(&change), &roster.people()).map_err(Rejected::Refused)?;
        let public = roster
            .public_of(by)
            .ok_or(Rejected::Refused(Refusal::NoLogin))?;
        if *public != secret.public() {
            return Err(Rejected::WrongKeys);
        }
        let key = present_key(roster, keys)?;
        let (slot, said) = change.into_part();
        said.check()?;
        let version = next_version(slot, present).ok_or(Rejected::NoneAfter)?;

        let before = match present {
            Present::None => Reading::default(),
            Present::Replace(record) => record.read(roster, keys, Given::Together),
            Present::Keep(record) => {
                let before = record.read(roster, keys, Given::Together);
                if let Some(why) = before.loss(said.kind()) {
                    return Err(Rejected::Unread(why));
                }
                before
            }
        };
        let mut parts: Vec<Part> = before.parts.into_iter().map(|(part, _)| part).collect();
        parts.retain(|part| part.kind != said.kind() as u8);
        parts.push(Part::sign(&said, slot, version, by, secret, roster));
        parts.sort_unstable_by_key(|part| part.kind);
        let household = roster.household();
        Ok(SealedRecord::seal(
            household, slot, version, key, &parts, rng,
        ))
    }

    /// Takes over what the record says, and tells what is wrong with it. About
    /// someone who is not in the list nothing is right.
    fn take(
        &mut self,
        record: &SealedRecord,
        roster: &Roster,
        keys: &KeyRing,
        given: Given,
    ) -> Option<Unread> {
        let reading = record.read(roster, keys, given);
        let fault = reading.fault();
        for (_, said) in reading.parts {
            match (record.slot, said) {
                (Slot::Household, Said::Settings(settings)) => {
                    self.time_zone = Some(settings.time_zone);
                }
                (Slot::Member(id), said) => self.update(id, said),
                (Slot::Household, _) => {}
            }
        }
        fault
    }

    fn update(&mut self, of: Id, said: Said) {
        let Some(member) = self.members.iter_mut().find(|member| member.id == of) else {
            return;
        };
        match said {
            Said::Profile(profile) => member.profile = Some(profile),
            // Who is no longer here is not away either.
            Said::Away(away) => member.away = away && member.present,
            Said::Settings(_) => {}
        }
    }
}

impl Change {
    /// The record that it is about, and what it says there.
    fn into_part(self) -> (Slot, Said) {
        match self {
            Self::TimeZone(time_zone) => (Slot::Household, Said::Settings(Settings { time_zone })),
            Self::Away { of, away } => (Slot::Member(of), Said::Away(away)),
            Self::Profile { of, profile } => (Slot::Member(of), Said::Profile(profile)),
        }
    }
}

/// The present household key, with which alone something new is sealed or locked. The
/// keys must have been opened for this list.
pub(crate) fn present_key<'a>(
    roster: &Roster,
    keys: &'a KeyRing,
) -> Result<&'a HouseholdKey, Rejected> {
    let present = keys.present();
    present
        .filter(|_| keys.present_notice() == roster.key())
        .ok_or(Rejected::WrongKeys)
}

/// Everyone in the list, before anything is known about them from records.
fn members(roster: &Roster) -> Vec<Member> {
    let people = roster.people();
    let everyone = roster.everyone().into_iter();
    everyone
        .map(|id| {
            let person = people.iter().find(|person| person.id == id);
            Member {
                id,
                role: person.map_or(Role::Member, |person| person.role),
                login: person.is_some_and(|person| person.login),
                away: false,
                present: person.is_some(),
                profile: None,
            }
        })
        .collect()
}

/// What has to be allowed for a change to be made.
fn action(change: &Change) -> Action {
    match *change {
        Change::TimeZone(_) => Action::ChangeTimeZone,
        Change::Away { of, .. } => Action::SetAway { of },
        Change::Profile { of, .. } => Action::ChangeProfile { of },
    }
}

/// The version of the record that follows `present`.
fn next_version(slot: Slot, present: Present<'_>) -> Option<u32> {
    match present {
        Present::None => Some(1),
        Present::Keep(record) | Present::Replace(record) if record.slot == slot => {
            record.version.checked_add(1)
        }
        Present::Keep(_) | Present::Replace(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::tests::{ALEX, Home, KIM, NOBODY, SAM, id, keys_of, name, person, slot_of};
    use crate::roster::RosterChange;

    fn away(of: u8, away: bool) -> Change {
        Change::Away { of: id(of), away }
    }

    fn time_zone(name: &str) -> Change {
        Change::TimeZone(name.to_owned())
    }

    fn rejected(home: &Home, by: u8, change: Change, why: Rejected) {
        let asked = format!("{change:?} by {by}");

        assert_eq!(home.try_write(by, change), Err(why), "{asked}");
    }

    fn refused(home: &Home, by: u8, change: Change, why: Refusal) {
        rejected(home, by, change, Rejected::Refused(why));
    }

    #[test]
    fn a_member_marks_themself_away_and_back() {
        let mut home = Home::with_names();
        let before = home.shown();
        let mut expected = before.clone();
        expected.members[2].away = true;

        // Asking twice changes nothing more.
        for _ in 0..2 {
            home.makes(SAM, away(SAM, true));
            assert_eq!(home.shown(), expected);
        }
        for _ in 0..2 {
            home.makes(SAM, away(SAM, false));
            assert_eq!(home.shown(), before);
        }
    }

    #[test]
    fn a_manager_marks_anyone_away() {
        for of in [ALEX, SAM, KIM] {
            let mut home = Home::with_names();
            let before = home.shown();

            home.makes(ALEX, away(of, true));
            assert!(home.member(of).away);

            home.makes(ALEX, away(of, false));
            assert_eq!(home.shown(), before);
        }
    }

    #[test]
    fn a_member_cannot_mark_or_name_another() {
        let home = Home::with_names();

        for of in [ALEX, KIM] {
            refused(&home, SAM, away(of, true), Refusal::NotAManager);
            refused(&home, SAM, name(of, "Lou"), Refusal::NotAManager);
        }
    }

    #[test]
    fn a_manager_names_only_who_has_no_login() {
        let mut home = Home::with_names();

        refused(&home, ALEX, name(SAM, "Lou"), Refusal::HasLogin);
        for (of, new) in [(KIM, "Kimberley"), (ALEX, "Alexandra")] {
            home.makes(ALEX, name(of, new));
            assert_eq!(home.name_of(of), Some(new.to_owned()));
        }
    }

    #[test]
    fn someone_without_a_login_writes_nothing() {
        let home = Home::with_names();

        for change in [away(KIM, true), name(KIM, "Lou")] {
            refused(&home, KIM, change, Refusal::NoLogin);
        }
    }

    #[test]
    fn a_removed_member_can_do_nothing_and_cannot_be_changed() {
        let mut home = Home::with_names();
        home.lists(ALEX, RosterChange::Remove { of: id(SAM) });

        for change in [
            away(SAM, true),
            name(SAM, "Lou"),
            time_zone("America/Montreal"),
        ] {
            refused(&home, SAM, change, Refusal::NotAMember);
        }
        for of in [SAM, NOBODY] {
            for change in [away(of, true), name(of, "Lou")] {
                refused(&home, ALEX, change, Refusal::UnknownMember);
            }
        }
    }

    #[test]
    fn a_removed_member_stays_under_their_name() {
        let mut home = Home::with_names();
        home.lists(
            ALEX,
            RosterChange::ChangeRole {
                of: id(SAM),
                to: Role::Manager,
            },
        );
        home.makes(ALEX, away(SAM, true));
        let mut expected = home.shown();

        home.lists(ALEX, RosterChange::Remove { of: id(SAM) });

        // Their place in the list too, before others who are still here.
        expected.members[2] = Member {
            present: false,
            login: false,
            ..person(SAM, Some("Sam"), Role::Member)
        };
        assert_eq!(home.shown(), expected);
    }

    #[test]
    fn a_removed_member_whose_record_is_gone_leaves_no_name() {
        let mut home = Home::with_names();
        home.lists(ALEX, RosterChange::Remove { of: id(KIM) });

        home.records.retain(|record| record.slot != slot_of(KIM));

        let kim = home.member(KIM);
        assert!(!kim.present);
        assert_eq!(kim.profile, None);
        let everything = format!("{:?}", home.shown());
        assert!(!everything.contains("Kim"), "{everything}");
        // Nothing is wrong with it.
        assert_eq!(home.shown().ignored, []);
    }

    #[test]
    fn only_a_manager_changes_the_time_zone() {
        let mut home = Home::with_names();

        refused(
            &home,
            SAM,
            time_zone("America/Montreal"),
            Refusal::NotAManager,
        );
        // Who may ask comes before what they ask.
        refused(&home, SAM, time_zone(""), Refusal::NotAManager);
        refused(&home, SAM, name(KIM, ""), Refusal::NotAManager);

        let mut expected = home.shown();
        home.makes(ALEX, time_zone("America/Montreal"));
        expected.time_zone = Some("America/Montreal".to_owned());
        assert_eq!(home.shown(), expected);
    }

    #[test]
    fn a_time_zone_that_cannot_be_one_is_refused() {
        let mut home = Home::of_three();
        let longest = "a".repeat(64);
        let too_long = "a".repeat(65);
        for other in ["", &too_long, "Europe/Montréal"] {
            rejected(&home, ALEX, time_zone(other), Rejected::BadTimeZone);
        }
        // Every ASCII character, one at a time.
        for character in (0..=127).map(char::from) {
            let change = time_zone(&format!("Europe{character}Paris"));
            if character.is_ascii_alphanumeric() || "/_+-".contains(character) {
                assert!(home.try_write(ALEX, change).is_ok(), "{character:?}");
            } else {
                rejected(&home, ALEX, change, Rejected::BadTimeZone);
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
            home.makes(ALEX, time_zone(name));
            assert_eq!(home.shown().time_zone.as_deref(), Some(name));
        }
    }

    #[test]
    fn a_name_is_taken_as_people_write_it() {
        let longest = "é".repeat(50);
        let family = "👩\u{200d}👩\u{200d}👧";
        let names = [
            "A",
            "Al",
            "Jean-Rémi O’Neill",
            "de la Cruz",
            "山田 太郎",
            "عمر",
            "नेहा",
            // Persian joins and separates letters with these.
            "علی\u{200c}رضا",
            "ക്\u{200d}ഷ",
            // Four marks on one letter, and a key cap.
            "e\u{323}\u{302}\u{301}\u{308}e\u{301}",
            "1\u{fe0f}\u{20e3}",
            family,
            // A heart in colour, and a character in a chosen shape.
            "Lou ❤\u{fe0f}",
            "葛\u{e0100}城",
            "ᠠᠨ\u{180b}ᠠ",
            &longest,
        ];
        let mut home = Home::of_three();

        for new in names {
            home.makes(SAM, name(SAM, new));
            assert_eq!(home.name_of(SAM).as_deref(), Some(new));
        }
    }

    #[test]
    fn a_name_that_misleads_or_shows_nothing_is_refused() {
        let home = Home::of_three();
        let too_long = "é".repeat(51);
        let whole = [
            "",
            " ",
            " Sam",
            "Sam ",
            "Sam\u{a0}",
            "\u{3000}Sam",
            &too_long,
            // They join or shape what comes before them, and here is nothing.
            "\u{200d}",
            "\u{200d}Sam",
            "\u{fe0f}Sam",
            "\u{e0100}",
            "\u{180b}Sam",
            "\u{200c}Sam",
            // Nor is there anything after these to join.
            "Sam\u{200c}",
            "Sam\u{200d}",
            "Sam\u{200d}\u{fe0f}",
            // A space at the end that hides behind them, or a wide one inside.
            "Sam \u{200d}",
            "Sam \u{fe0f}",
            "Sam  Lou",
            "Sam\u{a0}\u{3000}Lou",
            "Sam \u{200d} Lou",
            // Marks with nothing to stand on, or in a tower.
            "\u{301}",
            "\u{301}Sam",
            "\u{1ab0}Sam",
            "\u{1dc0}Sam",
            "\u{20dd}",
            "\u{fe20}Sam",
            "Sa\u{336}\u{336}\u{336}\u{336}\u{336}m",
            "Sa\u{36f}\u{1aff}\u{200d}\u{1dff}\u{20ff}\u{fe2f}m",
        ];
        for bad in whole {
            rejected(&home, SAM, name(SAM, bad), Rejected::BadName);
        }
        let inside = [
            // Control characters and line ends.
            '\0',
            '\t',
            '\n',
            '\r',
            '\u{1b}',
            '\u{7f}',
            '\u{85}',
            '\u{2028}',
            '\u{2029}',
            // What turns the text around them.
            '\u{61c}',
            '\u{200e}',
            '\u{200f}',
            '\u{202a}',
            '\u{202b}',
            '\u{202c}',
            '\u{202d}',
            '\u{202e}',
            '\u{2066}',
            '\u{2067}',
            '\u{2068}',
            '\u{2069}',
            // What nobody sees.
            '\u{ad}',
            '\u{34f}',
            '\u{115f}',
            '\u{1160}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{180e}',
            '\u{200b}',
            '\u{2060}',
            '\u{2064}',
            '\u{206a}',
            '\u{206f}',
            '\u{2800}',
            '\u{3164}',
            '\u{feff}',
            '\u{ffa0}',
            '\u{fff9}',
            '\u{fffb}',
            '\u{1bca0}',
            '\u{1d173}',
            '\u{e0001}',
            '\u{e0041}',
            '\u{e007f}',
            '\u{1d159}',
            '\u{13430}',
            '\u{1345f}',
            // What stands for something else, or for nothing at all.
            '\u{fffc}',
            '\u{e000}',
            '\u{f8ff}',
            '\u{f0000}',
            '\u{10fffd}',
            '\u{fdd0}',
            '\u{fdef}',
            '\u{fffe}',
            '\u{ffff}',
            '\u{1ffff}',
        ];
        for bad in inside {
            for text in [
                format!("S{bad}am"),
                format!("{bad}Sam"),
                format!("Sam{bad}"),
            ] {
                rejected(&home, SAM, name(SAM, &text), Rejected::BadName);
            }
        }
    }

    #[test]
    fn only_the_present_keys_of_the_list_write() {
        let mut home = Home::with_names();
        let change = || away(SAM, true);
        let write = |home: &Home, secret, key| {
            let present = home.present(slot_of(SAM));
            home.try_write_with(present, SAM, secret, key, change())
        };
        assert!(write(&home, keys_of(SAM), 2).is_ok());

        // Someone else's secret, and a household key that the list does not have.
        assert_eq!(write(&home, keys_of(ALEX), 2), Err(Rejected::WrongKeys));
        assert_eq!(write(&home, keys_of(SAM), 3), Err(Rejected::WrongKeys));

        home.renews(SAM);
        // The secret of the lost device, then the household key from before.
        assert_eq!(write(&home, keys_of(SAM), 3), Err(Rejected::WrongKeys));
        let new = keys_of(SAM + 10);
        assert_eq!(write(&home, new, 2), Err(Rejected::WrongKeys));
        assert!(write(&home, new, 3).is_ok());
    }
}
