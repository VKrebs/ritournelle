//! The tests of `household`.

use super::*;
use crate::record::tests::{
    ALEX, Home, KIM, NOBODY, SAM, id, keys_of, name, person, slot_of, time_zone, zone_of,
};
use crate::roster::RosterChange;

fn away(of: u8, away: bool) -> Change {
    Change::Away { of: id(of), away }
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
fn only_a_manager_changes_the_settings() {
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
    let new = Settings {
        name: "The Attic".to_owned(),
        time_zone: "America/Montreal".to_owned(),
        first_day: 7,
    };
    home.makes(ALEX, Change::Settings(new.clone()));
    expected.settings = Some(new);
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
        assert_eq!(zone_of(&home.shown()), Some(name));
    }
}

fn settings(name: &str, first_day: u8) -> Change {
    Change::Settings(Settings {
        name: name.to_owned(),
        time_zone: "Europe/Paris".to_owned(),
        first_day,
    })
}

#[test]
fn a_household_is_called_what_a_member_could_be() {
    let mut home = Home::of_three();
    let (longest, too_long) = ("é".repeat(50), "é".repeat(51));

    for bad in ["", " ", "Home ", "Ho\nme", "Ho\u{202e}me", &too_long] {
        rejected(&home, ALEX, settings(bad, 1), Rejected::BadName);
    }
    for good in ["Rue des Lilas", "すみれ荘", &longest] {
        home.makes(ALEX, settings(good, 1));
        assert_eq!(home.shown().settings.unwrap().name, good);
    }
}

#[test]
fn a_week_begins_on_one_of_its_seven_days() {
    let mut home = Home::of_three();

    for bad in [0, 8, 255] {
        rejected(&home, ALEX, settings("Home", bad), Rejected::BadFirstDay);
    }
    for good in 1..=7 {
        home.makes(ALEX, settings("Home", good));
        assert_eq!(home.shown().settings.unwrap().first_day, good);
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
